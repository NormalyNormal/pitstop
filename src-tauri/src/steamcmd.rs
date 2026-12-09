//! SteamCMD (oficjalne narzędzie Valve): logowanie i pobieranie gier prosto na dysk.
//!
//! Hasło jest przekazywane tylko przy pierwszym logowaniu; potem SteamCMD używa
//! zapisanej przez siebie sesji (config/config.vdf), a Pitstop pamięta tylko nazwę konta.

use crate::winenv;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Mutex;
use std::time::Duration;

/// Kod Steam Guard wpisany przez użytkownika w interfejsie.
static CODE_TX: Mutex<Option<Sender<String>>> = Mutex::new(None);
/// Aktualnie działający proces pobierania (do anulowania).
static CURRENT: Mutex<Option<Child>> = Mutex::new(None);

pub fn submit_code(code: String) -> Result<(), String> {
    match CODE_TX.lock().unwrap().as_ref() {
        Some(tx) => tx.send(code).map_err(|e| e.to_string()),
        None => Err(tr!("Nie trwa żadne logowanie", "No sign-in in progress")),
    }
}

pub fn is_downloading() -> bool {
    CURRENT.lock().unwrap().is_some()
}

pub fn cancel() -> bool {
    match CURRENT.lock().unwrap().as_mut() {
        Some(child) => child.kill().is_ok(),
        None => false,
    }
}

fn base_cmd() -> Result<Command, String> {
    let bin = winenv::steamcmd_bin()
        .ok_or_else(|| tr!("SteamCMD nie jest zainstalowany. Przygotuj środowisko w Ustawieniach.", "SteamCMD is not installed. Set up the environment in Settings."))?;
    let mut cmd = if cfg!(target_os = "windows") {
        Command::new(&bin)
    } else {
        let mut c = Command::new("bash");
        c.arg(&bin);
        c
    };
    if let Some(dir) = bin.parent() {
        cmd.current_dir(dir);
    }
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    Ok(cmd)
}

/// Czyta wyjście SteamCMD i wywołuje `on_text` dla każdego fragmentu (także zachęt bez nowej linii).
fn pump(mut out: impl Read, mut stdin: ChildStdin, mut on_text: impl FnMut(&str, &mut ChildStdin) -> bool) {
    let mut buf = [0u8; 8192];
    let mut pending = String::new();
    loop {
        let n = match out.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        pending.push_str(&String::from_utf8_lossy(&buf[..n]));
        // pełne linie
        while let Some(pos) = pending.find(['\n', '\r']) {
            let line: String = pending.drain(..=pos).collect();
            let line = line.trim();
            if !line.is_empty() && !on_text(line, &mut stdin) {
                return;
            }
        }
        // zachęta bez nowej linii (np. "Steam Guard code:")
        if pending.trim_end().ends_with(':') && !on_text(pending.trim(), &mut stdin) {
            return;
        }
        if pending.trim_end().ends_with(':') {
            pending.clear();
        }
    }
}

fn wait_code(rx: &Receiver<String>) -> Option<String> {
    rx.recv_timeout(Duration::from_secs(300)).ok()
}

/// Logowanie. `on(kind, msg)`: kind = "status" | "need_code" (msg: "email"/"2fa") | "confirm_app".
pub fn login(user: &str, pass: &str, on: &dyn Fn(&str, String)) -> Result<(), String> {
    let mut cmd = base_cmd()?;
    // hasło podajemy dopiero na pytanie SteamCMD: działa ze znakami specjalnymi
    // i nie widać go na liście procesów
    cmd.args(["+login", user, "+quit"]);
    let mut pass_sent = false;
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let (tx, rx) = mpsc::channel();
    *CODE_TX.lock().unwrap() = Some(tx);

    let mut ok = false;
    let mut error: Option<String> = None;
    on("status", tr!("Uruchamianie SteamCMD (pierwszy raz może się aktualizować)…", "Starting SteamCMD (it may update itself the first time)…"));
    let (Some(out), Some(inp)) = (child.stdout.take(), child.stdin.take()) else {
        return Err("SteamCMD: no stdio".into());
    };
    pump(out, inp, |text, stdin| {
        let low = text.to_lowercase();
        if low.contains("steam guard code") || low.contains("two-factor code") || low.contains("two factor code") {
            on("need_code", if low.contains("two") { "2fa".into() } else { "email".into() });
            match wait_code(&rx) {
                Some(code) => {
                    let _ = writeln!(stdin, "{}", code.trim());
                    let _ = stdin.flush();
                    on("status", tr!("Sprawdzanie kodu…", "Checking the code…"));
                }
                None => {
                    error = Some(tr!("Nie podano kodu Steam Guard.", "No Steam Guard code was entered."));
                    return false;
                }
            }
        } else if low.contains("confirm the login") || low.contains("mobile app") {
            on("confirm_app", String::new());
        } else if low.contains("invalid password") {
            error = Some(tr!("Nieprawidłowa nazwa konta lub hasło.", "Invalid account name or password."));
        } else if low.contains("rate limit") {
            error = Some(tr!("Zbyt wiele prób logowania. Spróbuj za jakiś czas.", "Too many sign-in attempts. Try again later."));
        } else if low.contains("invalid login auth code") || low.contains("two-factor code mismatch") {
            error = Some(tr!("Nieprawidłowy kod Steam Guard.", "Invalid Steam Guard code."));
        } else if low.contains("logging in user") {
            on("status", tr!("Logowanie…", "Signing in…"));
        } else if low.contains("waiting for user info") && low.contains("ok") || low.contains("logged in ok") {
            ok = true;
        } else if low.contains("checking for available update") || low.contains("downloading update") {
            on("status", tr!("Aktualizowanie SteamCMD…", "Updating SteamCMD…"));
        } else if low.ends_with("password:") || low.contains("password: ") {
            if pass_sent || pass.is_empty() {
                error = Some(tr!("Nieprawidłowa nazwa konta lub hasło.", "Invalid account name or password."));
                return false;
            }
            pass_sent = true;
            let _ = writeln!(stdin, "{pass}");
            let _ = stdin.flush();
            on("status", tr!("Logowanie…", "Signing in…"));
        }
        true
    });
    *CODE_TX.lock().unwrap() = None;
    let _ = child.kill();
    let _ = child.wait();
    match (ok, error) {
        (true, _) => Ok(()),
        (false, Some(e)) => Err(e),
        (false, None) => Err(tr!("Logowanie do SteamCMD nie powiodło się.", "SteamCMD sign-in failed.")),
    }
}

/// Postęp pobierania: (faza, procent, bajty pobrane, bajty razem).
pub type DlProgress<'a> = &'a dyn Fn(&str, f64, u64, u64);

fn parse_progress(line: &str) -> Option<(f64, u64, u64)> {
    // " Update state (0x61) downloading, progress: 45.12 (1234 / 5678)"
    let rest = line.split("progress:").nth(1)?.trim();
    let (pct, rest) = rest.split_once(' ')?;
    let pct: f64 = pct.parse().ok()?;
    let inner = rest.trim().trim_start_matches('(').trim_end_matches(')');
    let (done, total) = inner.split_once('/')?;
    Some((pct, done.trim().parse().ok()?, total.trim().parse().ok()?))
}

/// Pobiera (lub aktualizuje) grę do `install_dir`. Blokuje do końca pobierania.
pub fn download(user: &str, appid: u32, install_dir: &Path, on: DlProgress) -> Result<(), String> {
    if is_downloading() {
        return Err(tr!("Trwa już inne pobieranie.", "Another download is already running."));
    }
    fs::create_dir_all(install_dir).map_err(|e| e.to_string())?;
    let mut cmd = base_cmd()?;
    if !cfg!(target_os = "windows") {
        // pobieramy wersję na Windowsa (gra będzie uruchamiana w Wine)
        cmd.args(["+@sSteamCmdForcePlatformType", "windows"]);
    }
    cmd.arg("+force_install_dir").arg(install_dir);
    cmd.args(["+login", user, "+app_update", &appid.to_string(), "validate", "+quit"]);
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let stdout = child.stdout.take();
    let stdin = child.stdin.take();
    *CURRENT.lock().unwrap() = Some(child);

    let mut success = false;
    let mut error: Option<String> = None;
    on("starting", -1.0, 0, 0);
    if let (Some(out), Some(inp)) = (stdout, stdin) {
        pump(out, inp, |text, _stdin| {
            let low = text.to_lowercase();
            if let Some((pct, done, total)) = parse_progress(text) {
                let phase = if low.contains("verifying") {
                    "verifying"
                } else if low.contains("preallocating") {
                    "preallocating"
                } else {
                    "downloading"
                };
                on(phase, pct, done, total);
            } else if low.contains("success!") && low.contains("fully installed") {
                success = true;
            } else if low.starts_with("error!") || low.contains("error! ") {
                error = Some(text.trim_start_matches("ERROR!").trim().to_string());
            } else if low.contains("password:") || low.contains("steam guard code") || low.contains("cached credentials not found") {
                error = Some(tr!(
                    "Sesja SteamCMD wygasła. Zaloguj się ponownie w Ustawieniach → Konto.",
                    "Your SteamCMD session expired. Sign in again in Settings → Account."
                ));
                return false;
            } else if low.contains("no subscription") {
                error = Some(tr!("Nie masz tej gry na koncie Steam.", "You don't own this game on your Steam account."));
            } else if low.contains("checking for available update") {
                on("updating", -1.0, 0, 0);
            }
            true
        });
    }
    let child = CURRENT.lock().unwrap().take();
    let cancelled = if let Some(mut c) = child {
        if error.is_some() {
            let _ = c.kill();
        }
        let status = c.wait().ok();
        !success && error.is_none() && status.is_some_and(|s| !s.success())
    } else {
        false
    };
    if success {
        Ok(())
    } else if let Some(e) = error {
        Err(e)
    } else if cancelled {
        Err("cancelled".into())
    } else {
        Err(tr!("Pobieranie nie powiodło się.", "The download failed."))
    }
}

/// Nazwa folderu gry bez znaków niedozwolonych w Windowsie.
pub fn folder_name(name: &str, appid: u32) -> String {
    let clean: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || " -_.()&'+".contains(c) { c } else { ' ' })
        .collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_end_matches('.').to_string();
    if clean.is_empty() { format!("App {appid}") } else { clean }
}

/// Po pobraniu: zapisuje appmanifest w bibliotece Steama, żeby Steam i Pitstop widziały grę.
pub fn finalize(library: &Path, folder: &str, appid: u32, name: &str, size: u64) -> Result<(), String> {
    let game_dir = library.join("steamapps/common").join(folder);
    let inner = game_dir.join("steamapps");
    let inner_acf = inner.join(format!("appmanifest_{appid}.acf"));
    let manifest = match fs::read_to_string(&inner_acf) {
        Ok(txt) => {
            // podmień installdir na nasz folder i oznacz jako w pełni zainstalowaną
            txt.lines()
                .map(|l| {
                    let key = l.trim_start().split('"').nth(1).unwrap_or("");
                    let indent: String = l.chars().take_while(|c| c.is_whitespace()).collect();
                    match key {
                        "installdir" => format!("{indent}\"installdir\"\t\t\"{folder}\""),
                        "StateFlags" => format!("{indent}\"StateFlags\"\t\t\"4\""),
                        _ => l.to_string(),
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        }
        Err(_) => format!(
            "\"AppState\"\n{{\n\t\"appid\"\t\t\"{appid}\"\n\t\"Universe\"\t\t\"1\"\n\t\"name\"\t\t\"{}\"\n\t\"StateFlags\"\t\t\"4\"\n\t\"installdir\"\t\t\"{folder}\"\n\t\"SizeOnDisk\"\t\t\"{size}\"\n}}\n",
            name.replace('"', "'")
        ),
    };
    let dest = library.join("steamapps").join(format!("appmanifest_{appid}.acf"));
    fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(&dest, manifest).map_err(|e| e.to_string())?;
    // sprzątanie metadanych SteamCMD z folderu gry
    let _ = fs::remove_file(&inner_acf);
    for sub in ["downloading", "temp", "shadercache"] {
        let _ = fs::remove_dir_all(inner.join(sub));
    }
    let _ = fs::remove_file(inner.join("libraryfolders.vdf"));
    let _ = fs::remove_dir(&inner); // tylko jeśli pusty
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_line() {
        let l = " Update state (0x61) downloading, progress: 45.12 (1234 / 5678)";
        assert_eq!(parse_progress(l), Some((45.12, 1234, 5678)));
        assert_eq!(parse_progress("Success! App '284160' fully installed."), None);
    }

    #[test]
    fn makes_folder_names() {
        assert_eq!(folder_name("BeamNG.drive", 1), "BeamNG.drive");
        assert_eq!(folder_name("Half-Life 2: Episode One", 1), "Half-Life 2 Episode One");
        assert_eq!(folder_name("???", 7), "App 7");
    }
}

#[cfg(test)]
mod live {
    /// `cargo test anon_login -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn anon_login() {
        crate::winenv::init(dirs::data_dir().unwrap().join("app.pitstop.launcher/windows"));
        let r = super::login("anonymous", "", &|k, m| println!("[{k}] {m}"));
        println!("result: {r:?}");
        let r = super::login("pitstop_test_no_such_user_9x7", "zle\"haslo!$;", &|k, m| println!("[{k}] {m}"));
        println!("result2: {r:?}");
    }
}
