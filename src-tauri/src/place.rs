//! Em que lugar do Windows o menu foi aberto.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND, POINT};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetClassNameW, GetWindowThreadProcessId, WindowFromPoint, GA_ROOT,
};

use crate::{apps, shell};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Desktop,
    Folder,
    Drives,
    Program,
}

#[derive(Clone, Debug, Serialize)]
pub struct Place {
    pub kind: Kind,
    pub name: String,
    #[serde(skip)]
    pub hwnd: isize,
    #[serde(skip)]
    pub path: Option<PathBuf>,
    #[serde(skip)]
    pub selection: Vec<PathBuf>,
    /// Disco selecionado em Este Computador, ex.: `C:`.
    pub drive: Option<String>,
}

impl Place {
    pub fn window(&self) -> HWND {
        HWND(self.hwnd as *mut _)
    }

    /// Janela do Explorador; a área de trabalho não tem uma própria.
    pub fn explorer(&self) -> Option<HWND> {
        (self.kind != Kind::Desktop).then(|| self.window())
    }
}

fn kind_of(class: &str) -> Kind {
    match class {
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" => Kind::Desktop,
        "CabinetWClass" => Kind::Folder,
        _ => Kind::Program,
    }
}

/// O lugar é a janela embaixo do cursor. Precisa do COM iniciado na thread.
pub fn detect(point: POINT) -> Place {
    let hwnd = unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) };
    let mut place = Place {
        kind: kind_of(&class_name(hwnd)),
        name: String::new(),
        hwnd: hwnd.0 as isize,
        path: None,
        selection: Vec::new(),
        drive: None,
    };
    match place.kind {
        Kind::Program => {
            place.name = process_path(hwnd).map(|exe| apps::program_name(&exe)).unwrap_or_else(|| "Programa".into());
        }
        Kind::Desktop => {
            place.name = "Área de trabalho".into();
            place.path = std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("Desktop"));
            read_folder(&mut place);
        }
        _ => {
            place.name = "Explorador".into();
            read_folder(&mut place);
        }
    }
    place
}

fn read_folder(place: &mut Place) {
    let Ok(view) = shell::view(place.explorer()) else { return };
    place.selection = shell::selection(&view);
    let Ok(folder) = shell::folder(&view) else { return };
    if folder.is_this_pc {
        place.kind = Kind::Drives;
        place.drive = place.selection.first().and_then(|root| Some(root.to_str()?.strip_suffix('\\')?.to_string()));
    }
    if place.kind != Kind::Desktop {
        place.name = folder.name;
        place.path = folder.path;
    } else if folder.path.is_some() {
        place.path = folder.path;
    }
}

pub fn class_name(hwnd: HWND) -> String {
    let mut buffer = [0u16; 128];
    let length = unsafe { GetClassNameW(hwnd, &mut buffer) };
    String::from_utf16_lossy(&buffer[..length as usize])
}

pub fn process_path(hwnd: HWND) -> Option<PathBuf> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        let result = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length);
        let _ = CloseHandle(process);
        result.ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(&buffer[..length as usize])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_classe_da_janela_diz_o_lugar() {
        assert_eq!(kind_of("Progman"), Kind::Desktop);
        assert_eq!(kind_of("WorkerW"), Kind::Desktop);
        assert_eq!(kind_of("Shell_TrayWnd"), Kind::Desktop);
        assert_eq!(kind_of("CabinetWClass"), Kind::Folder);
        assert_eq!(kind_of("MozillaWindowClass"), Kind::Program);
    }
}
