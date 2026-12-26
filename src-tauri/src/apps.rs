//! Apps do Alt+P: os do menu Iniciar, os que o usuário mais usa e os da PugotiLab.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::Engine;
use serde::Serialize;
use windows::core::{Interface, HSTRING};
use windows::Win32::Foundation::{PROPERTYKEY, SIZE};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
    HBITMAP,
};
use windows::Win32::Storage::EnhancedStorage::{PKEY_FileDescription, PKEY_Link_TargetParsingPath};
use windows::Win32::UI::Shell::*;

use crate::config::Config;
use crate::shell;

/// Prefixo dos programas que não estão no menu Iniciar: o resto do id é o caminho.
const EXE: &str = "exe:";
/// Prefixo dos apps da PugotiLab.
const LAB: &str = "lab:";
/// Quantos apps cabem no anel de dentro.
const RING: usize = 10;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct App {
    pub id: String,
    pub name: String,
    /// Executável, quando o atalho do menu Iniciar aponta para um.
    #[serde(skip)]
    pub target: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct Entry {
    id: String,
    name: String,
    /// PNG em `data:`; ausente quando o Windows não tem um.
    icon: Option<String>,
}

struct LabApp {
    id: &'static str,
    name: &'static str,
    /// Dentro de `%LOCALAPPDATA%`.
    exe: Option<&'static str>,
    web: Option<&'static str>,
}

const fn lab(id: &'static str, name: &'static str, exe: Option<&'static str>, web: Option<&'static str>) -> LabApp {
    LabApp { id, name, exe, web }
}

const LAUNCHER_EXE: &str = r"PugotilabLauncher\PugotilabLauncher.exe";
const STORE: &str = "https://pugotilab.com/store";
const LAB_APPS: &[LabApp] = &[
    lab("kraken", "Kraken", Some(r"Kraken\kraken.exe"), None),
    lab("cloud", "Cloud", Some(r"Pugoticloud\pugoticloud-desktop.exe"), Some("https://cloud.pugotilab.com")),
    lab("pumic", "Pumic", Some(r"Pumic\pumic.exe"), None),
    lab("cine", "Cine", None, Some("https://cine.pugotilab.com")),
    lab("read", "Read", None, Some("https://read.pugotilab.com")),
    lab("tasks", "Tasks", None, Some("https://task.pugotilab.com")),
    lab("money", "Money", None, Some("https://finance.pugotilab.com")),
    lab("list", "List", None, Some("https://list.pugotilab.com")),
    lab("view", "View", None, Some("https://view.pugotilab.com")),
    lab("dice", "Dice", None, Some("https://dice.pugotilab.com")),
    lab("launcher", "Launcher", Some(LAUNCHER_EXE), None),
];

#[derive(Clone, Serialize)]
pub struct LabEntry {
    id: String,
    name: &'static str,
    /// Falso quando só dá para abrir o Launcher e instalar.
    available: bool,
}

fn local(relative: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(relative)
}

pub fn lab_entries() -> Vec<LabEntry> {
    LAB_APPS
        .iter()
        .map(|app| LabEntry {
            id: format!("{LAB}{}", app.id),
            name: app.name,
            available: app.web.is_some() || app.exe.is_some_and(|exe| local(exe).exists()),
        })
        .collect()
}

/// Um app da PugotiLab já tem lugar no anel de fora.
fn is_lab(app: &App) -> bool {
    let target = app.target.as_deref().or(app.id.strip_prefix(EXE)).unwrap_or_default().to_lowercase();
    LAB_APPS.iter().filter_map(|lab| lab.exe).any(|exe| target.ends_with(&format!("\\{}", exe.to_lowercase())))
}

/// Itens do menu Iniciar que não são o app em si.
fn is_noise(app: &App) -> bool {
    let name = app.name.to_lowercase();
    let target = app.target.as_deref().unwrap_or_default().to_lowercase();
    app.id.starts_with("http")
        || ["desinstalar", "uninstall"].iter().any(|word| name.contains(word))
        || [".url", ".chm", ".html", ".htm", ".txt", ".pdf", ".rtf"].iter().any(|end| target.ends_with(end))
}

#[derive(Default)]
pub struct Apps {
    installed: Mutex<Vec<App>>,
    icons: Mutex<HashMap<String, Option<String>>>,
}

impl Apps {
    /// Relê o menu Iniciar. Leva algumas centenas de milissegundos: fora da thread principal.
    pub fn refresh(&self) {
        if let Ok(found) = read_start_menu() {
            *self.installed.lock().unwrap() = found;
        }
    }

    pub fn installed(&self) -> Vec<App> {
        self.installed.lock().unwrap().clone()
    }

    pub fn entry(&self, id: &str) -> Option<Entry> {
        let app = self.find(id)?;
        Some(Entry { icon: self.icon(&app.id), id: app.id, name: app.name })
    }

    fn find(&self, id: &str) -> Option<App> {
        if let Some(path) = id.strip_prefix(EXE) {
            let path = Path::new(path);
            return path.exists().then(|| App { id: id.into(), name: program_name(path), target: None });
        }
        self.installed.lock().unwrap().iter().find(|app| app.id == id).cloned()
    }

    fn icon(&self, id: &str) -> Option<String> {
        if let Some(icon) = self.icons.lock().unwrap().get(id) {
            return icon.clone();
        }
        let icon = read_icon(&parsing_name(id));
        self.icons.lock().unwrap().insert(id.into(), icon.clone());
        icon
    }

    /// Id do app de uma janela: primeiro a identidade declarada ao Windows, depois o executável.
    pub fn identify(&self, app_id: Option<&str>, exe: &Path) -> Option<String> {
        identify(&self.installed.lock().unwrap(), app_id, exe)
    }

    /// Anel de dentro: fixados na ordem do usuário e, no que sobrar, os mais usados.
    pub fn ring(&self, config: &Config, ranked: &[String]) -> Vec<Entry> {
        let automatic = ranked.iter().filter(|id| {
            !config.pinned.contains(id) && !config.hidden.contains(id) && self.find(id).is_some_and(|app| !is_lab(&app))
        });
        config.pinned.iter().chain(automatic).filter_map(|id| self.entry(id)).take(RING).collect()
    }
}

fn identify(installed: &[App], app_id: Option<&str>, exe: &Path) -> Option<String> {
    let exe = exe.to_string_lossy();
    let by_id = app_id.and_then(|id| installed.iter().find(|app| app.id.eq_ignore_ascii_case(id)));
    let by_exe = || installed.iter().find(|app| app.target.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(&exe)));
    if let Some(app) = by_id.or_else(by_exe) {
        return Some(app.id.clone());
    }
    // Partes do próprio Windows (busca, bloqueio, menu Iniciar) não são apps do usuário.
    let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()).to_lowercase();
    (!exe.to_lowercase().starts_with(&windows)).then(|| format!("{EXE}{exe}"))
}

fn parsing_name(id: &str) -> String {
    id.strip_prefix(EXE).map(String::from).unwrap_or_else(|| format!("shell:AppsFolder\\{id}"))
}

pub fn launch(id: &str) -> Result<(), String> {
    let Some(lab_id) = id.strip_prefix(LAB) else { return shell::open(&parsing_name(id), "") };
    let app = LAB_APPS.iter().find(|app| app.id == lab_id).ok_or("App desconhecido.")?;
    let installed = |exe: &str| Some(local(exe)).filter(|path| path.exists()).map(|p| p.to_string_lossy().into_owned());
    let target = app
        .exe
        .and_then(installed)
        .or(app.web.map(String::from))
        .or_else(|| installed(LAUNCHER_EXE))
        .unwrap_or_else(|| STORE.into());
    shell::open(&target, "")
}

fn read_start_menu() -> windows::core::Result<Vec<App>> {
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut apps = Vec::new();
        loop {
            let mut next = [None];
            if items.Next(&mut next, None).is_err() {
                break;
            }
            let [Some(item)] = next else { break };
            let Some(id) = shell::display_name(&item, SIGDN_PARENTRELATIVEPARSING) else { continue };
            let name = shell::display_name(&item, SIGDN_NORMALDISPLAY).unwrap_or_default();
            let app = App { id, name, target: property(&item, &PKEY_Link_TargetParsingPath) };
            if !is_noise(&app) {
                apps.push(app);
            }
        }
        apps.sort_by_key(|app| app.name.to_lowercase());
        Ok(apps)
    }
}

fn property(item: &IShellItem, key: &PROPERTYKEY) -> Option<String> {
    let text = unsafe { item.cast::<IShellItem2>().ok()?.GetString(key) }.ok()?;
    Some(shell::take_string(text)).filter(|text| !text.trim().is_empty())
}

/// Nome de exibição de um executável, como no Gerenciador de Tarefas.
pub fn program_name(exe: &Path) -> String {
    unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(exe), None) }
        .ok()
        .and_then(|item| property(&item, &PKEY_FileDescription))
        .unwrap_or_else(|| exe.file_stem().unwrap_or_default().to_string_lossy().into_owned())
}

const ICON_SIZE: i32 = 64;

fn read_icon(parsing_name: &str) -> Option<String> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(parsing_name), None).ok()?;
        let bitmap = item.GetImage(SIZE { cx: ICON_SIZE, cy: ICON_SIZE }, SIIGBF_ICONONLY).ok()?;
        let png = bitmap_to_png(bitmap);
        let _ = DeleteObject(bitmap.into());
        Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png?)))
    }
}

unsafe fn bitmap_to_png(bitmap: HBITMAP) -> Option<Vec<u8>> {
    let mut size = BITMAP::default();
    unsafe { GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&mut size as *mut _ as *mut _)) };
    let (width, height) = (size.bmWidth, size.bmHeight);
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Negativo: a primeira linha é a de cima.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let lines = unsafe {
        let screen = GetDC(None);
        let lines =
            GetDIBits(screen, bitmap, 0, height as u32, Some(pixels.as_mut_ptr() as *mut _), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, screen);
        lines
    };
    if lines == 0 {
        return None;
    }
    to_straight_rgba(&mut pixels);
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().ok()?.write_image_data(&pixels).ok()?;
    Some(png)
}

/// O Windows entrega BGRA com a cor já multiplicada pela transparência; o PNG quer RGBA puro.
fn to_straight_rgba(pixels: &mut [u8]) {
    // Ícones antigos vêm sem transparência nenhuma: tudo zero quer dizer opaco.
    let opaque = pixels.chunks_exact(4).all(|p| p[3] == 0);
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        match pixel[3] {
            _ if opaque => pixel[3] = 255,
            0 | 255 => {}
            alpha => {
                for color in &mut pixel[..3] {
                    *color = (*color as u16 * 255 / alpha as u16).min(255) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, target: Option<&str>) -> App {
        App { id: id.into(), name: id.into(), target: target.map(String::from) }
    }

    #[test]
    fn a_janela_vira_app_pela_identidade_ou_pelo_executavel() {
        let installed = [app("com.squirrel.Discord.Discord", Some(r"C:\D\Update.exe")), app("Chrome", Some(r"C:\G\chrome.exe"))];
        let find = |id, exe| identify(&installed, id, Path::new(exe));
        assert_eq!(find(Some("com.squirrel.discord.discord"), r"C:\D\app\Discord.exe").unwrap(), "com.squirrel.Discord.Discord");
        assert_eq!(find(None, r"c:\g\CHROME.exe").unwrap(), "Chrome");
        assert_eq!(find(None, r"D:\jogo\jogo.exe").unwrap(), r"exe:D:\jogo\jogo.exe");
        let system = format!(r"{}\System32\LockApp.exe", std::env::var("SystemRoot").unwrap());
        assert_eq!(identify(&installed, None, Path::new(&system)), None);
    }

    #[test]
    fn anel_poe_fixados_antes_e_tira_escondidos_e_pugotilab() {
        let apps = Apps::default();
        *apps.installed.lock().unwrap() =
            vec![app("a", None), app("b", None), app("c", None), app("k", Some(r"C:\Users\x\AppData\Local\Kraken\kraken.exe"))];
        for id in ["a", "b", "c", "k"] {
            apps.icons.lock().unwrap().insert(id.into(), None);
        }
        let config = Config { pinned: vec!["c".into(), "sumiu".into()], hidden: vec!["a".into()], ..Config::default() };
        let ranked: Vec<String> = ["k", "a", "c", "b"].map(String::from).into();
        let ids: Vec<_> = apps.ring(&config, &ranked).into_iter().map(|e| e.id).collect();
        assert_eq!(ids, ["c", "b"]);
    }

    #[test]
    fn atalhos_de_desinstalar_e_de_ajuda_ficam_de_fora() {
        assert!(is_noise(&App { id: "x".into(), name: "Desinstalar Jogo".into(), target: None }));
        assert!(is_noise(&app("manual", Some(r"C:\App\manual.CHM"))));
        assert!(!is_noise(&app("Chrome", Some(r"C:\G\chrome.exe"))));
    }

    #[test]
    fn icone_sem_transparencia_fica_opaco_e_o_translucido_recupera_a_cor() {
        let mut old = [10, 20, 30, 0];
        to_straight_rgba(&mut old);
        assert_eq!(old, [30, 20, 10, 255]);
        let mut half = [0, 0, 64, 128, 0, 0, 0, 0];
        to_straight_rgba(&mut half);
        assert_eq!(half[..4], [127, 0, 0, 128]);
    }

    #[test]
    fn menu_iniciar_deste_pc_tem_apps_com_icone() {
        let _com = shell::Com::start();
        let apps = Apps::default();
        apps.refresh();
        let first = apps.installed().into_iter().next().expect("nenhum app no menu Iniciar");
        assert!(apps.entry(&first.id).unwrap().icon.unwrap().starts_with("data:image/png"));
    }
}
