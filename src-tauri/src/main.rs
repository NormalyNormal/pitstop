#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
mod i18n;
mod account;
mod beamng;
mod running;
mod settings;
mod steam;
mod vdf;

use settings::Settings;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use tauri::{Manager, State};

struct AppState {
    settings: Mutex<Settings>,
    path: PathBuf,
    /// Ostatnio wczytana lista zainstalowanych gier (do śledzenia uruchomionych).
    games: Mutex<Vec<steam::Game>>,
    tracker: Mutex<running::Tracker>,
}

impl AppState {
    fn snapshot(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }
}

fn find_source(s: &Settings, id: &str) -> Result<steam::Source, String> {
    steam::discover(s)
        .into_iter()
        .find(|src| src.id == id)
        .ok_or_else(|| tr!("Nie znaleziono instalacji Steama: {id}", "Steam installation not found: {id}"))
}

fn beamng_install_dir(src: &steam::Source) -> Option<PathBuf> {
    src.games()
        .into_iter()
        .find(|g| g.appid == beamng::APPID)
        .map(|g| PathBuf::from(g.install_dir))
}

#[tauri::command]
fn platform() -> &'static str {
    std::env::consts::OS
}

#[tauri::command]
fn get_settings(state: State<AppState>) -> Settings {
    state.snapshot()
}

#[tauri::command]
fn save_settings(state: State<AppState>, settings: Settings) -> Result<(), String> {
    settings.save(&state.path)?;
    *state.settings.lock().unwrap() = settings;
    Ok(())
}

#[tauri::command]
async fn list_sources(state: State<'_, AppState>) -> Result<Vec<steam::SourceInfo>, String> {
    let s = state.snapshot();
    Ok(steam::discover(&s).iter().map(|src| src.info()).collect())
}

#[tauri::command]
async fn list_games(state: State<'_, AppState>) -> Result<Vec<steam::Game>, String> {
    let s = state.snapshot();
    let mut games: Vec<steam::Game> = steam::discover(&s).iter().flat_map(|src| src.games()).collect();
    games.sort_by(|a, b| {
        b.last_played
            .cmp(&a.last_played)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    *state.games.lock().unwrap() = games.clone();
    Ok(games)
}

#[tauri::command]
async fn launch_game(state: State<'_, AppState>, source_id: String, appid: u32) -> Result<(), String> {
    let s = state.snapshot();
    let src = find_source(&s, &source_id)?;
    let args = if appid == beamng::APPID { beamng::launch_args(&s) } else { Vec::new() };
    src.launch(Some(appid), &args)
}

#[tauri::command]
async fn start_steam(state: State<'_, AppState>, source_id: String) -> Result<(), String> {
    let s = state.snapshot();
    find_source(&s, &source_id)?.launch(None, &[])
}

#[tauri::command]
async fn beamng_info(state: State<'_, AppState>, source_id: String) -> Result<beamng::BeamInfo, String> {
    let s = state.snapshot();
    let src = find_source(&s, &source_id)?;
    let dir = beamng_install_dir(&src);
    Ok(beamng::info(&src, dir.as_deref()))
}

#[tauri::command]
async fn beamng_clear_cache(state: State<'_, AppState>, source_id: String) -> Result<u64, String> {
    let s = state.snapshot();
    let src = find_source(&s, &source_id)?;
    let dir = beamng_install_dir(&src);
    beamng::clear_cache(&src, dir.as_deref())
}

#[tauri::command]
async fn list_accounts(state: State<'_, AppState>) -> Result<Vec<account::Account>, String> {
    let s = state.snapshot();
    Ok(account::accounts(&steam::discover(&s)))
}

#[tauri::command]
async fn owned_games(state: State<'_, AppState>, steamid: String) -> Result<Vec<account::OwnedGame>, String> {
    let key = state.snapshot().steam_api_key;
    tauri::async_runtime::spawn_blocking(move || account::owned_games(&key, &steamid))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn resolve_profile(state: State<'_, AppState>, input: String) -> Result<account::Profile, String> {
    let key = state.snapshot().steam_api_key;
    tauri::async_runtime::spawn_blocking(move || account::resolve_profile(&key, &input))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_game(state: State<'_, AppState>, source_id: String, appid: u32) -> Result<(), String> {
    let s = state.snapshot();
    find_source(&s, &source_id)?.open_steam_url(&format!("steam://install/{appid}"))
}

/// Otwiera stronę internetową w domyślnej przeglądarce (tylko http/https).
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(tr!("Nieobsługiwany adres", "Unsupported address"));
    }
    let mut cmd = match std::env::consts::OS {
        "macos" => Command::new("open"),
        "windows" => {
            let mut c = Command::new("rundll32");
            c.arg("url.dll,FileProtocolHandler");
            c
        }
        _ => Command::new("xdg-open"),
    };
    cmd.arg(&url);
    steam::spawn_detached(cmd)
}

/// Appid gier, które są teraz uruchomione.
#[tauri::command]
async fn running_games(state: State<'_, AppState>) -> Result<Vec<u32>, String> {
    let games = state.games.lock().unwrap().clone();
    let mut tracker = state.tracker.lock().unwrap();
    Ok(tracker.scan(&games).into_iter().map(|(appid, _)| appid).collect())
}

#[tauri::command]
async fn stop_game(state: State<'_, AppState>, appid: u32) -> Result<usize, String> {
    let games = state.games.lock().unwrap().clone();
    let mut tracker = state.tracker.lock().unwrap();
    match tracker.stop(&games, appid) {
        0 => Err(tr!("Gra nie jest uruchomiona", "The game is not running")),
        n => Ok(n),
    }
}

#[tauri::command]
fn set_language(lang: String) {
    i18n::set_language(&lang);
}

#[tauri::command]
fn open_path(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if !p.exists() {
        return Err(tr!("Folder nie istnieje: {path}", "Folder does not exist: {path}"));
    }
    let program = match std::env::consts::OS {
        "macos" => "open",
        "windows" => "explorer",
        _ => "xdg-open",
    };
    let mut cmd = Command::new(program);
    cmd.arg(p);
    steam::spawn_detached(cmd)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let path = app.path().app_config_dir()?.join("settings.json");
            let settings = Settings::load(&path);
            app.manage(AppState {
                settings: Mutex::new(settings),
                path,
                games: Mutex::new(Vec::new()),
                tracker: Mutex::new(running::Tracker::new()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            platform,
            get_settings,
            save_settings,
            list_sources,
            list_games,
            launch_game,
            start_steam,
            beamng_info,
            beamng_clear_cache,
            open_path,
            list_accounts,
            owned_games,
            resolve_profile,
            install_game,
            open_url,
            running_games,
            stop_game,
            set_language
        ])
        .run(tauri::generate_context!())
        .expect("error while running Pitstop");
}
