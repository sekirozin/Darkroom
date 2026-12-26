//! Janela do menu circular: aparece no cursor, recebe o teclado e some ao perder o foco.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY,
};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::actions::Outcome;
use crate::place::{self, Kind, Place};
use crate::{backdrop, shell, AppState, AppsMenu};

pub const LABEL: &str = "menu";
/// Lado da janela; a página desenha o disco no centro (ver `src/lib/ring.ts`).
const SIZE: i32 = 560;
/// Raio do disco maior, que precisa caber na tela mesmo com o cursor no canto.
const DISC: i32 = 250;
const NOTICE: (i32, i32) = (420, 72);
const NOTICE_TIME: Duration = Duration::from_millis(2200);

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Tools,
    Apps,
}

#[derive(Clone, Serialize)]
struct Opened {
    mode: Mode,
    place: Place,
    /// Atalhos escolhidos pelo usuário para este lugar; ausente usa o padrão da página.
    tools: Option<Vec<String>>,
    apps: Option<AppsMenu>,
}

#[derive(Clone, Serialize)]
struct Notice {
    text: String,
    error: bool,
}

#[derive(Default)]
pub struct Menu {
    open: AtomicBool,
    /// Muda a cada abertura ou aviso: o temporizador de um aviso antigo não fecha o menu novo.
    turn: AtomicU32,
    last: Mutex<Option<Last>>,
    /// O que está atrás do menu enquanto ele aparece.
    backdrop: Mutex<Option<Vec<u8>>>,
}

/// Última abertura do menu.
#[derive(Clone)]
struct Last {
    mode: Mode,
    place: Place,
    /// Janela que estava em uso.
    previous: isize,
}

fn last(app: &AppHandle) -> Option<Last> {
    app.state::<AppState>().menu.last.lock().unwrap().clone()
}

fn window(app: &AppHandle) -> Option<(WebviewWindow, HWND)> {
    let window = app.get_webview_window(LABEL)?;
    let hwnd = HWND(window.hwnd().ok()?.0);
    Some((window, hwnd))
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title("Darkroom")
        .inner_size(SIZE as f64, SIZE as f64)
        .decorations(false)
        .shadow(false)
        .transparent(true)
        .resizable(false)
        .always_on_top(true)
        .focused(false)
        .visible(false)
        .build()?;
    let hwnd = HWND(window.hwnd()?.0);
    // Janela de ferramenta: fora da barra de tarefas e do Alt+Tab.
    unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, GetWindowLongPtrW(hwnd, GWL_EXSTYLE) | WS_EX_TOOLWINDOW.0 as isize) };
    let handle = app.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Focused(false) => close(&handle),
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            close(&handle);
        }
        _ => {}
    });
    Ok(())
}

/// Abre os menus em ordem, fora da thread principal: perguntar ao Explorador pode demorar.
pub fn start(app: AppHandle) -> Sender<Mode> {
    let (sender, modes) = mpsc::channel();
    std::thread::spawn(move || {
        for mode in modes {
            let pressed = Instant::now();
            let key = pressed_key();
            {
                let _com = shell::Com::start();
                open(&app, mode);
            }
            // O aviso da biblioteca de atalhos atrasa até 50 ms, e o cursor já estaria em outro ícone.
            while key.is_some_and(is_down) {
                std::thread::sleep(Duration::from_millis(5));
            }
            let _ = app.emit_to(LABEL, "menu:release", pressed.elapsed().as_millis() as u64);
        }
    });
    sender
}

fn is_down(key: i32) -> bool {
    unsafe { GetAsyncKeyState(key) < 0 }
}

/// Tecla do atalho que está abaixada, sem contar Ctrl, Alt, Shift, Win e os botões do mouse.
fn pressed_key() -> Option<i32> {
    (0x08..0xFF).find(|key| !matches!(key, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5) && is_down(*key))
}

fn open(app: &AppHandle, mode: Mode) {
    let state = app.state::<AppState>();
    let menu = &state.menu;
    hide_alt_from_programs();
    if menu.open.load(Ordering::SeqCst) {
        cancel(app);
        // A mesma tecla fecha; a outra troca de menu.
        if last(app).is_some_and(|last| last.mode == mode) {
            return;
        }
    }
    // Tomar o foco de um jogo em tela cheia o minimizaria.
    if unsafe { SHQueryUserNotificationState() } == Ok(QUNS_RUNNING_D3D_FULL_SCREEN) {
        return;
    }
    let Some((window, hwnd)) = window(app) else { return };
    let mut point = POINT::default();
    let _ = unsafe { GetCursorPos(&mut point) };
    // Um aviso ainda na tela estaria embaixo do cursor e sairia na foto do fundo.
    clear(hwnd);
    let place = place::detect(point);
    let previous = unsafe { GetForegroundWindow() }.0 as isize;
    *menu.last.lock().unwrap() = Some(Last { mode, place: place.clone(), previous });

    let tools = state.config.lock().unwrap().menus.get(&place.kind).cloned();
    let apps = (mode == Mode::Apps).then(|| state.apps_menu());
    let area = area_at(point, (SIZE, SIZE), DISC);
    *menu.backdrop.lock().unwrap() = backdrop::capture(area);
    let _ = window.emit_to(LABEL, "menu:open", Opened { mode, place, tools, apps });
    menu.turn.fetch_add(1, Ordering::SeqCst);
    menu.open.store(true, Ordering::SeqCst);
    show(hwnd, area, true);
}

/// Esconde a janela e, se ela estava à vista, espera a tela ser redesenhada sem ela.
fn clear(hwnd: HWND) {
    unsafe {
        if ShowWindow(hwnd, SW_HIDE).as_bool() {
            let _ = DwmFlush();
        }
    }
}

/// Vazio se não deu para fotografar.
pub fn photo(app: &AppHandle) -> Vec<u8> {
    app.state::<AppState>().menu.backdrop.lock().unwrap().clone().unwrap_or_default()
}

/// Área da janela centralizada no ponto, recuando para que `reach` pixels em volta dele fiquem na tela.
fn area_at(point: POINT, (width, height): (i32, i32), reach: i32) -> RECT {
    unsafe {
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        let scale = |value: i32| value * dpi as i32 / 96;
        let center = keep_inside(point, info.rcMonitor, scale(reach));
        let (width, height) = (scale(width), scale(height));
        let (left, top) = (center.x - width / 2, center.y - height / 2);
        RECT { left, top, right: left + width, bottom: top + height }
    }
}

fn show(hwnd: HWND, area: RECT, activate: bool) {
    let (x, y, width, height) = (area.left, area.top, area.right - area.left, area.bottom - area.top);
    unsafe {
        // A primeira chamada pode trocar de monitor, e o Windows então muda o tamanho por conta própria.
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, width, height, SWP_NOACTIVATE);
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        if activate {
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

fn keep_inside(point: POINT, area: RECT, reach: i32) -> POINT {
    let clamp = |value: i32, low: i32, high: i32| value.min(high - reach).max(low + reach);
    POINT { x: clamp(point.x, area.left, area.right), y: clamp(point.y, area.top, area.bottom) }
}

fn close(app: &AppHandle) {
    if app.state::<AppState>().menu.open.swap(false, Ordering::SeqCst) {
        let _ = app.emit_to(LABEL, "menu:close", ());
        hide(app);
    }
}

fn hide(app: &AppHandle) {
    if let Some((_, hwnd)) = window(app) {
        let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
    }
    *app.state::<AppState>().menu.backdrop.lock().unwrap() = None;
}

/// Fecha sem escolher nada e volta para a janela que estava em uso.
pub fn cancel(app: &AppHandle) {
    if let Some(last) = last(app) {
        focus(HWND(last.previous as *mut _));
    }
    close(app);
}

/// Fecha para executar um atalho e devolve o lugar em que o menu foi aberto.
pub fn finish(app: &AppHandle) -> Result<Place, String> {
    let Last { place, previous, .. } = last(app).ok_or("Abra o menu primeiro.")?;
    // O foco muda enquanto ainda é nosso; depois de esconder a janela o Windows não deixaria.
    focus(match place.kind {
        Kind::Desktop => unsafe { GetShellWindow() },
        Kind::Folder | Kind::Drives => place.window(),
        Kind::Program => HWND(previous as *mut _),
    });
    close(app);
    Ok(place)
}

fn focus(hwnd: HWND) {
    unsafe {
        // Deixa o programa que vamos abrir vir para a frente.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Mostra o resultado por um instante, sem tomar o foco.
pub fn notice(app: &AppHandle, outcome: Outcome) {
    let notice = match outcome {
        Ok(None) => return,
        Ok(Some(text)) => Notice { text, error: false },
        Err(text) => Notice { text, error: true },
    };
    let Some((_, hwnd)) = window(app) else { return };
    let menu = &app.state::<AppState>().menu;
    if menu.open.load(Ordering::SeqCst) {
        return;
    }
    let turn = menu.turn.fetch_add(1, Ordering::SeqCst) + 1;
    let mut point = POINT::default();
    let _ = unsafe { GetCursorPos(&mut point) };
    clear(hwnd);
    let area = area_at(point, NOTICE, NOTICE.0 / 2);
    *menu.backdrop.lock().unwrap() = backdrop::capture(area);
    let _ = app.emit_to(LABEL, "menu:notice", notice);
    show(hwnd, area, false);
    std::thread::sleep(NOTICE_TIME);
    if menu.turn.load(Ordering::SeqCst) == turn {
        let _ = app.emit_to(LABEL, "menu:close", ());
        hide(app);
    }
}

/// Soltar o Alt sozinho abre a barra de menus do programa em foco. Uma tecla sem função no meio evita isso.
fn hide_alt_from_programs() {
    const UNASSIGNED: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
    let key = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: UNASSIGNED, dwFlags: flags, ..Default::default() } },
    };
    unsafe { SendInput(&[key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perto_da_borda_o_menu_recua_para_caber() {
        let second = RECT { left: 1920, top: 0, right: 3840, bottom: 1080 };
        let at = |x, y| {
            let p = keep_inside(POINT { x, y }, second, 250);
            (p.x, p.y)
        };
        assert_eq!(at(2800, 500), (2800, 500));
        assert_eq!(at(1920, 0), (2170, 250));
        assert_eq!(at(3839, 1079), (3590, 830));
    }
}
