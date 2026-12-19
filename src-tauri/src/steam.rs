//! Wykrywanie instalacji Steama (natywnej oraz w prefiksach Wine/CrossOver/Whisky),
//! odczyt biblioteki zainstalowanych gier i ich uruchamianie.

use crate::account::url_encode;
use crate::settings::Settings;
use crate::vdf::{self, Vdf};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Debug)]
pub enum Kind {
    Native,
    CrossOver { bottle: String, prefix: PathBuf, wine: PathBuf },
    Wine { prefix: PathBuf, wine: PathBuf },
}

#[derive(Clone, Debug)]
pub struct Source {
    pub id: String,
    pub label: String,
    pub kind: Kind,
    /// Uniksowa (lub natywna) ścieżka do folderu Steama.
    pub steam_root: PathBuf,
    /// Windowsowa ścieżka do steam.exe wewnątrz prefiksu (tylko Wine/CrossOver).
    pub steam_exe_win: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceInfo {
    pub id: String,
    pub label: String,
    pub kind: &'static str,
    pub steam_root: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub appid: u32,
    pub name: String,
    pub install_dir: String,
    pub size_on_disk: u64,
    pub last_played: u64,
    pub source_id: String,
    pub source_label: String,
}

/// Narzędzia Steama, które nie są grami.
const HIDDEN_APPS: &[u32] = &[228980, 1070560, 1391110, 1628350, 1493710, 2180100, 961940];

fn is_hidden(appid: u32, name: &str) -> bool {
    HIDDEN_APPS.contains(&appid)
        || name.starts_with("Proton")
        || name.starts_with("Steam Linux Runtime")
        || name.starts_with("Steamworks")
}

impl Source {
    pub fn info(&self) -> SourceInfo {
        SourceInfo {
            id: self.id.clone(),
            label: self.label.clone(),
            kind: match self.kind {
                Kind::Native => "native",
                Kind::CrossOver { .. } => "crossover",
                Kind::Wine { .. } => "wine",
            },
            steam_root: self.steam_root.to_string_lossy().into_owned(),
        }
    }

    pub fn prefix(&self) -> Option<&Path> {
        match &self.kind {
            Kind::Native => None,
            Kind::CrossOver { prefix, .. } | Kind::Wine { prefix, .. } => Some(prefix),
        }
    }

    /// Zamienia ścieżkę zapisaną przez Steama na ścieżkę w systemie hosta.
    pub fn map_path(&self, p: &str) -> PathBuf {
        match self.prefix() {
            None => PathBuf::from(p),
            Some(prefix) => win_to_unix(prefix, p),
        }
    }

    pub fn library_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = vec![self.steam_root.clone()];
        let file = self.steam_root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(txt) = fs::read_to_string(&file) {
            let root = vdf::parse(&txt);
            if let Some(folders) = root.get("libraryfolders") {
                for (key, entry) in folders.entries() {
                    let path = match entry {
                        Vdf::Obj(_) => entry.str_at("path"),
                        // stary format: "1" "D:\\SteamLibrary"
                        Vdf::Str(s) if key.chars().all(|c| c.is_ascii_digit()) => Some(s.as_str()),
                        Vdf::Str(_) => None,
                    };
                    if let Some(p) = path {
                        let mapped = self.map_path(p);
                        if mapped.is_dir() && !dirs.iter().any(|d| same_dir(d, &mapped)) {
                            dirs.push(mapped);
                        }
                    }
                }
            }
        }
        dirs
    }

    pub fn games(&self) -> Vec<Game> {
        let mut games = Vec::new();
        for lib in self.library_dirs() {
            let steamapps = lib.join("steamapps");
            let Ok(entries) = fs::read_dir(&steamapps) else { continue };
            for entry in entries.flatten() {
                let fname = entry.file_name().to_string_lossy().into_owned();
                if !(fname.starts_with("appmanifest_") && fname.ends_with(".acf")) {
                    continue;
                }
                let Ok(txt) = fs::read_to_string(entry.path()) else { continue };
                let root = vdf::parse(&txt);
                let Some(app) = root.get("AppState") else { continue };
                let Some(appid) = app.str_at("appid").and_then(|s| s.parse::<u32>().ok()) else {
                    continue;
                };
                let name = app.str_at("name").unwrap_or("").to_string();
                let flags: u32 = app.str_at("StateFlags").and_then(|s| s.parse().ok()).unwrap_or(0);
                if flags & 4 == 0 || is_hidden(appid, &name) {
                    continue;
                }
                let install_dir = steamapps
                    .join("common")
                    .join(app.str_at("installdir").unwrap_or(""));
                if games.iter().any(|g: &Game| g.appid == appid) {
                    continue;
                }
                games.push(Game {
                    appid,
                    name: if name.is_empty() { format!("App {appid}") } else { name },
                    install_dir: install_dir.to_string_lossy().into_owned(),
                    size_on_disk: app.str_at("SizeOnDisk").and_then(|s| s.parse().ok()).unwrap_or(0),
                    last_played: app.str_at("LastPlayed").and_then(|s| s.parse().ok()).unwrap_or(0),
                    source_id: self.id.clone(),
                    source_label: self.label.clone(),
                });
            }
        }
        games
    }

    /// Polecenie uruchamiające steam.exe tego źródła z podanymi argumentami.
    /// Dla natywnego Steama na macOS zwraca None (tam używamy `open`).
    fn steam_command(&self, args: &[String]) -> Option<Command> {
        match &self.kind {
            Kind::Native => {
                if cfg!(target_os = "macos") {
                    return None;
                }
                let mut cmd = if cfg!(target_os = "windows") {
                    Command::new(self.steam_root.join("steam.exe"))
                } else {
                    linux_steam_command(&self.steam_root)
                };
                cmd.args(args);
                Some(cmd)
            }
            Kind::CrossOver { bottle, wine, .. } => {
                let mut cmd = Command::new(wine);
                cmd.arg("--bottle").arg(bottle).arg(&self.steam_exe_win).args(args);
                Some(cmd)
            }
            Kind::Wine { prefix, wine } => {
                let mut cmd = Command::new(wine);
                cmd.env("WINEPREFIX", prefix)
                    .env("WINEDEBUG", "-all")
                    .arg(&self.steam_exe_win)
                    .args(args);
                Some(cmd)
            }
        }
    }

    /// Uruchamia Steama, a jeśli podano `appid`, także grę (z argumentami).
    /// Czy w tej instalacji Steama ktoś się kiedyś zalogował (zapamiętane konto).
    pub fn has_logged_in_user(&self) -> bool {
        fs::read_to_string(self.steam_root.join("config").join("loginusers.vdf"))
            .is_ok_and(|t| t.contains("AccountName"))
    }

    pub fn launch(&self, appid: Option<u32>, args: &[String]) -> Result<(), String> {
        let mut steam_args: Vec<String> = Vec::new();
        if let Some(id) = appid {
            steam_args.push("-applaunch".into());
            steam_args.push(id.to_string());
            steam_args.extend(args.iter().cloned());
        }
        if let Some(cmd) = self.steam_command(&steam_args) {
            return spawn_detached(cmd);
        }
        // natywny Steam na macOS
        let mut cmd = Command::new("open");
        match appid {
            None => {
                cmd.arg("-a").arg("Steam");
            }
            Some(id) if args.is_empty() => {
                cmd.arg(format!("steam://rungameid/{id}"));
            }
            Some(id) => {
                cmd.arg(format!("steam://run/{id}//{}/", url_encode(&args.join(" "))));
            }
        }
        spawn_detached(cmd)
    }

    /// Otwiera adres steam:// (np. steam://install/<id>) w Steamie tego źródła.
    pub fn open_steam_url(&self, url: &str) -> Result<(), String> {
        if let Some(cmd) = self.steam_command(&[url.to_string()]) {
            return spawn_detached(cmd);
        }
        let mut cmd = Command::new("open");
        cmd.arg(url);
        spawn_detached(cmd)
    }
}

/// Linux: Steam z Flatpaka i ze Snapa uruchamia się inaczej niż ten z paczki systemowej.
fn linux_steam_command(root: &Path) -> Command {
    let r = root.to_string_lossy();
    if r.contains("/.var/app/com.valvesoftware.Steam/") {
        let mut c = Command::new("flatpak");
        c.args(["run", "com.valvesoftware.Steam"]);
        return c;
    }
    if r.contains("/snap/steam/") {
        let mut c = Command::new("snap");
        c.args(["run", "steam"]);
        return c;
    }
    Command::new("steam")
}

pub fn spawn_detached(mut cmd: Command) -> Result<(), String> {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = cmd
        .spawn()
        .map_err(|e| {
            let prog = cmd.get_program();
            tr!("Nie udało się uruchomić {prog:?}: {e}", "Could not start {prog:?}: {e}")
        })?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

/// "D:\\Gry\\Steam" -> <prefix>/dosdevices/d:/Gry/Steam
pub fn win_to_unix(prefix: &Path, p: &str) -> PathBuf {
    let b = p.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        let letter = (b[0] as char).to_ascii_lowercase();
        let rest = p[2..].replace('\\', "/");
        let dos = prefix.join("dosdevices").join(format!("{letter}:"));
        let base = fs::canonicalize(&dos)
            .ok()
            .or_else(|| (letter == 'c').then(|| prefix.join("drive_c")))
            .unwrap_or(dos);
        base.join(rest.trim_start_matches('/'))
    } else {
        PathBuf::from(p.replace('\\', "/"))
    }
}

fn steam_in_prefix(prefix: &Path) -> Option<(PathBuf, String)> {
    let candidates = [
        ("drive_c/Program Files (x86)/Steam", "C:\\Program Files (x86)\\Steam"),
        ("drive_c/Program Files/Steam", "C:\\Program Files\\Steam"),
    ];
    candidates.iter().find_map(|(rel, win)| {
        let dir = prefix.join(rel);
        dir.join("steam.exe")
            .is_file()
            .then(|| (dir, format!("{win}\\steam.exe")))
    })
}

pub fn native_steam_root() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam") {
            if let Ok(p) = key.get_value::<String, _>("SteamPath") {
                candidates.push(PathBuf::from(p));
            }
        }
        candidates.push(PathBuf::from("C:\\Program Files (x86)\\Steam"));
        candidates.push(PathBuf::from("C:\\Program Files\\Steam"));
    }
    #[cfg(not(target_os = "windows"))]
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join("Library/Application Support/Steam"));
        candidates.push(home.join(".steam/steam"));
        candidates.push(home.join(".local/share/Steam"));
        candidates.push(home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
        candidates.push(home.join("snap/steam/common/.local/share/Steam"));
    }
    candidates.into_iter().find(|p| p.join("steamapps").is_dir())
}

fn native_label() -> String {
    match std::env::consts::OS {
        "macos" => "Steam (macOS)".into(),
        "linux" => "Steam (Linux)".into(),
        _ => "Steam".into(),
    }
}

fn find_app(names: &[&str]) -> Option<PathBuf> {
    let home = dirs::home_dir();
    for name in names {
        let mut places = vec![PathBuf::from("/Applications").join(name)];
        if let Some(h) = &home {
            places.push(h.join("Applications").join(name));
        }
        if let Some(p) = places.into_iter().find(|p| p.exists()) {
            return Some(p);
        }
    }
    None
}

/// Nazwa butelki Whisky z Metadata.plist (klucz info.name).
fn whisky_bottle_name(bottle: &Path) -> Option<String> {
    let out = Command::new("plutil")
        .args(["-extract", "info.name", "raw", "-o", "-"])
        .arg(bottle.join("Metadata.plist"))
        .output()
        .ok()?;
    let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !name.is_empty()).then_some(name)
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default();
    out.sort();
    out
}

/// Wszystkie instalacje Steama, które launcher potrafi obsłużyć.
pub fn discover(settings: &Settings) -> Vec<Source> {
    let mut sources = Vec::new();

    if settings.scan_native {
        if let Some(root) = native_steam_root() {
            sources.push(Source {
                id: "native".into(),
                label: native_label(),
                kind: Kind::Native,
                steam_root: root,
                steam_exe_win: String::new(),
            });
        }
    }

    // Wbudowane środowisko Windows Pitstopa (Wine + Steam dla Windowsa)
    if let (Some(prefix), Some(wine)) = (crate::winenv::prefix(), crate::winenv::wine_bin()) {
        if let Some((root, exe)) = steam_in_prefix(&prefix) {
            sources.push(Source {
                id: "pitstop".into(),
                label: "Pitstop · Windows".into(),
                kind: Kind::Wine { prefix, wine },
                steam_root: root,
                steam_exe_win: exe,
            });
        }
    }

    if settings.scan_bottles && cfg!(target_os = "linux") {
        sources.extend(linux_prefixes());
    }

    if settings.scan_bottles && cfg!(target_os = "macos") {
        if let Some(home) = dirs::home_dir() {
            // CrossOver
            if let Some(app) = find_app(&["CrossOver.app"]) {
                let wine = app.join("Contents/SharedSupport/CrossOver/bin/wine");
                for bottle in subdirs(&home.join("Library/Application Support/CrossOver/Bottles")) {
                    if let Some((root, exe)) = steam_in_prefix(&bottle) {
                        let name = bottle.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        sources.push(Source {
                            id: format!("cx:{name}"),
                            label: format!("CrossOver · {name}"),
                            kind: Kind::CrossOver { bottle: name, prefix: bottle.clone(), wine: wine.clone() },
                            steam_root: root,
                            steam_exe_win: exe,
                        });
                    }
                }
            }
            // Whisky
            let whisky_wine = home.join("Library/Application Support/com.isaacmarovitz.Whisky/Libraries/Wine/bin/wine64");
            if whisky_wine.is_file() {
                let bottles = home.join("Library/Containers/com.isaacmarovitz.Whisky/Bottles");
                for bottle in subdirs(&bottles) {
                    if let Some((root, exe)) = steam_in_prefix(&bottle) {
                        let name = bottle.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        let label = whisky_bottle_name(&bottle).unwrap_or_else(|| name.chars().take(8).collect());
                        sources.push(Source {
                            id: format!("whisky:{name}"),
                            label: format!("Whisky · {label}"),
                            kind: Kind::Wine { prefix: bottle.clone(), wine: whisky_wine.clone() },
                            steam_root: root,
                            steam_exe_win: exe,
                        });
                    }
                }
            }
        }
    }

    for (i, wp) in settings.wine_prefixes.iter().enumerate() {
        let prefix = PathBuf::from(&wp.prefix);
        if let Some((root, exe)) = steam_in_prefix(&prefix) {
            sources.push(Source {
                id: format!("wine:{i}"),
                label: if wp.name.trim().is_empty() { format!("Wine #{}", i + 1) } else { wp.name.clone() },
                kind: Kind::Wine { prefix, wine: PathBuf::from(&wp.wine_bin) },
                steam_root: root,
                steam_exe_win: exe,
            });
        }
    }

    sources
}

/// Linux: Steam dla Windowsa w butelkach Bottles i prefiksach Lutrisa (~/Games/<gra>).
fn linux_prefixes() -> Vec<Source> {
    let mut out = Vec::new();
    let Some(home) = dirs::home_dir() else { return out };
    let system_wine = crate::winenv::wine_bin();

    for base in [home.join(".local/share/bottles"), home.join(".var/app/com.usebottles.bottles/data/bottles")] {
        // Bottles trzyma własne wersje Wine w runners/<nazwa>/bin/wine
        let runner = subdirs(&base.join("runners"))
            .into_iter()
            .rev()
            .map(|r| r.join("bin/wine"))
            .find(|w| w.is_file())
            .or_else(|| system_wine.clone());
        let Some(wine) = runner else { continue };
        for bottle in subdirs(&base.join("bottles")) {
            if let Some((root, exe)) = steam_in_prefix(&bottle) {
                let name = bottle.file_name().unwrap_or_default().to_string_lossy().into_owned();
                out.push(Source {
                    id: format!("bottles:{name}"),
                    label: format!("Bottles · {name}"),
                    kind: Kind::Wine { prefix: bottle.clone(), wine: wine.clone() },
                    steam_root: root,
                    steam_exe_win: exe,
                });
            }
        }
    }

    if let Some(wine) = system_wine {
        for prefix in subdirs(&home.join("Games")) {
            if let Some((root, exe)) = steam_in_prefix(&prefix) {
                let name = prefix.file_name().unwrap_or_default().to_string_lossy().into_owned();
                out.push(Source {
                    id: format!("lutris:{name}"),
                    label: format!("Lutris · {name}"),
                    kind: Kind::Wine { prefix: prefix.clone(), wine: wine.clone() },
                    steam_root: root,
                    steam_exe_win: exe,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_c_drive_without_dosdevices() {
        let p = win_to_unix(Path::new("/tmp/nonexistent-prefix"), "C:\\Program Files (x86)\\Steam");
        assert_eq!(p, PathBuf::from("/tmp/nonexistent-prefix/drive_c/Program Files (x86)/Steam"));
    }
}

#[cfg(test)]
mod local_check {
    /// Ręczny test na prawdziwym komputerze: `cargo test local_steam -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn local_steam() {
        let s = crate::settings::Settings::default();
        let sources = super::discover(&s);
        for src in &sources {
            println!("ŹRÓDŁO {} | {} | {}", src.id, src.label, src.steam_root.display());
            for g in src.games() {
                println!("  {} {} ({} MB)", g.appid, g.name, g.size_on_disk / 1_000_000);
            }
        }
        for a in crate::account::accounts(&sources) {
            println!("KONTO persona={} recent={} sources={:?}", a.persona, a.most_recent, a.source_ids);
        }
    }
}
