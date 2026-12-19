//! Wbudowane środowisko Windows (Wine) zarządzane przez Pitstopa.
//!
//! Układ folderów (w katalogu danych aplikacji):
//!   windows/wine/      – rozpakowany Wine (macOS: buildy Gcenx/macOS_Wine_builds,
//!                        Linux: Kron4ek/Wine-Builds; oba na licencji LGPL)
//!   windows/prefix/    – „dysk C:” Windowsa (WINEPREFIX) ze Steamem dla Windowsa
//!   windows/steamcmd/  – SteamCMD od Valve (pobieranie gier bez okna Steama)
//!   windows/dl/        – pliki tymczasowe pobierania
//!
//! Na Windowsie Wine nie jest potrzebne: instalowany jest tylko SteamCMD.
//! Na Linuksie najlepiej działa natywny Steam z Protonem; to środowisko jest opcją dodatkową,
//! a jeśli w systemie jest już `wine`, Pitstop używa go zamiast pobierać własny.

use serde::Serialize;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

static ROOT: OnceLock<PathBuf> = OnceLock::new();

const WINE_RELEASES: &str = if cfg!(target_os = "linux") {
    "https://api.github.com/repos/Kron4ek/Wine-Builds/releases/latest"
} else {
    "https://api.github.com/repos/Gcenx/macOS_Wine_builds/releases/latest"
};
const STEAM_SETUP: &str = "https://cdn.cloudflare.steamstatic.com/client/installer/SteamSetup.exe";
const STEAMCMD_MAC: &str = "https://steamcdn-a.akamaihd.net/client/installer/steamcmd_osx.tar.gz";
const STEAMCMD_WIN: &str = "https://steamcdn-a.akamaihd.net/client/installer/steamcmd.zip";
const STEAMCMD_LINUX: &str = "https://steamcdn-a.akamaihd.net/client/installer/steamcmd_linux.tar.gz";

pub fn init(root: PathBuf) {
    let _ = ROOT.set(root);
}

pub fn root() -> Option<&'static Path> {
    ROOT.get().map(PathBuf::as_path)
}

pub fn prefix() -> Option<PathBuf> {
    root().map(|r| r.join("prefix"))
}

fn uses_wine() -> bool {
    !cfg!(target_os = "windows")
}

/// Szuka pliku wykonywalnego wine w rozpakowanym buildzie.
pub fn wine_bin() -> Option<PathBuf> {
    fn walk(dir: &Path, depth: u8) -> Option<PathBuf> {
        let rd = fs::read_dir(dir).ok()?;
        let mut dirs = Vec::new();
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.parent().and_then(|d| d.file_name()) == Some("bin".as_ref())
                && matches!(p.file_name().and_then(|n| n.to_str()), Some("wine") | Some("wine64"))
            {
                return Some(p);
            }
        }
        if depth == 0 {
            return None;
        }
        dirs.sort();
        dirs.iter().find_map(|d| walk(d, depth - 1))
    }
    walk(&root()?.join("wine"), 7).or_else(system_wine)
}

/// `wine` zainstalowane w systemie (Linux: np. z apt/dnf/pacman).
fn system_wine() -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .flat_map(|d| [d.join("wine"), d.join("wine64")])
        .find(|p| p.is_file())
}

/// Czy Pitstop używa `wine` z systemu, a nie własnej, pobranej kopii.
fn is_system_wine(p: &Path) -> bool {
    root().map_or(true, |r| !p.starts_with(r.join("wine")))
}

pub fn steamcmd_bin() -> Option<PathBuf> {
    let dir = root()?.join("steamcmd");
    let p = if cfg!(target_os = "windows") { dir.join("steamcmd.exe") } else { dir.join("steamcmd.sh") };
    p.is_file().then_some(p)
}

fn steam_exe() -> Option<PathBuf> {
    let p = prefix()?.join("drive_c/Program Files (x86)/Steam/steam.exe");
    p.is_file().then_some(p)
}

fn rosetta_ok() -> bool {
    if !(cfg!(target_os = "macos") && cfg!(target_arch = "aarch64")) {
        return true;
    }
    Command::new("arch")
        .args(["-x86_64", "/usr/bin/true"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvStatus {
    pub needs_wine: bool,
    pub rosetta: bool,
    pub wine: Option<String>,
    pub prefix: bool,
    pub steam: bool,
    pub steamcmd: bool,
    pub ready: bool,
    pub root: String,
}

pub fn status() -> EnvStatus {
    let needs_wine = uses_wine();
    let wine = wine_bin().map(|p| {
        if is_system_wine(&p) {
            return tr!("Wine z systemu", "System Wine");
        }
        // macOS: .../wine/Wine Devel.app/... -> "Wine Devel"; Linux: .../wine/wine-10.0-staging-amd64/bin/wine
        p.ancestors()
            .find_map(|a| {
                let n = a.file_name()?.to_str()?;
                n.strip_suffix(".app").map(String::from).or_else(|| n.starts_with("wine-").then(|| n.to_string()))
            })
            .unwrap_or_else(|| "Wine".into())
    });
    let prefix = prefix().is_some_and(|p| p.join("system.reg").is_file());
    let steam = steam_exe().is_some();
    let steamcmd = steamcmd_bin().is_some();
    EnvStatus {
        needs_wine,
        rosetta: rosetta_ok(),
        ready: steamcmd && (!needs_wine || (wine.is_some() && prefix && steam)),
        wine,
        prefix,
        steam,
        steamcmd,
        root: root().map(|r| r.to_string_lossy().into_owned()).unwrap_or_default(),
    }
}

/* ---------------- Instalacja ---------------- */

/// Postęp: (krok, procent 0–100 lub -1 gdy nieznany, komunikat).
pub type Progress<'a> = &'a dyn Fn(&str, f64, String);

fn download(url: &str, dest: &Path, step: &str, progress: Progress) -> Result<(), String> {
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let resp = ureq::get(url)
        .timeout(Duration::from_secs(60 * 30))
        .call()
        .map_err(|e| tr!("Nie udało się pobrać {url}: {e}", "Could not download {url}: {e}"))?;
    let total: u64 = resp.header("Content-Length").and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut reader = resp.into_reader();
    let tmp = dest.with_extension("part");
    let mut file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 256 * 1024];
    let mut got: u64 = 0;
    let mut last = Instant::now();
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        if last.elapsed() > Duration::from_millis(250) {
            last = Instant::now();
            let pct = if total > 0 { got as f64 * 100.0 / total as f64 } else { -1.0 };
            let mb = got / 1_000_000;
            let total_mb = total / 1_000_000;
            progress(step, pct, tr!("Pobieranie… {mb} / {total_mb} MB", "Downloading… {mb} / {total_mb} MB"));
        }
    }
    file.flush().map_err(|e| e.to_string())?;
    fs::rename(&tmp, dest).map_err(|e| e.to_string())?;
    Ok(())
}

fn extract(archive: &Path, into: &Path) -> Result<(), String> {
    fs::create_dir_all(into).map_err(|e| e.to_string())?;
    // bsdtar (macOS i Windows 10+) obsługuje .tar.xz, .tar.gz i .zip
    let out = Command::new("tar")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(into)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(tr!("Nie udało się rozpakować archiwum: {err}", "Could not extract the archive: {err}"))
    }
}

fn wine_cmd(wine: &Path, prefix: &Path) -> Command {
    let mut cmd = Command::new(wine);
    cmd.env("WINEPREFIX", prefix)
        .env("WINEDEBUG", "-all")
        // bez okienek z pytaniem o Mono/Gecko
        .env("WINEDLLOVERRIDES", "mscoree,mshtml=")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

/// Czeka, aż wineserver zakończy pracę (dopiero wtedy rejestr trafia na dysk).
fn wait_wineserver(wine: &Path, prefix: &Path) {
    let server = wine.with_file_name("wineserver");
    if server.is_file() {
        let mut cmd = Command::new(server);
        cmd.arg("-w")
            .env("WINEPREFIX", prefix)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let _ = run_with_timeout(cmd, 120);
    } else {
        std::thread::sleep(Duration::from_secs(5));
    }
}

fn run_with_timeout(mut cmd: Command, secs: u64) -> Result<(), String> {
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return if status.success() { Ok(()) } else { Err(format!("exit {status}")) };
        }
        if start.elapsed() > Duration::from_secs(secs) {
            let _ = child.kill();
            return Err(tr!("Przekroczono czas oczekiwania", "Timed out"));
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

fn latest_wine_asset() -> Result<(String, String), String> {
    let v: serde_json::Value = ureq::get(WINE_RELEASES)
        .set("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(30))
        .call()
        .map_err(|e| tr!("Nie udało się sprawdzić wersji Wine: {e}", "Could not look up the Wine release: {e}"))?
        .into_json()
        .map_err(|e| e.to_string())?;
    let assets = v["assets"].as_array().cloned().unwrap_or_default();
    let pick = |needle: &str| {
        assets.iter().find_map(|a| {
            let name = a["name"].as_str()?;
            let url = a["browser_download_url"].as_str()?;
            (name.contains(needle) && name.ends_with(".tar.xz")).then(|| (name.to_string(), url.to_string()))
        })
    };
    let found = if cfg!(target_os = "linux") {
        // Kron4ek: wine-<wersja>-staging-amd64.tar.xz, wine-<wersja>-amd64.tar.xz (bez -tkg, -wow64, -x86)
        pick("-staging-amd64.tar").or_else(|| pick("-amd64.tar"))
    } else {
        pick("wine-devel").or_else(|| pick("wine-staging")).or_else(|| pick("wine"))
    };
    found.ok_or_else(|| tr!("Nie znaleziono buildu Wine do pobrania", "No Wine build found to download"))
}

/// Instaluje brakujące elementy środowiska. Można wywołać ponownie, aby dokończyć/naprawić.
pub fn setup(progress: Progress) -> Result<(), String> {
    let root = root().ok_or("no data dir")?.to_path_buf();
    let dl = root.join("dl");

    if uses_wine() {
        progress("rosetta", -1.0, tr!("Sprawdzanie Rosetty 2…", "Checking Rosetta 2…"));
        if !rosetta_ok() {
            return Err(tr!(
                "Wine wymaga Rosetty 2. Zainstaluj ją poleceniem w Terminalu: softwareupdate --install-rosetta --agree-to-license",
                "Wine needs Rosetta 2. Install it from Terminal: softwareupdate --install-rosetta --agree-to-license"
            ));
        }

        if wine_bin().is_none() {
            let (name, url) = latest_wine_asset()?;
            progress("wine", 0.0, tr!("Pobieranie {name}…", "Downloading {name}…"));
            let archive = dl.join(&name);
            download(&url, &archive, "wine", progress)?;
            progress("wine", -1.0, tr!("Rozpakowywanie Wine…", "Extracting Wine…"));
            let _ = fs::remove_dir_all(root.join("wine"));
            extract(&archive, &root.join("wine"))?;
            let _ = fs::remove_file(&archive);
            // pliki pobrane przez aplikację mogą mieć flagę kwarantanny
            if cfg!(target_os = "macos") {
                let _ = Command::new("xattr").args(["-dr", "com.apple.quarantine"]).arg(root.join("wine")).status();
            }
        }
        let wine = wine_bin().ok_or_else(|| tr!("Nie znaleziono programu wine po rozpakowaniu", "wine binary not found after extraction"))?;
        let prefix = root.join("prefix");

        if !prefix.join("system.reg").is_file() {
            progress("prefix", -1.0, tr!("Tworzenie dysku C: Windowsa (to może potrwać minutę)…", "Creating the Windows C: drive (this can take a minute)…"));
            let mut cmd = wine_cmd(&wine, &prefix);
            cmd.args(["wineboot", "--init"]);
            run_with_timeout(cmd, 600).map_err(|e| tr!("Nie udało się utworzyć prefiksu Wine: {e}", "Could not create the Wine prefix: {e}"))?;
            wait_wineserver(&wine, &prefix);
            if !prefix.join("system.reg").is_file() {
                return Err(tr!("Wine nie utworzył prefiksu", "Wine did not create the prefix"));
            }
        }

        if steam_exe().is_none() {
            progress("steam", 0.0, tr!("Pobieranie Steama dla Windowsa…", "Downloading Steam for Windows…"));
            let setup_exe = dl.join("SteamSetup.exe");
            download(STEAM_SETUP, &setup_exe, "steam", progress)?;
            progress("steam", -1.0, tr!("Instalowanie Steama dla Windowsa…", "Installing Steam for Windows…"));
            let mut cmd = wine_cmd(&wine, &prefix);
            cmd.arg(&setup_exe).arg("/S");
            run_with_timeout(cmd, 600).map_err(|e| tr!("Instalator Steama zakończył się błędem: {e}", "The Steam installer failed: {e}"))?;
            wait_wineserver(&wine, &prefix);
            let _ = fs::remove_file(&setup_exe);
            if steam_exe().is_none() {
                return Err(tr!("Steam nie został zainstalowany w Wine", "Steam was not installed in Wine"));
            }
        }
    }

    if steamcmd_bin().is_none() {
        let url = match std::env::consts::OS {
            "macos" => STEAMCMD_MAC,
            "windows" => STEAMCMD_WIN,
            _ => STEAMCMD_LINUX,
        };
        progress("steamcmd", 0.0, tr!("Pobieranie SteamCMD…", "Downloading SteamCMD…"));
        let file = dl.join(url.rsplit('/').next().unwrap_or("steamcmd"));
        download(url, &file, "steamcmd", progress)?;
        extract(&file, &root.join("steamcmd"))?;
        let _ = fs::remove_file(&file);
        if steamcmd_bin().is_none() {
            return Err(tr!("Nie znaleziono SteamCMD po rozpakowaniu", "SteamCMD not found after extraction"));
        }
    }

    let _ = fs::remove_dir_all(&dl);
    progress("done", 100.0, tr!("Środowisko gotowe", "Environment ready"));
    Ok(())
}

#[cfg(test)]
mod tests {
    /// Instaluje prawdziwe środowisko w katalogu danych Pitstopa: `cargo test real_setup -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_setup() {
        let root = dirs::data_dir().unwrap().join("app.pitstop.launcher/windows");
        super::init(root);
        let last = std::cell::Cell::new(String::new());
        let r = super::setup(&|step, pct, msg| {
            if msg != last.take() || pct < 0.0 || pct as u32 % 10 == 0 {
                println!("[{step}] {pct:.0} {msg}");
            }
            last.set(msg);
        });
        println!("result: {r:?}");
        println!("{}", serde_json::to_string(&super::status()).unwrap());
        assert!(r.is_ok());
    }
}
