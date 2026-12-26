//! Iniciar com o Windows, pela chave `Run` do usuário.

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("Darkroom");

pub fn set(on: bool) -> Result<(), String> {
    // A versão de desenvolvimento não pode tomar o lugar da instalada.
    if cfg!(debug_assertions) {
        return Ok(());
    }
    let result = if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let command = HSTRING::from(format!("\"{}\"", exe.display()));
        // O tamanho é em bytes e inclui o zero do fim.
        let size = (command.len() as u32 + 1) * 2;
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(command.as_ptr() as *const _), size) }
    } else {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) }
    };
    match result {
        ERROR_SUCCESS => Ok(()),
        ERROR_FILE_NOT_FOUND if !on => Ok(()),
        error => Err(format!("Não foi possível mudar o início com o Windows: {}", error.to_hresult().message())),
    }
}
