//! Ponte com o Explorador: COM, caminhos, abrir arquivos e a pasta aberta em uma janela.

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows::core::{Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IServiceProvider, CLSCTX_ALL,
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, SW_SHOWNORMAL};

/// Inicia o COM nesta thread e o encerra ao sair do escopo.
pub struct Com(bool);

impl Com {
    pub fn start() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

/// Lista de identificadores do shell, liberada ao sair do escopo.
pub struct Pidl(pub *mut ITEMIDLIST);

impl Pidl {
    pub fn parse(path: &Path) -> windows::core::Result<Self> {
        let mut pidl = std::ptr::null_mut();
        unsafe { SHParseDisplayName(&HSTRING::from(path), None, &mut pidl, 0, None)? };
        Ok(Self(pidl))
    }
}

impl Drop for Pidl {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0 as *const c_void)) }
    }
}

/// Copia o texto que o Windows alocou e libera o original.
pub fn take_string(text: PWSTR) -> String {
    unsafe {
        let copy = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0 as *const c_void));
        copy
    }
}

pub fn display_name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    unsafe { item.GetDisplayName(kind) }.ok().map(take_string)
}

/// Abre um programa, arquivo, pasta ou endereço. Recusar o aviso de administrador não é erro.
pub fn open(target: &str, args: &str) -> Result<(), String> {
    let (file, args) = (HSTRING::from(target), HSTRING::from(args));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    match unsafe { ShellExecuteExW(&mut info) } {
        Err(e) if e.code() != ERROR_CANCELLED.to_hresult() => {
            Err(format!("Não foi possível abrir {target}: {}", e.message()))
        }
        _ => Ok(()),
    }
}

pub const THIS_PC: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";

/// Pasta aberta em uma janela do Explorador.
pub struct Folder {
    pub name: String,
    /// Ausente nas pastas que não existem no disco (Início, Lixeira, Este Computador).
    pub path: Option<PathBuf>,
    pub is_this_pc: bool,
}

/// Visão dos arquivos da janela `hwnd`, ou da área de trabalho quando `None`.
pub fn view(hwnd: Option<HWND>) -> windows::core::Result<IShellView> {
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let Some(hwnd) = hwnd else {
            let mut found = 0;
            let desktop = windows.FindWindowSW(
                &VARIANT::from(CSIDL_DESKTOP as i32),
                &VARIANT::default(),
                SWC_DESKTOP,
                &mut found,
                SWFO_NEEDDISPATCH,
            )?;
            return browser_of(&desktop)?.QueryActiveShellView();
        };
        // Cada aba é uma janela à parte com o mesmo HWND; a ativa é a primeira na ordem.
        let tab = FindWindowExW(Some(hwnd), None, windows::core::w!("ShellTabWindowClass"), None).ok();
        for index in 0..windows.Count()? {
            let Ok(window) = windows.Item(&VARIANT::from(index)) else { continue };
            let Ok(app) = window.cast::<IWebBrowserApp>() else { continue };
            if app.HWND().map(|h| h.0) != Ok(hwnd.0 as isize) {
                continue;
            }
            let browser = browser_of(&window)?;
            if tab.is_none() || browser.GetWindow().ok() == tab {
                return browser.QueryActiveShellView();
            }
        }
        Err(windows::Win32::Foundation::E_FAIL.into())
    }
}

fn browser_of(window: &impl Interface) -> windows::core::Result<IShellBrowser> {
    unsafe { window.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser) }
}

pub fn folder(view: &IShellView) -> windows::core::Result<Folder> {
    unsafe {
        let location: IPersistFolder2 = view.cast::<IFolderView>()?.GetFolder()?;
        let pidl = Pidl(location.GetCurFolder()?);
        let item: IShellItem = SHCreateItemFromIDList(pidl.0)?;
        Ok(Folder {
            name: display_name(&item, SIGDN_NORMALDISPLAY).unwrap_or_default(),
            path: display_name(&item, SIGDN_FILESYSPATH).map(PathBuf::from),
            is_this_pc: display_name(&item, SIGDN_DESKTOPABSOLUTEPARSING).as_deref() == Some(THIS_PC),
        })
    }
}

/// Caminhos selecionados. Itens que não existem no disco ficam de fora.
pub fn selection(view: &IShellView) -> Vec<PathBuf> {
    let read = || -> windows::core::Result<Vec<PathBuf>> {
        unsafe {
            let items: IShellItemArray = view.cast::<IFolderView>()?.Items(SVGIO_SELECTION)?;
            (0..items.GetCount()?)
                .map(|i| items.GetItemAt(i))
                .filter_map(|item| item.map(|i| display_name(&i, SIGDN_FILESYSPATH).map(PathBuf::from)).transpose())
                .collect()
        }
    };
    read().unwrap_or_default()
}

/// Seleciona o item na janela e abre a edição do nome.
pub fn edit_name(view: &IShellView, path: &Path) -> Result<(), String> {
    let fail = |e: windows::core::Error| format!("Não foi possível renomear: {}", e.message());
    // O item recém-criado leva um instante para aparecer na janela.
    for attempt in 0.. {
        let result = Pidl::parse(path).and_then(|pidl| unsafe {
            let flags = SVSI_EDIT.0 | SVSI_DESELECTOTHERS.0 | SVSI_ENSUREVISIBLE.0 | SVSI_FOCUSED.0;
            view.SelectItem(ILFindLastID(pidl.0), flags as u32)
        });
        match result {
            Err(e) if attempt == 15 => return Err(fail(e)),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
            Ok(()) => return Ok(()),
        }
    }
    unreachable!()
}
