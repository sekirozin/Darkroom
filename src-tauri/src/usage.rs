//! Quais apps o usuário mais abre. A contagem fica só neste PC, em `usage.json`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_MORE_DATA, ERROR_SUCCESS, HWND};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Registry::{RegCloseKey, RegEnumValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, GetWindowThreadProcessId, EVENT_SYSTEM_FOREGROUND, MSG, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS,
};

use crate::apps::{App, Apps};
use crate::{config, place, shell};

const FILE: &str = "usage.json";
/// Ir e voltar da mesma janela em sequência conta como um uso só.
const SAME_USE: f64 = 10.0 * 60.0;
/// Em duas semanas sem uso, o app perde metade dos pontos.
const HALF_LIFE: f64 = 14.0 * 86_400.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Score {
    points: f64,
    /// Último uso contado, em segundos desde 1970.
    last: f64,
}

impl Score {
    fn at(&self, now: f64) -> f64 {
        self.points * 0.5f64.powf((now - self.last).max(0.0) / HALF_LIFE)
    }
}

pub struct Usage {
    dir: PathBuf,
    scores: Mutex<HashMap<String, Score>>,
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64()
}

impl Usage {
    /// Na primeira vez parte do histórico que o próprio Windows já guarda, para o menu não nascer vazio.
    pub fn load(dir: PathBuf, installed: &[App]) -> Self {
        let mut scores: HashMap<String, Score> = config::read_json(&dir, FILE);
        if scores.is_empty() {
            scores = from_windows_history(installed);
        }
        Self { dir, scores: Mutex::new(scores) }
    }

    fn count(&self, id: String, now: f64) {
        let mut scores = self.scores.lock().unwrap();
        let score = scores.entry(id).or_default();
        if now - score.last < SAME_USE {
            return;
        }
        *score = Score { points: score.at(now) + 1.0, last: now };
        // Sem disco a contagem segue na memória; não vale interromper o usuário.
        let _ = config::write_json(&self.dir, FILE, &*scores);
    }

    /// Do mais usado para o menos usado.
    pub fn ranked(&self) -> Vec<String> {
        let now = now();
        let scores = self.scores.lock().unwrap();
        let mut list: Vec<_> = scores.iter().map(|(id, score)| (id.clone(), score.at(now))).collect();
        list.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        list.into_iter().map(|(id, _)| id).collect()
    }
}

static WATCHER: OnceLock<(Arc<Apps>, Arc<Usage>)> = OnceLock::new();

/// Conta cada troca de janela ativa. Não retorna: use uma thread própria, com o COM iniciado.
pub fn watch(apps: Arc<Apps>, usage: Arc<Usage>) {
    if WATCHER.set((apps, usage)).is_err() {
        return;
    }
    unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, hwnd: HWND, _: i32, _: i32, _: u32, _: u32) {
    let Some((apps, usage)) = WATCHER.get() else { return };
    let Some(exe) = place::process_path(hwnd) else { return };
    // O Explorador ganha o foco a toda hora e ocuparia sempre o primeiro lugar.
    if exe.ends_with("explorer.exe") {
        return;
    }
    if let Some(id) = apps.identify(app_user_model_id(hwnd).as_deref(), &exe) {
        usage.count(id, now());
    }
}

/// Identidade que a janela, ou o programa dela, declara ao Windows.
fn app_user_model_id(hwnd: HWND) -> Option<String> {
    unsafe {
        let from_window = SHGetPropertyStoreForWindow::<IPropertyStore>(hwnd)
            .and_then(|store| store.GetValue(&PKEY_AppUserModel_ID))
            .map(|value| value.to_string())
            .unwrap_or_default();
        if !from_window.is_empty() {
            return Some(from_window);
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 256];
        let mut length = buffer.len() as u32;
        let result = GetApplicationUserModelId(process, &mut length, Some(PWSTR(buffer.as_mut_ptr())));
        let _ = CloseHandle(process);
        // O tamanho inclui o zero do fim.
        (result == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buffer[..length.saturating_sub(1) as usize]))
    }
}

const HISTORY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist\{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}\Count";

fn from_windows_history(installed: &[App]) -> HashMap<String, Score> {
    let entries: Vec<_> = read_history().iter().filter_map(|(name, data)| Some((rot13(name), history_score(data)?))).collect();
    without_factory_entries(entries)
        .into_iter()
        .filter_map(|(name, score)| {
            let app = installed.iter().find(|app| app.id.eq_ignore_ascii_case(&name))?;
            // Sem data do último uso, vale como recente.
            let last = if score.last > 0.0 { score.last } else { now() };
            (app.id != "Microsoft.Windows.Explorer").then(|| (app.id.clone(), Score { last, ..score }))
        })
        .collect()
}

/// Uma conta nova do Windows já nasce com Paint, Calculadora e outros "usados", todos no mesmo instante.
fn without_factory_entries(entries: Vec<(String, Score)>) -> Vec<(String, Score)> {
    let repeated = |last: f64| last > 0.0 && entries.iter().filter(|(_, other)| other.last == last).count() > 1;
    entries.iter().filter(|(_, score)| !repeated(score.last)).cloned().collect()
}

fn read_history() -> Vec<(String, Vec<u8>)> {
    let mut entries = Vec::new();
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(HISTORY), None, KEY_READ, &mut key) != ERROR_SUCCESS {
            return entries;
        }
        for index in 0.. {
            let (mut name, mut data) = ([0u16; 1024], [0u8; 128]);
            let (mut name_length, mut data_length) = (name.len() as u32, data.len() as u32);
            let result = RegEnumValueW(
                key,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_length,
                None,
                None,
                Some(data.as_mut_ptr()),
                Some(&mut data_length),
            );
            match result {
                ERROR_SUCCESS => {}
                // Resumo da sessão, bem maior que o registro de um app.
                ERROR_MORE_DATA => continue,
                _ => break,
            }
            entries.push((String::from_utf16_lossy(&name[..name_length as usize]), data[..data_length as usize].to_vec()));
        }
        let _ = RegCloseKey(key);
    }
    entries
}

/// Registro de um app: milissegundos em foco no byte 12 e o último uso, em FILETIME, no byte 60.
fn history_score(data: &[u8]) -> Option<Score> {
    const POINTS_PER_MINUTE: f64 = 0.2;
    let focused = u32::from_le_bytes(data.get(12..16)?.try_into().ok()?) as f64 / 60_000.0;
    let last = u64::from_le_bytes(data.get(60..68)?.try_into().ok()?) as f64 / 1e7;
    // Segundos entre 1601, início do FILETIME, e 1970.
    let last = (last - 11_644_473_600.0).max(0.0);
    // O teto evita que anos de histórico pesem mais que o uso de agora.
    (focused > 0.0).then(|| Score { points: (focused * POINTS_PER_MINUTE).min(10.0), last })
}

/// O Windows guarda os nomes desse histórico com as letras trocadas (ROT13).
fn rot13(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char,
            'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char,
            _ => c,
        })
        .collect()
}

/// Inicia o COM, prepara a lista de apps e a contagem e passa a observar as janelas.
pub fn start(dir: PathBuf, apps: Arc<Apps>, ready: impl FnOnce(Arc<Usage>) + Send + 'static) {
    std::thread::spawn(move || {
        let _com = shell::Com::start();
        apps.refresh();
        let usage = Arc::new(Usage::load(dir, &apps.installed()));
        ready(usage.clone());
        watch(apps, usage);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::RegQueryInfoKeyW;

    fn usage(dir: &tempfile::TempDir) -> Usage {
        Usage { dir: dir.path().into(), scores: Mutex::default() }
    }

    #[test]
    fn voltar_logo_para_a_mesma_janela_nao_conta_de_novo() {
        let dir = tempfile::tempdir().unwrap();
        let usage = usage(&dir);
        for at in [1000.0, 1060.0, 1000.0 + SAME_USE] {
            usage.count("a".into(), at);
        }
        let points = usage.scores.lock().unwrap()["a"].points;
        assert!(points > 1.99 && points <= 2.0, "{points}");
    }

    #[test]
    fn uso_recente_passa_na_frente_do_antigo() {
        let dir = tempfile::tempdir().unwrap();
        let usage = usage(&dir);
        let now = now();
        usage.scores.lock().unwrap().insert("velho".into(), Score { points: 10.0, last: now - 5.0 * HALF_LIFE });
        usage.count("novo".into(), now);
        assert_eq!(usage.ranked(), ["novo", "velho"]);
    }

    #[test]
    fn contagem_sobrevive_ao_reinicio() {
        let dir = tempfile::tempdir().unwrap();
        usage(&dir).count("a".into(), now());
        assert_eq!(Usage::load(dir.path().into(), &[]).ranked(), ["a"]);
    }

    #[test]
    fn le_o_historico_do_windows() {
        assert_eq!(rot13("Puebzr"), "Chrome");
        let mut data = [0u8; 72];
        assert_eq!(history_score(&data), None);
        data[12..16].copy_from_slice(&(15 * 60_000u32).to_le_bytes());
        assert_eq!(history_score(&data), Some(Score { points: 3.0, last: 0.0 }));
        data[60..68].copy_from_slice(&134_000_000_000_000_000u64.to_le_bytes());
        assert_eq!(history_score(&data).unwrap().last, 1_755_526_400.0);
        assert_eq!(history_score(&data[..20]), None);
    }

    #[test]
    fn apps_que_o_windows_ja_traz_como_usados_nao_contam() {
        let entry = |name: &str, last| (name.to_string(), Score { points: 1.0, last });
        let entries = vec![entry("Paint", 50.0), entry("Firefox", 70.0), entry("Calculadora", 50.0), entry("Claude", 0.0), entry("Terminal", 0.0)];
        let names: Vec<_> = without_factory_entries(entries).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["Firefox", "Claude", "Terminal"]);
    }

    /// PQA-778: o resumo da sessão vem antes dos apps e não cabe no espaço de leitura.
    #[test]
    fn a_leitura_do_historico_passa_do_resumo_da_sessao() {
        let mut key = HKEY::default();
        let opened = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(HISTORY), None, KEY_READ, &mut key) };
        if opened != ERROR_SUCCESS {
            return;
        }
        let mut total = 0;
        unsafe {
            let _ = RegQueryInfoKeyW(key, None, None, None, None, None, None, Some(&mut total), None, None, None, None);
            let _ = RegCloseKey(key);
        }
        assert!(read_history().len() as u32 + 1 >= total);
    }
}
