//! Konta Steam zalogowane na tym komputerze oraz pełne biblioteki gier
//! (własne i innych osób) pobierane przez Steam Web API.

use crate::steam::Source;
use crate::vdf;
use serde::Serialize;
use serde_json::Value;
use std::fs;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub steamid: String,
    pub persona: String,
    pub account_name: String,
    pub most_recent: bool,
    pub source_ids: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnedGame {
    pub appid: u32,
    pub name: String,
    pub playtime_minutes: u64,
    pub last_played: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub steamid: String,
    pub name: String,
    pub avatar: String,
}

/// Konta z plików `config/loginusers.vdf` wszystkich wykrytych instalacji Steama.
pub fn accounts(sources: &[Source]) -> Vec<Account> {
    let mut out: Vec<Account> = Vec::new();
    for src in sources {
        let Ok(txt) = fs::read_to_string(src.steam_root.join("config/loginusers.vdf")) else { continue };
        let root = vdf::parse(&txt);
        let Some(users) = root.get("users") else { continue };
        for (steamid, user) in users.entries() {
            if steamid.len() != 17 || !steamid.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            if let Some(acc) = out.iter_mut().find(|a| &a.steamid == steamid) {
                acc.source_ids.push(src.id.clone());
                continue;
            }
            out.push(Account {
                steamid: steamid.clone(),
                persona: user.str_at("PersonaName").unwrap_or("").to_string(),
                account_name: user.str_at("AccountName").unwrap_or("").to_string(),
                most_recent: user.str_at("MostRecent") == Some("1"),
                source_ids: vec![src.id.clone()],
            });
        }
    }
    out.sort_by_key(|a| !a.most_recent);
    out
}

pub fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn api_get(path: &str, query: &str) -> Result<Value, String> {
    let url = format!("https://api.steampowered.com/{path}?{query}&format=json");
    match ureq::get(&url).timeout(std::time::Duration::from_secs(20)).call() {
        Ok(resp) => resp.into_json::<Value>().map_err(|e| tr!("Błędna odpowiedź Steama: {e}", "Invalid response from Steam: {e}")),
        Err(ureq::Error::Status(401 | 403, _)) => Err(tr!("Steam odrzucił klucz API. Sprawdź go w Ustawieniach.", "Steam rejected the API key. Check it in Settings.")),
        Err(ureq::Error::Status(429, _)) => Err(tr!("Za dużo zapytań do Steama. Spróbuj za chwilę.", "Too many requests to Steam. Try again in a moment.")),
        Err(ureq::Error::Status(code, _)) => Err(tr!("Steam zwrócił błąd HTTP {code}", "Steam returned HTTP error {code}")),
        Err(e) => Err(tr!("Brak połączenia ze Steamem: {e}", "Could not connect to Steam: {e}")),
    }
}

fn require_key(key: &str) -> Result<&str, String> {
    let key = key.trim();
    if key.is_empty() {
        Err(tr!("Dodaj klucz Steam Web API w Ustawieniach, aby wczytać pełną bibliotekę.", "Add a Steam Web API key in Settings to load the full library."))
    } else {
        Ok(key)
    }
}

pub fn owned_games(key: &str, steamid: &str) -> Result<Vec<OwnedGame>, String> {
    let key = require_key(key)?;
    let v = api_get(
        "IPlayerService/GetOwnedGames/v1/",
        &format!(
            "key={}&steamid={}&include_appinfo=1&include_played_free_games=1",
            url_encode(key),
            url_encode(steamid)
        ),
    )?;
    let Some(games) = v["response"]["games"].as_array() else {
        return Err(tr!("Lista gier tego profilu jest prywatna (lub profil nie ma gier).", "This profile's game list is private (or it has no games)."));
    };
    let mut out: Vec<OwnedGame> = games
        .iter()
        .filter_map(|g| {
            Some(OwnedGame {
                appid: u32::try_from(g["appid"].as_u64()?).ok()?,
                name: g["name"].as_str().unwrap_or("").to_string(),
                playtime_minutes: g["playtime_forever"].as_u64().unwrap_or(0),
                last_played: g["rtime_last_played"].as_u64().unwrap_or(0),
            })
        })
        .collect();
    out.sort_by(|a, b| {
        b.playtime_minutes
            .cmp(&a.playtime_minutes)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(out)
}

/// Przyjmuje SteamID64, link do profilu (/profiles/… lub /id/…) albo samą nazwę z linku.
pub fn resolve_profile(key: &str, input: &str) -> Result<Profile, String> {
    let key = require_key(key)?;
    let input = input.trim().trim_end_matches('/');
    let tail = |marker: &str| input.split(marker).nth(1).map(|s| s.split('/').next().unwrap_or(s).to_string());

    let steamid = if let Some(id) = tail("/profiles/") {
        id
    } else if input.len() == 17 && input.chars().all(|c| c.is_ascii_digit()) {
        input.to_string()
    } else {
        let vanity = tail("/id/").unwrap_or_else(|| input.to_string());
        let v = api_get(
            "ISteamUser/ResolveVanityURL/v1/",
            &format!("key={}&vanityurl={}", url_encode(key), url_encode(&vanity)),
        )?;
        match v["response"]["steamid"].as_str() {
            Some(id) => id.to_string(),
            None => return Err(tr!("Nie znaleziono profilu „{vanity}”.", "Profile \"{vanity}\" not found.")),
        }
    };

    let v = api_get(
        "ISteamUser/GetPlayerSummaries/v2/",
        &format!("key={}&steamids={}", url_encode(key), url_encode(&steamid)),
    )?;
    let p = &v["response"]["players"][0];
    if p.is_null() {
        return Err(tr!("Nie znaleziono profilu o tym SteamID.", "No profile found for this SteamID."));
    }
    Ok(Profile {
        steamid,
        name: p["personaname"].as_str().unwrap_or("?").to_string(),
        avatar: p["avatarfull"].as_str().unwrap_or("").to_string(),
    })
}
