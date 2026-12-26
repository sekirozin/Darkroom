//! Darkroom: menu circular de atalhos do Windows (Alt+Q) e de apps (Alt+P).

mod actions;
mod apps;
mod autostart;
mod backdrop;
mod config;
mod drives;
mod menu;
mod place;
mod shell;
mod usage;
mod volume;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use serde::Serialize;
use tauri::menu::{Menu as TrayMenu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::window::{Effect, EffectsBuilder};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use apps::{App, Apps, Entry, LabEntry};
use config::Config;
use menu::{Menu, Mode};
use usage::Usage;

const SETTINGS: &str = "settings";

#[derive(Clone, Serialize)]
pub struct AppsMenu {
    ring: Vec<Entry>,
    lab: Vec<LabEntry>,
}

pub struct AppState {
    dir: PathBuf,
    config: Mutex<Config>,
    menu: Menu,
    apps: Arc<Apps>,
    /// Vazio até a primeira leitura do menu Iniciar terminar.
    usage: OnceLock<Arc<Usage>>,
    hotkeys: Mutex<std::sync::mpsc::Sender<Mode>>,
    /// Motivo de os atalhos não estarem valendo.
    hotkey_problem: Mutex<Option<String>>,
}

impl AppState {
    fn apps_menu(&self) -> AppsMenu {
        let config = self.config.lock().unwrap().clone();
        let ranked = self.usage.get().map(|usage| usage.ranked()).unwrap_or_default();
        AppsMenu { ring: self.apps.ring(&config, &ranked), lab: apps::lab_entries() }
    }
}

// `async`: fora da thread principal, que precisa ficar livre para desenhar as janelas.

#[tauri::command(async)]
fn run_tool(app: AppHandle, id: String, arg: Option<String>) {
    let _com = shell::Com::start();
    let outcome = menu::finish(&app).and_then(|place| {
        if !actions::needs_main_thread(&id) {
            return actions::run(&id, arg.as_deref(), &place);
        }
        let (sender, answer) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let _ = sender.send(actions::run(&id, arg.as_deref(), &place));
        })
        .map_err(|e| e.to_string())?;
        answer.recv().map_err(|e| e.to_string())?
    });
    menu::notice(&app, outcome);
}

#[tauri::command(async)]
fn launch_app(app: AppHandle, id: String) {
    let _com = shell::Com::start();
    let outcome = menu::finish(&app).and_then(|_| apps::launch(&id)).map(|_| None);
    menu::notice(&app, outcome);
}

#[tauri::command(async)]
fn close_menu(app: AppHandle) {
    menu::cancel(&app);
}

#[tauri::command]
fn backdrop(app: AppHandle) -> tauri::ipc::Response {
    tauri::ipc::Response::new(menu::photo(&app))
}

#[tauri::command(async)]
fn apps_menu(state: State<AppState>) -> AppsMenu {
    let _com = shell::Com::start();
    state.apps_menu()
}

/// Relê o menu Iniciar, para achar o que foi instalado depois que o Darkroom abriu.
#[tauri::command(async)]
fn installed_apps(state: State<AppState>) -> Vec<App> {
    let _com = shell::Com::start();
    state.apps.refresh();
    state.apps.installed()
}

#[tauri::command(async)]
fn app_entries(state: State<AppState>, ids: Vec<String>) -> Vec<Entry> {
    let _com = shell::Com::start();
    ids.iter().filter_map(|id| state.apps.entry(id)).collect()
}

#[tauri::command(async)]
fn volume(level: Option<f32>, muted: Option<bool>) -> Result<volume::Volume, String> {
    let _com = shell::Com::start();
    volume::change(level, muted).map_err(|e| format!("Sem saída de som: {}", e.message()))
}

#[tauri::command(async)]
fn list_drives() -> Vec<drives::Drive> {
    drives::list()
}

#[tauri::command]
fn get_config(state: State<AppState>) -> Config {
    state.config.lock().unwrap().clone()
}

#[tauri::command]
fn hotkey_problem(state: State<AppState>) -> Option<String> {
    state.hotkey_problem.lock().unwrap().clone()
}

/// Com os atalhos novos recusados, os antigos continuam valendo e nada é salvo.
#[tauri::command(async)]
fn save_config(app: AppHandle, state: State<AppState>, config: Config) -> Result<(), String> {
    let old = state.config.lock().unwrap().clone();
    if let Err(problem) = register_hotkeys(&app, &config) {
        let _ = register_hotkeys(&app, &old);
        return Err(problem);
    }
    *state.hotkey_problem.lock().unwrap() = None;
    if config.autostart != old.autostart {
        autostart::set(config.autostart)?;
    }
    config::save(&state.dir, &config)?;
    *state.config.lock().unwrap() = config;
    Ok(())
}

/// Solta os atalhos enquanto o usuário grava outros; se não, o menu abriria no lugar.
#[tauri::command(async)]
fn pause_hotkeys(app: AppHandle, state: State<AppState>, paused: bool) -> Result<(), String> {
    if paused {
        return app.global_shortcut().unregister_all().map_err(|e| e.to_string());
    }
    let config = state.config.lock().unwrap().clone();
    register_hotkeys(&app, &config)
}

#[tauri::command(async)]
fn open_settings(app: AppHandle) -> Result<(), String> {
    menu::cancel(&app);
    show_settings(&app).map_err(|e| e.to_string())
}

fn show_settings(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(SETTINGS) {
        window.unminimize()?;
        window.show()?;
        return window.set_focus();
    }
    let window = WebviewWindowBuilder::new(app, SETTINGS, WebviewUrl::App("index.html?view=settings".into()))
        .title("Darkroom")
        .inner_size(860.0, 640.0)
        .min_inner_size(720.0, 520.0)
        .center()
        .theme(Some(tauri::Theme::Dark))
        // Acrílico do próprio Windows, que acompanha o que está atrás da janela.
        .transparent(true)
        // Sem isto a janela pinta um fundo branco por cima do acrílico.
        .background_color(tauri::window::Color(0, 0, 0, 0))
        .effects(EffectsBuilder::new().effect(Effect::Acrylic).build())
        // Sem isto o Windows trata o arraste dos atalhos como arquivo solto na janela.
        .disable_drag_drop_handler()
        .build()?;
    let app = app.clone();
    window.on_window_event(move |event| {
        // Fechada no meio da gravação de uma tecla, a janela deixaria os atalhos desligados.
        if let WindowEvent::Destroyed = event {
            let config = app.state::<AppState>().config.lock().unwrap().clone();
            let _ = register_hotkeys(&app, &config);
        }
    });
    Ok(())
}

fn register_hotkeys(app: &AppHandle, config: &Config) -> Result<(), String> {
    let shortcuts = app.global_shortcut();
    shortcuts.unregister_all().map_err(|e| e.to_string())?;
    if config.hotkey_tools == config.hotkey_apps {
        return Err("Os dois menus não podem usar a mesma tecla.".into());
    }
    for (keys, mode) in [(&config.hotkey_tools, Mode::Tools), (&config.hotkey_apps, Mode::Apps)] {
        let shortcut: Shortcut = keys.parse().map_err(|_| format!("Atalho inválido: {keys}"))?;
        shortcuts
            .on_shortcut(shortcut, move |app, _, event| {
                if event.state == ShortcutState::Pressed {
                    let _ = app.state::<AppState>().hotkeys.lock().unwrap().send(mode);
                }
            })
            .map_err(|_| format!("{} já está em uso por outro programa.", keys.replace("Key", "")))?;
    }
    Ok(())
}

fn setup(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let dir = app.path().app_data_dir()?;
    let first_run = !config::exists(&dir);
    let config = config::load(&dir);
    let apps = Arc::new(Apps::default());
    app.manage(AppState {
        dir: dir.clone(),
        config: Mutex::new(config.clone()),
        menu: Menu::default(),
        apps: apps.clone(),
        usage: OnceLock::new(),
        hotkeys: Mutex::new(menu::start(app.clone())),
        hotkey_problem: Mutex::default(),
    });
    menu::create(app)?;

    let handle = app.clone();
    usage::start(dir.clone(), apps, move |usage| {
        let state = handle.state::<AppState>();
        let _ = state.usage.set(usage);
        // Deixa os ícones prontos: a primeira abertura do Alt+P não espera por eles.
        state.apps_menu();
    });

    let settings = MenuItem::with_id(app, "settings", "Ajustes", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::new()
        .tooltip("Darkroom")
        .menu(&TrayMenu::with_items(app, &[&settings, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "quit" => app.exit(0),
            _ => open_settings_later(app),
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                open_settings_later(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;

    let problem = register_hotkeys(app, &config).err();
    let has_problem = problem.is_some();
    *app.state::<AppState>().hotkey_problem.lock().unwrap() = problem;
    if first_run {
        config::save(&dir, &config)?;
        let _ = autostart::set(config.autostart);
    }
    if first_run || has_problem {
        open_settings_later(app);
    }
    Ok(())
}

/// Criar uma janela dentro de um evento da thread principal trava o WebView2.
fn open_settings_later(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = show_settings(&app);
    });
}

pub fn run() {
    tauri::Builder::default()
        // Abrir o app de novo mostra os ajustes da cópia que já está rodando.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| open_settings_later(app)))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            run_tool,
            launch_app,
            close_menu,
            backdrop,
            apps_menu,
            installed_apps,
            app_entries,
            volume,
            list_drives,
            get_config,
            hotkey_problem,
            save_config,
            pause_hotkeys,
            open_settings,
        ])
        .setup(|app| setup(app.handle()))
        .build(tauri::generate_context!())
        .expect("erro ao iniciar o Darkroom")
        .run(|_, event| {
            // Fechar os ajustes não encerra o app: ele segue na bandeja.
            if let tauri::RunEvent::ExitRequested { api, code: None, .. } = event {
                api.prevent_exit();
            }
        });
}
