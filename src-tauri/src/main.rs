#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
mod i18n;
mod account;
mod beamng;
mod login;
mod steamcmd;
mod store;
mod winenv;
mod presence;
mod render;
mod running;
mod settings;
mod steam;
mod vdf;

use settings::Settings;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use serde::Serialize;
use tauri::{Emitter, Manager, State};

struct AppState {
    settings: Mutex<Settings>,
    path: PathBuf,
    /// Ostatnio wczytana lista zainstalowanych gier (do śledzenia uruchomionych).
    games: Mutex<Vec<steam::Game>>,
    tracker: Mutex<running::Tracker>,
    /// Opisy gier ze sklepu: (appid, angielski) -> opis.
    details: Mutex<HashMap<(u32, bool), store::GameDetails>>,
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
    presence::configure(settings.discord_presence, &settings.discord_client_id);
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
    // Steam dla Windowsa bez zalogowanego konta nie uruchomi żadnej gry: otwieramy go
    // i mówimy użytkownikowi, żeby się zalogował
    if !matches!(src.kind, steam::Kind::Native) && !src.has_logged_in_user() {
        src.launch(None, &[])?;
        let label = src.label.clone();
        return Err(tr!(
            "Steam w „{label}” nie jest zalogowany. Zaloguj się w oknie Steama, które się otwiera (jeśli Pitstop jest na pełnym ekranie, przejdź na pulpit), a potem kliknij Graj jeszcze raz.",
            "Steam in “{label}” is not signed in. Sign in in the Steam window that is opening (if Pitstop is full screen, switch to the desktop), then click Play again."
        ));
    }
    let mut args = if appid == beamng::APPID { beamng::launch_args(&s) } else { Vec::new() };
    if let Some(o) = s.game_options.get(&appid.to_string()) {
        // BeamNG ma własny wybór grafiki (-gfx), więc bierzemy z ustawień gry tylko argumenty
        if appid == beamng::APPID {
            args.extend(render::split_args(&o.args));
        } else {
            args.extend(render::launch_args(o));
        }
    }
    src.launch(Some(appid), &args)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct GameOptionsInfo {
    options: render::GameOptions,
    wine_backend_supported: bool,
}

#[tauri::command]
async fn get_game_options(state: State<'_, AppState>, source_id: String, appid: u32) -> Result<GameOptionsInfo, String> {
    let s = state.snapshot();
    let src = find_source(&s, &source_id)?;
    Ok(GameOptionsInfo {
        options: s.game_options.get(&appid.to_string()).cloned().unwrap_or_default(),
        wine_backend_supported: render::supports_wine_backend(&src),
    })
}

#[tauri::command]
async fn set_game_options(
    state: State<'_, AppState>,
    source_id: String,
    appid: u32,
    options: render::GameOptions,
) -> Result<(), String> {
    let mut s = state.snapshot();
    let src = find_source(&s, &source_id)?;
    let prev = s.game_options.get(&appid.to_string()).cloned().unwrap_or_default();
    if prev.wine_backend != options.wine_backend {
        if let Some(g) = src.games().into_iter().find(|g| g.appid == appid) {
            let dir = PathBuf::from(g.install_dir);
            let backend = options.wine_backend.clone();
            tauri::async_runtime::spawn_blocking(move || render::apply_wine_backend(&src, &dir, &backend))
                .await
                .map_err(|e| e.to_string())??;
        }
    }
    if options == render::GameOptions::default() {
        s.game_options.remove(&appid.to_string());
    } else {
        s.game_options.insert(appid.to_string(), options);
    }
    s.save(&state.path)?;
    *state.settings.lock().unwrap() = s;
    Ok(())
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
    let running: Vec<u32> = tracker.scan(&games).into_iter().map(|(appid, _)| appid).collect();
    presence::set(match running.first().and_then(|id| games.iter().find(|g| g.appid == *id)) {
        Some(g) => presence::State::Playing { appid: g.appid, name: g.name.clone() },
        None => presence::State::Browsing,
    });
    Ok(running)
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

/// Grafiki gier z lokalnego cache Steama (appid -> ścieżki plików).
#[tauri::command]
async fn art_index(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<HashMap<u32, store::Art>, String> {
    let s = state.snapshot();
    let dirs = store::librarycache_dirs(&steam::discover(&s));
    // pozwól interfejsowi wczytywać pliki z tych folderów (protokół asset://)
    let scope = app.asset_protocol_scope();
    for d in &dirs {
        let _ = scope.allow_directory(d, true);
    }
    Ok(store::art_index(&dirs))
}

#[tauri::command]
async fn remote_art(appids: Vec<u32>) -> Result<HashMap<u32, store::Art>, String> {
    tauri::async_runtime::spawn_blocking(move || store::remote_art(&appids))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn game_details(state: State<'_, AppState>, appid: u32) -> Result<store::GameDetails, String> {
    let en = i18n::is_en();
    if let Some(d) = state.details.lock().unwrap().get(&(appid, en)) {
        return Ok(d.clone());
    }
    let d = tauri::async_runtime::spawn_blocking(move || store::game_details(appid, en))
        .await
        .map_err(|e| e.to_string())??;
    state.details.lock().unwrap().insert((appid, en), d.clone());
    Ok(d)
}

/// Logowanie do Pitstopa przez Steam. Zapisuje konto w ustawieniach.
#[tauri::command]
async fn steam_login(state: State<'_, AppState>) -> Result<login::PitstopAccount, String> {
    let acc = tauri::async_runtime::spawn_blocking(|| login::sign_in(|url| open_url(url.to_string())))
        .await
        .map_err(|e| e.to_string())??;
    let mut s = state.snapshot();
    s.account = Some(acc.clone());
    s.save(&state.path)?;
    *state.settings.lock().unwrap() = s;
    Ok(acc)
}

/* ---------------- Środowisko Windows i SteamCMD ---------------- */

#[tauri::command]
async fn env_status() -> Result<winenv::EnvStatus, String> {
    Ok(winenv::status())
}

#[derive(Serialize, Clone)]
struct EnvProgress {
    step: String,
    pct: f64,
    msg: String,
}

#[tauri::command]
async fn env_setup(app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        winenv::setup(&|step, pct, msg| {
            let _ = app.emit("env-setup", EnvProgress { step: step.into(), pct, msg });
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize, Clone)]
struct LoginEvent {
    kind: String,
    msg: String,
}

#[tauri::command]
async fn steamcmd_login(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    user: String,
    pass: String,
) -> Result<(), String> {
    let u = user.trim().to_string();
    let uu = u.clone();
    tauri::async_runtime::spawn_blocking(move || {
        steamcmd::login(&uu, &pass, &|kind, msg| {
            let _ = app.emit("steamcmd", LoginEvent { kind: kind.into(), msg });
        })
    })
    .await
    .map_err(|e| e.to_string())??;
    let mut s = state.snapshot();
    s.steamcmd_user = u;
    s.save(&state.path)?;
    *state.settings.lock().unwrap() = s;
    Ok(())
}

#[tauri::command]
fn steamcmd_code(code: String) -> Result<(), String> {
    steamcmd::submit_code(code)
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct DownloadEvent {
    appid: u32,
    name: String,
    phase: String,
    pct: f64,
    done: u64,
    total: u64,
    error: String,
}

/// Pobiera grę przez SteamCMD prosto do biblioteki wybranej instalacji Steama.
#[tauri::command]
async fn download_game(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    appid: u32,
    name: String,
    source_id: String,
) -> Result<(), String> {
    let s = state.snapshot();
    if s.steamcmd_user.is_empty() {
        return Err(tr!("Zaloguj się do SteamCMD w Ustawieniach → Konto.", "Sign in to SteamCMD in Settings → Account."));
    }
    if steamcmd::is_downloading() {
        return Err(tr!("Trwa już inne pobieranie.", "Another download is already running."));
    }
    let src = find_source(&s, &source_id)?;
    let library = src.steam_root.clone();
    let folder = steamcmd::folder_name(&name, appid);
    let install_dir = library.join("steamapps/common").join(&folder);
    let user = s.steamcmd_user.clone();
    std::thread::spawn(move || {
        let ev = |phase: &str, pct: f64, done: u64, total: u64, error: String| {
            let _ = app.emit(
                "download",
                DownloadEvent { appid, name: name.clone(), phase: phase.into(), pct, done, total, error },
            );
        };
        let last_total = std::cell::Cell::new(0u64);
        let result = steamcmd::download(&user, appid, &install_dir, &|phase, pct, done, total| {
            if total > 0 {
                last_total.set(total);
            }
            ev(phase, pct, done, total, String::new());
        });
        match result.and_then(|_| steamcmd::finalize(&library, &folder, appid, &name, last_total.get())) {
            Ok(()) => ev("done", 100.0, last_total.get(), last_total.get(), String::new()),
            Err(e) if e == "cancelled" => ev("cancelled", 0.0, 0, 0, String::new()),
            Err(e) => ev("error", 0.0, 0, 0, e),
        }
    });
    Ok(())
}

#[tauri::command]
fn cancel_download() -> bool {
    steamcmd::cancel()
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
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            let path = app.path().app_config_dir()?.join("settings.json");
            winenv::init(app.path().app_data_dir()?.join("windows"));
            let settings = Settings::load(&path);
            presence::configure(settings.discord_presence, &settings.discord_client_id);
            app.manage(AppState {
                settings: Mutex::new(settings),
                path,
                games: Mutex::new(Vec::new()),
                tracker: Mutex::new(running::Tracker::new()),
                details: Mutex::new(HashMap::new()),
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
            set_language,
            art_index,
            remote_art,
            game_details,
            steam_login,
            env_status,
            env_setup,
            steamcmd_login,
            steamcmd_code,
            download_game,
            cancel_download,
            get_game_options,
            set_game_options
        ])
        .run(tauri::generate_context!())
        .expect("error while running Pitstop");
}
