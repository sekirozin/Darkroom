//! Ferramentas do Alt+Q. Os nomes, ícones e lugares de cada uma ficam em `src/lib/actions.ts`.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::System::Com::{CoCreateInstance, IDataObject, CLSCTX_ALL};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::place::{class_name, Kind, Place};
use crate::{drives, shell};

/// Aviso curto para o usuário; `None` quando o efeito já é visível.
pub type Outcome = Result<Option<String>, String>;

/// Ferramentas que só abrem algo do Windows.
const OPENERS: &[(&str, &str)] = &[
    ("screenshot", "ms-screenclip:"),
    ("settings", "ms-settings:"),
    ("task-manager", "taskmgr.exe"),
    ("recycle-bin", "shell:RecycleBinFolder"),
    ("optimize", "dfrgui.exe"),
    ("disk-management", "diskmgmt.msc"),
    ("explorer", "explorer.exe"),
    ("calculator", "calc.exe"),
    ("notepad", "notepad.exe"),
    ("control-panel", "control.exe"),
    ("device-manager", "devmgmt.msc"),
    ("network", "ms-settings:network"),
    ("bluetooth", "ms-settings:bluetooth"),
    ("sound", "ms-settings:sound"),
    ("display", "ms-settings:display"),
    ("installed-apps", "ms-settings:appsfeatures"),
    ("windows-update", "ms-settings:windowsupdate"),
];

/// Fecham ou perdem trabalho: a página só as chama depois do "sim" do usuário.
const NEED_CONFIRMATION: &[&str] = &["shutdown", "restart", "close-program"];
pub const CONFIRMED: &str = "confirmed";

/// A janela de propriedades vive na thread que a abriu, então precisa ser a principal.
pub fn needs_main_thread(id: &str) -> bool {
    id == "properties"
}

pub fn run(id: &str, arg: Option<&str>, place: &Place) -> Outcome {
    if NEED_CONFIRMATION.contains(&id) && arg != Some(CONFIRMED) {
        return Err("Essa ação precisa de confirmação.".into());
    }
    if let Some((_, target)) = OPENERS.iter().find(|(opener, _)| *opener == id) {
        return shell::open(target, "").map(|_| None);
    }
    match id {
        "new-folder" => create(place, "Nova pasta", ""),
        "new-text-file" => create(place, "Novo Documento de Texto", ".txt"),
        "rename" => {
            let item = place.selection.first().ok_or("Selecione antes o que quer renomear.")?;
            let view = shell::view(place.explorer()).map_err(text)?;
            shell::edit_name(&view, item).map(|_| None)
        }
        "terminal-here" => terminal(folder_of(place)?),
        "copy-path" => copy_path(place),
        "compress" => compress(place),
        "hidden-files" => toggle_hidden_files(),
        "properties" => properties(place, arg),
        "desktop-icons" => toggle_desktop_icons(),
        "lock" => unsafe { LockWorkStation() }.map(|_| None).map_err(text),
        "shutdown" => shell::open(&system("shutdown.exe"), "/s /t 0").map(|_| None),
        "restart" => shell::open(&system("shutdown.exe"), "/r /t 0").map(|_| None),
        "clean-disk" => shell::open(&system("cleanmgr.exe"), &format!("/d {}", drive(arg)?)).map(|_| None),
        "open-drive" => shell::open(&format!("{}\\", drive(arg)?), "").map(|_| None),
        "eject" => drives::eject(drive(arg)?).map(|_| None),
        "pin-top" => toggle_topmost(target(place)?),
        "minimize" => unsafe { PostMessageW(Some(target(place)?), WM_SYSCOMMAND, WPARAM(SC_MINIMIZE as usize), LPARAM(0)) }
            .map(|_| None)
            .map_err(refused),
        "snap" => snap(target(place)?, arg.unwrap_or_default()),
        "close-program" => unsafe { PostMessageW(Some(target(place)?), WM_CLOSE, WPARAM(0), LPARAM(0)) }
            .map(|_| None)
            .map_err(refused),
        _ => Err(format!("Atalho desconhecido: {id}")),
    }
}

fn text(e: windows::core::Error) -> String {
    format!("O Windows recusou: {}", e.message())
}

/// Um app comum não pode mexer na janela de um que roda como administrador.
fn refused(_: windows::core::Error) -> String {
    "O Windows não deixou mexer nessa janela. Ela pode estar aberta como administrador.".into()
}

fn system(exe: &str) -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    format!(r"{root}\System32\{exe}")
}

fn folder_of(place: &Place) -> Result<&Path, String> {
    place.path.as_deref().ok_or_else(|| "Abra uma pasta do disco para usar este atalho.".into())
}

fn target(place: &Place) -> Result<HWND, String> {
    if place.kind == Kind::Desktop || !unsafe { IsWindow(Some(place.window())) }.as_bool() {
        return Err("Abra o menu em cima da janela que quer controlar.".into());
    }
    Ok(place.window())
}

/// Aceita só `X:`, porque o valor entra na linha de comando de outro programa.
fn drive(arg: Option<&str>) -> Result<&str, String> {
    arg.filter(|d| matches!(d.as_bytes(), [b'A'..=b'Z', b':'])).ok_or_else(|| "Escolha um disco.".into())
}

/// Primeiro nome livre: `Nova pasta`, `Nova pasta (2)`...
fn free_name(folder: &Path, stem: &str, extension: &str) -> String {
    let first = format!("{stem}{extension}");
    if !folder.join(&first).exists() {
        return first;
    }
    (2..).map(|n| format!("{stem} ({n}){extension}")).find(|name| !folder.join(name).exists()).unwrap()
}

/// Cria pelo próprio Explorador, para valer o Ctrl+Z e o aviso de administrador, e já edita o nome.
fn create(place: &Place, stem: &str, extension: &str) -> Outcome {
    let folder = folder_of(place)?;
    let name = free_name(folder, stem, extension);
    let kind = if extension.is_empty() { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
    let make = || -> windows::core::Result<()> {
        unsafe {
            let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            operation.SetOperationFlags(FOF_ALLOWUNDO | FOFX_ADDUNDORECORD)?;
            let destination: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(folder), None)?;
            operation.NewItem(&destination, kind.0, &HSTRING::from(&name), PCWSTR::null(), None)?;
            operation.PerformOperations()
        }
    };
    make().map_err(text)?;
    let path = folder.join(&name);
    if !path.exists() {
        return Err(format!("“{name}” não foi criado."));
    }
    // Sem a janela por perto o item já existe; só não dá para editar o nome.
    if let Ok(view) = shell::view(place.explorer()) {
        let _ = shell::edit_name(&view, &path);
    }
    Ok(None)
}

fn terminal(folder: &Path) -> Outcome {
    let args = terminal_args(folder);
    shell::open("wt.exe", &args)
        .or_else(|_| {
            let quoted = folder.to_string_lossy().replace('\'', "''");
            shell::open("powershell.exe", &format!("-NoExit -Command \"Set-Location -LiteralPath '{quoted}'\""))
        })
        .map(|_| None)
}

/// No Windows Terminal o `;` separa comandos, e uma barra antes das aspas (`C:\"`) as anularia.
fn terminal_args(folder: &Path) -> String {
    let folder = folder.to_string_lossy().replace(';', "\\;");
    let dot = if folder.ends_with('\\') { "." } else { "" };
    format!("-d \"{folder}{dot}\"")
}

fn copy_path(place: &Place) -> Outcome {
    let paths: Vec<_> = if place.selection.is_empty() {
        vec![folder_of(place)?.to_string_lossy()]
    } else {
        place.selection.iter().map(|p| p.to_string_lossy()).collect()
    };
    set_clipboard(&paths.join("\r\n")).map_err(text)?;
    Ok(Some(if paths.len() == 1 { "Caminho copiado".into() } else { format!("{} caminhos copiados", paths.len()) }))
}

fn set_clipboard(content: &str) -> windows::core::Result<()> {
    let wide: Vec<u16> = content.encode_utf16().chain([0]).collect();
    unsafe {
        OpenClipboard(None)?;
        let write = || -> windows::core::Result<()> {
            EmptyClipboard()?;
            let memory = GlobalAlloc(GMEM_MOVEABLE, size_of_val(&wide[..]))?;
            std::ptr::copy_nonoverlapping(wide.as_ptr(), GlobalLock(memory) as *mut u16, wide.len());
            let _ = GlobalUnlock(memory);
            // Daqui em diante a memória é do Windows.
            SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0)))?;
            Ok(())
        };
        let result = write();
        let _ = CloseClipboard();
        result
    }
}

fn compress(place: &Place) -> Outcome {
    let folder = folder_of(place)?;
    let stem = match &place.selection[..] {
        [] => return Err("Selecione antes o que quer compactar.".into()),
        [one] if one.is_dir() => one.file_name(),
        [one] => one.file_stem(),
        _ => folder.file_name(),
    };
    let stem = stem.map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Arquivos".into());
    let name = free_name(folder, &stem, ".zip");
    let (partial, done) = (folder.join(format!("{name}.parcial")), folder.join(&name));
    let result = zip_items(&place.selection, &partial).and_then(|_| fs::rename(&partial, &done));
    if let Err(e) = result {
        let _ = fs::remove_file(&partial);
        return Err(format!("Não foi possível compactar: {e}"));
    }
    Ok(Some(format!("Criado: {name}")))
}

fn zip_items(items: &[PathBuf], output: &Path) -> io::Result<()> {
    let mut zip = zip::ZipWriter::new(File::create_new(output)?);
    for item in items {
        add_to_zip(&mut zip, item, item.parent().unwrap_or(item))?;
    }
    zip.finish()?;
    Ok(())
}

fn add_to_zip(zip: &mut zip::ZipWriter<File>, path: &Path, base: &Path) -> io::Result<()> {
    let info = fs::symlink_metadata(path)?;
    // Um atalho de pasta pode apontar para fora ou para si mesmo.
    if info.file_type().is_symlink() {
        return Ok(());
    }
    let name = path.strip_prefix(base).unwrap_or(path).to_string_lossy().replace('\\', "/");
    let options = zip::write::SimpleFileOptions::default().large_file(info.len() >= u32::MAX as u64);
    if info.is_dir() {
        zip.add_directory(name, options)?;
        for entry in fs::read_dir(path)? {
            add_to_zip(zip, &entry?.path(), base)?;
        }
        return Ok(());
    }
    zip.start_file(name, options)?;
    io::copy(&mut File::open(path)?, zip)?;
    Ok(())
}

fn toggle_hidden_files() -> Outcome {
    // Primeiro bit do SHELLSTATE: fShowAllObjects.
    const SHOW_ALL: i32 = 1;
    let mut state = SHELLSTATEA::default();
    unsafe { SHGetSetSettings(Some(&mut state), SSF_SHOWALLOBJECTS, false) };
    let show = state._bitfield1 & SHOW_ALL == 0;
    state._bitfield1 ^= SHOW_ALL;
    unsafe { SHGetSetSettings(Some(&mut state), SSF_SHOWALLOBJECTS, true) };
    for hwnd in windows_where(|hwnd| class_name(hwnd) == "CabinetWClass") {
        if let Ok(view) = shell::view(Some(hwnd)) {
            let _ = unsafe { view.Refresh() };
        }
    }
    if let Ok(view) = shell::view(None) {
        let _ = unsafe { view.Refresh() };
    }
    Ok(Some(if show { "Arquivos ocultos à mostra" } else { "Arquivos ocultos escondidos" }.into()))
}

fn windows_where(keep: impl Fn(HWND) -> bool) -> Vec<HWND> {
    unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> windows::core::BOOL {
        unsafe { (*(list.0 as *mut Vec<HWND>)).push(hwnd) };
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut all as *mut _ as isize)) };
    all.retain(|hwnd| keep(*hwnd));
    all
}

fn toggle_desktop_icons() -> Outcome {
    // Comando do menu "Exibir > Mostrar ícones da área de trabalho".
    const TOGGLE_ICONS: usize = 0x7402;
    let icons = windows_where(|hwnd| matches!(class_name(hwnd).as_str(), "Progman" | "WorkerW"))
        .into_iter()
        .find_map(|hwnd| unsafe { FindWindowExW(Some(hwnd), None, w!("SHELLDLL_DefView"), None) }.ok())
        .ok_or("Não encontrei a área de trabalho.")?;
    unsafe { PostMessageW(Some(icons), WM_COMMAND, WPARAM(TOGGLE_ICONS), LPARAM(0)) }.map_err(text)?;
    Ok(None)
}

/// Propriedades do disco indicado, da seleção ou da pasta aberta.
fn properties(place: &Place, arg: Option<&str>) -> Outcome {
    let paths = match arg {
        Some(_) => vec![PathBuf::from(format!("{}\\", drive(arg)?))],
        None if place.selection.is_empty() => vec![folder_of(place)?.to_path_buf()],
        None => place.selection.clone(),
    };
    let show = || -> windows::core::Result<()> {
        unsafe {
            if let [path] = &paths[..] {
                let file = HSTRING::from(path.as_path());
                return ShellExecuteExW(&mut SHELLEXECUTEINFOW {
                    cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
                    fMask: SEE_MASK_INVOKEIDLIST | SEE_MASK_FLAG_NO_UI,
                    lpVerb: w!("properties"),
                    lpFile: PCWSTR(file.as_ptr()),
                    nShow: SW_SHOWNORMAL.0,
                    ..Default::default()
                });
            }
            let pidls = paths.iter().map(|p| shell::Pidl::parse(p)).collect::<windows::core::Result<Vec<_>>>()?;
            let raw: Vec<_> = pidls.iter().map(|p| p.0 as *const _).collect();
            let items = SHCreateShellItemArrayFromIDLists(&raw)?;
            let data: IDataObject = items.BindToHandler(None, &BHID_DataObject)?;
            SHMultiFileProperties(&data, 0)
        }
    };
    show().map(|_| None).map_err(text)
}

fn toggle_topmost(hwnd: HWND) -> Outcome {
    let on_top = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0;
    let order = if on_top { HWND_NOTOPMOST } else { HWND_TOPMOST };
    unsafe { SetWindowPos(hwnd, Some(order), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }.map_err(refused)?;
    Ok(Some(if on_top { "Janela solta" } else { "Janela fixada no topo" }.into()))
}

/// Parte da tela ocupada por cada posição: esquerda, topo, largura e altura, em metades.
fn snap_area(position: &str, work: RECT) -> Option<RECT> {
    let (x, y, w, h) = match position {
        "left" => (0, 0, 1, 2),
        "right" => (1, 0, 1, 2),
        "top" => (0, 0, 2, 1),
        "bottom" => (0, 1, 2, 1),
        "top-left" => (0, 0, 1, 1),
        "top-right" => (1, 0, 1, 1),
        "bottom-left" => (0, 1, 1, 1),
        "bottom-right" => (1, 1, 1, 1),
        _ => return None,
    };
    let (width, height) = (work.right - work.left, work.bottom - work.top);
    Some(RECT {
        left: work.left + width * x / 2,
        top: work.top + height * y / 2,
        right: work.left + width * (x + w) / 2,
        bottom: work.top + height * (y + h) / 2,
    })
}

fn snap(hwnd: HWND, position: &str) -> Outcome {
    unsafe {
        let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut monitor);
        let area = snap_area(position, monitor.rcWork).ok_or("Escolha uma posição.")?;
        let _ = ShowWindow(hwnd, SW_RESTORE);
        // A janela tem uma borda invisível; sem descontá-la sobra um vão entre as metades.
        let (mut outer, mut visible) = (RECT::default(), RECT::default());
        GetWindowRect(hwnd, &mut outer).map_err(refused)?;
        let size = size_of::<RECT>() as u32;
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut visible as *mut _ as *mut _, size).is_err() {
            visible = outer;
        }
        let left = area.left - (visible.left - outer.left);
        let top = area.top - (visible.top - outer.top);
        let right = area.right + (outer.right - visible.right);
        let bottom = area.bottom + (outer.bottom - visible.bottom);
        SetWindowPos(hwnd, None, left, top, right - left, bottom - top, SWP_NOZORDER | SWP_NOACTIVATE).map_err(refused)?;
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(path: Option<PathBuf>, selection: Vec<PathBuf>) -> Place {
        Place { kind: Kind::Folder, name: String::new(), hwnd: 0, path, selection, drive: None }
    }

    #[test]
    fn acao_perigosa_sem_confirmacao_nao_roda() {
        for id in NEED_CONFIRMATION {
            assert_eq!(run(id, None, &place(None, vec![])), Err("Essa ação precisa de confirmação.".into()));
        }
    }

    #[test]
    fn disco_so_aceita_letra_e_dois_pontos() {
        assert_eq!(drive(Some("C:")), Ok("C:"));
        for bad in [None, Some(""), Some("C"), Some("c:"), Some("C:\\ /x"), Some("CC:")] {
            assert!(drive(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn nome_repetido_ganha_numero() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(free_name(dir.path(), "Nova pasta", ""), "Nova pasta");
        fs::create_dir(dir.path().join("Nova pasta")).unwrap();
        fs::create_dir(dir.path().join("Nova pasta (2)")).unwrap();
        assert_eq!(free_name(dir.path(), "Nova pasta", ""), "Nova pasta (3)");
    }

    #[test]
    fn terminal_abre_em_raiz_e_em_pasta_com_ponto_e_virgula() {
        assert_eq!(terminal_args(Path::new(r"C:\")), r#"-d "C:\.""#);
        assert_eq!(terminal_args(Path::new(r"C:\a;b c")), r#"-d "C:\a\;b c""#);
    }

    #[test]
    fn metades_e_quartos_cobrem_a_area_sem_sobra() {
        let work = RECT { left: 1920, top: 0, right: 3841, bottom: 1041 };
        let (left, right) = (snap_area("left", work).unwrap(), snap_area("right", work).unwrap());
        assert_eq!((left.left, left.right, right.right), (1920, right.left, 3841));
        let corner = snap_area("bottom-right", work).unwrap();
        assert_eq!((corner.right, corner.bottom), (3841, 1041));
        assert!(snap_area("", work).is_none());
    }

    #[test]
    fn compacta_pasta_e_arquivo_com_acento_e_nao_deixa_parcial() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("Mídia/vazia")).unwrap();
        fs::write(dir.path().join("Mídia/ação.txt"), "olá").unwrap();
        fs::write(dir.path().join("solto.txt"), "x").unwrap();
        let items = vec![dir.path().join("Mídia"), dir.path().join("solto.txt")];
        let message = compress(&place(Some(dir.path().into()), items)).unwrap().unwrap();
        let name = message.strip_prefix("Criado: ").unwrap();
        let mut zip = zip::ZipArchive::new(File::open(dir.path().join(name)).unwrap()).unwrap();
        let mut names: Vec<_> = zip.file_names().map(|name| name.unwrap().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["Mídia/", "Mídia/ação.txt", "Mídia/vazia/", "solto.txt"]);
        assert_eq!(io::read_to_string(zip.by_name("Mídia/ação.txt").unwrap()).unwrap(), "olá");
        assert!(!dir.path().join(format!("{name}.parcial")).exists());
    }

    #[test]
    fn compactar_que_falha_apaga_o_parcial() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("sumiu.txt");
        assert!(compress(&place(Some(dir.path().into()), vec![missing])).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn pasta_que_nao_esta_no_disco_explica_o_motivo() {
        for id in ["new-folder", "terminal-here", "copy-path", "properties"] {
            assert!(run(id, None, &place(None, vec![])).unwrap_err().contains("pasta do disco"), "{id}");
        }
    }
}
