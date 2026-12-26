//! Preferências do usuário, em `config.json` na pasta de dados do app.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::place::Kind;

const FILE: &str = "config.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub hotkey_tools: String,
    pub hotkey_apps: String,
    /// Atalhos de cada lugar, na ordem. Lugar ausente usa a lista padrão da página.
    pub menus: HashMap<Kind, Vec<String>>,
    pub pinned: Vec<String>,
    pub hidden: Vec<String>,
    pub autostart: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey_tools: "Alt+KeyQ".into(),
            hotkey_apps: "Alt+KeyP".into(),
            menus: HashMap::new(),
            pinned: Vec::new(),
            hidden: Vec::new(),
            autostart: true,
        }
    }
}

/// Lê um JSON da pasta de dados. Arquivo ilegível é guardado como `.invalido`, não apagado.
pub fn read_json<T: for<'a> Deserialize<'a> + Default>(dir: &Path, file: &str) -> T {
    let path = dir.join(file);
    let Ok(text) = fs::read_to_string(&path) else { return T::default() };
    serde_json::from_str(&text).unwrap_or_else(|_| {
        let _ = fs::rename(&path, path.with_extension("invalido"));
        T::default()
    })
}

/// Grava por troca de arquivo: uma queda no meio não deixa o JSON pela metade.
pub fn write_json<T: Serialize>(dir: &Path, file: &str, value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let temp = dir.join(format!("{file}.tmp"));
    fs::create_dir_all(dir)
        .and_then(|_| fs::write(&temp, text))
        .and_then(|_| fs::rename(&temp, dir.join(file)))
        .map_err(|e| format!("Não foi possível salvar {file}: {e}"))
}

pub fn exists(dir: &Path) -> bool {
    dir.join(FILE).exists()
}

pub fn load(dir: &Path) -> Config {
    read_json(dir, FILE)
}

pub fn save(dir: &Path, config: &Config) -> Result<(), String> {
    write_json(dir, FILE, config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn salva_e_le_a_mesma_configuracao() {
        let dir = tempfile::tempdir().unwrap();
        let config = Config {
            menus: HashMap::from([(Kind::Desktop, vec!["lock".into()])]),
            pinned: vec!["Chrome".into()],
            autostart: false,
            ..Config::default()
        };
        save(dir.path(), &config).unwrap();
        assert_eq!(load(dir.path()), config);
    }

    #[test]
    fn arquivo_estragado_volta_ao_padrao_e_fica_guardado() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE), "{quebrado").unwrap();
        assert_eq!(load(dir.path()), Config::default());
        assert!(dir.path().join("config.invalido").exists());
    }

    #[test]
    fn campo_que_falta_usa_o_padrao() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE), r#"{"pinned":["Chrome"]}"#).unwrap();
        let config = load(dir.path());
        assert_eq!(config.hotkey_tools, "Alt+KeyQ");
        assert_eq!(config.pinned, ["Chrome"]);
    }
}
