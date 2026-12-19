//! Aktywność na Discordzie (Rich Presence): „Pitstop – przegląda bibliotekę”
//! albo „Gra w <gra>” z okładką, czasem gry i przyciskiem do sklepu.
//!
//! Połączenie z Discordem trzyma osobny wątek; gdy Discord nie działa, próbuje ponownie co 15 s.

use discord_rich_presence::activity::{Activity, ActivityType, Assets, Button, StatusDisplayType, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Application ID aplikacji „Pitstop” w Discord Developer Portal.
/// Można je nadpisać w Ustawieniach → Ogólne → Discord.
pub const DEFAULT_CLIENT_ID: &str = "1580244021811617853";

const PITSTOP_ICON: &str = "https://raw.githubusercontent.com/NormalyNormal/pitstop/main/src-tauri/icons/128x128@2x.png";
const PITSTOP_URL: &str = "https://github.com/NormalyNormal/pitstop";

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Browsing,
    Playing { appid: u32, name: String },
}

enum Msg {
    Config { enabled: bool, client_id: String },
    State(State),
}

static TX: OnceLock<Mutex<Sender<Msg>>> = OnceLock::new();

fn send(msg: Msg) {
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Msg>();
        std::thread::spawn(move || worker(rx));
        Mutex::new(tx)
    });
    let _ = tx.lock().unwrap().send(msg);
}

pub fn configure(enabled: bool, client_id: &str) {
    let id = if client_id.trim().is_empty() { DEFAULT_CLIENT_ID } else { client_id.trim() };
    send(Msg::Config { enabled: enabled && !id.is_empty(), client_id: id.to_string() });
}

pub fn set(state: State) {
    send(Msg::State(state));
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn activity(state: &State, since: i64) -> Activity<'_> {
    let base = Activity::new()
        .activity_type(ActivityType::Playing)
        .timestamps(Timestamps::new().start(since));
    match state {
        State::Browsing => base
            .details(if crate::i18n::is_en() { "Browsing the library" } else { "Przegląda bibliotekę" })
            .assets(Assets::new().large_image(PITSTOP_ICON).large_text("Pitstop"))
            .buttons(vec![Button::new("Pitstop", PITSTOP_URL)]),
        State::Playing { appid, name } => base
            .name(name.as_str())
            .status_display_type(StatusDisplayType::Name)
            .details(name.as_str())
            .state(if crate::i18n::is_en() { "via Pitstop" } else { "przez Pitstop" })
            .assets(
                Assets::new()
                    .large_image(format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{appid}/header.jpg"))
                    .large_text(name.as_str())
                    .small_image(PITSTOP_ICON)
                    .small_text("Pitstop"),
            )
            .buttons(vec![
                Button::new(
                    if crate::i18n::is_en() { "View on Steam" } else { "Zobacz w Steamie" },
                    format!("https://store.steampowered.com/app/{appid}/"),
                ),
                Button::new("Pitstop", PITSTOP_URL),
            ]),
    }
}

fn worker(rx: mpsc::Receiver<Msg>) {
    let mut enabled = false;
    let mut client_id = String::new();
    let mut client: Option<DiscordIpcClient> = None;
    let mut state = State::Browsing;
    let mut since = now_ms();
    let mut dirty = true;

    loop {
        match rx.recv_timeout(Duration::from_secs(15)) {
            Ok(Msg::Config { enabled: e, client_id: id }) => {
                if id != client_id || e != enabled {
                    if let Some(mut c) = client.take() {
                        let _ = c.clear_activity();
                        let _ = c.close();
                    }
                    client_id = id;
                    enabled = e;
                    dirty = true;
                }
            }
            Ok(Msg::State(s)) => {
                if s != state {
                    state = s;
                    since = now_ms();
                    dirty = true;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if !enabled {
            continue;
        }
        if client.is_none() {
            link_sandboxed_discord();
            let mut c = DiscordIpcClient::new(&client_id);
            if c.connect().is_err() {
                continue; // Discord nie działa – spróbujemy za 15 s
            }
            client = Some(c);
            dirty = true;
        }
        if dirty {
            let c = client.as_mut().unwrap();
            if c.set_activity(activity(&state, since)).is_ok() {
                dirty = false;
            } else {
                let _ = c.close();
                client = None;
            }
        }
    }
}

/// Linux: Discord z Flatpaka lub Snapa tworzy gniazdo w swoim podfolderze
/// ($XDG_RUNTIME_DIR/app/com.discordapp.Discord/discord-ipc-0), a biblioteka szuka go
/// bezpośrednio w $XDG_RUNTIME_DIR. Dowiązanie symboliczne łączy jedno z drugim.
#[cfg(target_os = "linux")]
fn link_sandboxed_discord() {
    let Some(run) = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from) else { return };
    let link = run.join("discord-ipc-0");
    if link.exists() {
        return;
    }
    let _ = std::fs::remove_file(&link); // martwe dowiązanie po zamkniętym Discordzie
    for dir in [
        "app/com.discordapp.Discord",
        "app/com.discordapp.DiscordCanary",
        "app/dev.vencord.Vesktop",
        "snap.discord",
        "snap.discord-canary",
    ] {
        let target = run.join(dir).join("discord-ipc-0");
        if target.exists() {
            let _ = std::os::unix::fs::symlink(&target, &link);
            return;
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn link_sandboxed_discord() {}

#[cfg(test)]
mod tests {
    use super::*;

    /// `cargo test discord_ipc -- --ignored --nocapture` (Discord musi działać)
    #[test]
    #[ignore]
    fn discord_ipc() {
        let id = std::env::var("PITSTOP_DISCORD_ID").unwrap_or_else(|_| "1".into());
        let mut c = DiscordIpcClient::new(&id);
        let r = c.connect();
        println!("connect: {r:?}");
        if r.is_ok() {
            let s = State::Playing { appid: 516750, name: "My Summer Car".into() };
            println!("set: {:?}", c.set_activity(activity(&s, now_ms())));
            std::thread::sleep(Duration::from_secs(8));
            let _ = c.close();
        }
    }
}
