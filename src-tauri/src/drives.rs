//! Discos do computador: espaço livre e ejeção.

use std::sync::mpsc;
use std::time::Duration;

use serde::Serialize;
use windows::core::{HSTRING, PCSTR};
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows::Win32::UI::Shell::{
    IContextMenu, IShellItem, SHCreateItemFromParsingName, BHID_SFUIObject, CMF_NORMAL, CMINVOKECOMMANDINFO,
};
use windows::Win32::UI::WindowsAndMessaging::{CreatePopupMenu, DestroyMenu, SW_SHOWNORMAL};

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Local,
    Removable,
    Network,
}

#[derive(Clone, Debug, Serialize)]
pub struct Drive {
    /// Ex.: `C:`.
    letter: String,
    label: String,
    kind: Kind,
    /// Zero quando o disco não respondeu (rede fora do ar, leitor vazio).
    total: u64,
    free: u64,
}

// Respostas de GetDriveTypeW.
const REMOVABLE: u32 = 2;
const NETWORK: u32 = 4;
const CDROM: u32 = 5;

/// Um disco de rede fora do ar pode demorar muito; quem não responder em 800 ms vem sem o espaço.
pub fn list() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    let (sender, answers) = mpsc::channel();
    let mut drives: Vec<Drive> = (0..26u8)
        .filter(|bit| mask & (1 << bit) != 0)
        .map(|bit| {
            let letter = format!("{}:", (b'A' + bit) as char);
            let (sender, asked) = (sender.clone(), letter.clone());
            std::thread::spawn(move || sender.send(read(asked)));
            Drive { letter, label: "Sem resposta".into(), kind: Kind::Network, total: 0, free: 0 }
        })
        .collect();
    drop(sender);
    let deadline = std::time::Instant::now() + Duration::from_millis(800);
    while let Ok(answer) = answers.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
        if let Some(drive) = drives.iter_mut().find(|d| d.letter == answer.letter) {
            *drive = answer;
        }
    }
    drives
}

fn read(letter: String) -> Drive {
    let root = HSTRING::from(format!("{letter}\\"));
    let mut name = [0u16; 261];
    let (mut free, mut total) = (0, 0);
    let drive_type = unsafe {
        let _ = GetVolumeInformationW(&root, Some(&mut name), None, None, None, None);
        let _ = GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut total), None);
        GetDriveTypeW(&root)
    };
    let length = name.iter().position(|c| *c == 0).unwrap_or(0);
    let (kind, unnamed) = match drive_type {
        REMOVABLE => (Kind::Removable, "Removível"),
        CDROM => (Kind::Removable, "CD/DVD"),
        NETWORK => (Kind::Network, "Rede"),
        _ => (Kind::Local, "Disco local"),
    };
    let label = if length > 0 { String::from_utf16_lossy(&name[..length]) } else { unnamed.into() };
    Drive { letter, label, kind, total, free }
}

/// Usa o próprio "Ejetar" do Windows, que espera as gravações terminarem.
pub fn eject(letter: &str) -> Result<(), String> {
    let run = || -> windows::core::Result<()> {
        unsafe {
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(format!("{letter}\\")), None)?;
            let menu: IContextMenu = item.BindToHandler(None, &BHID_SFUIObject)?;
            let popup = CreatePopupMenu()?;
            let result = menu.QueryContextMenu(popup, 0, 1, 0x7fff, CMF_NORMAL).ok().and_then(|_| {
                menu.InvokeCommand(&CMINVOKECOMMANDINFO {
                    cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                    lpVerb: PCSTR(c"eject".as_ptr() as *const u8),
                    nShow: SW_SHOWNORMAL.0,
                    ..Default::default()
                })
            });
            let _ = DestroyMenu(popup);
            result
        }
    };
    run().map_err(|_| format!("O disco {letter} não pode ser ejetado."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_disco_do_windows_aparece_com_espaco() {
        let system = std::env::var("SystemDrive").unwrap();
        let drive = list().into_iter().find(|d| d.letter == system).expect("disco do Windows");
        assert!(drive.total > drive.free && drive.free > 0);
        assert_eq!(drive.kind, Kind::Local);
    }
}
