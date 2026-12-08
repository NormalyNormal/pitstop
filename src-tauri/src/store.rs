//! Grafiki gier z lokalnego cache Steama oraz opisy gier ze sklepu Steam.

use crate::steam::Source;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/* ---------------- Lokalne grafiki (appcache/librarycache) ---------------- */

#[derive(Serialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Art {
    pub cover: Option<String>,
    pub hero: Option<String>,
    pub logo: Option<String>,
    pub header: Option<String>,
}

impl Art {
    fn take(&mut self, file_name: &str, path: &Path) {
        let p = Some(path.to_string_lossy().into_owned());
        // stary format: "<appid>_library_600x900.jpg"; nowy: "<appid>/library_600x900.jpg"
        let name = file_name.split_once('_').filter(|(a, _)| a.chars().all(|c| c.is_ascii_digit())).map_or(file_name, |(_, b)| b);
        match name {
            "library_600x900.jpg" | "library_600x900_2x.jpg" if self.cover.is_none() => self.cover = p,
            "library_hero.jpg" if self.hero.is_none() => self.hero = p,
            "logo.png" if self.logo.is_none() => self.logo = p,
            "library_header.jpg" | "header.jpg" if self.header.is_none() => self.header = p,
            _ => {}
        }
    }
}

pub fn librarycache_dirs(sources: &[Source]) -> Vec<PathBuf> {
    sources
        .iter()
        .map(|s| s.steam_root.join("appcache/librarycache"))
        .filter(|p| p.is_dir())
        .collect()
}

/// Mapa appid -> ścieżki do grafik, które Steam pobrał już na dysk.
pub fn art_index(dirs: &[PathBuf]) -> HashMap<u32, Art> {
    let mut out: HashMap<u32, Art> = HashMap::new();
    for dir in dirs {
        let Ok(rd) = fs::read_dir(dir) else { continue };
        for e in rd.flatten() {
            let path = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                let Ok(appid) = name.parse::<u32>() else { continue };
                let art = out.entry(appid).or_default();
                scan_app_dir(&path, art, 0);
            } else if let Some((id, _)) = name.split_once('_') {
                if let Ok(appid) = id.parse::<u32>() {
                    out.entry(appid).or_default().take(&name, &path);
                }
            }
        }
    }
    out
}

fn scan_app_dir(dir: &Path, art: &mut Art, depth: u8) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut subdirs = Vec::new();
    for e in rd.flatten() {
        let path = e.path();
        if path.is_dir() {
            subdirs.push(path);
        } else {
            art.take(&e.file_name().to_string_lossy(), &path);
        }
    }
    if depth < 2 {
        for sd in subdirs {
            scan_app_dir(&sd, art, depth + 1);
        }
    }
}

/// Aktualne adresy grafik ze sklepu Steam (IStoreBrowseService/GetItems, bez klucza API).
/// Nowsze gry mają grafiki pod adresami z hashem, więc stary adres /steam/apps/<id>/... nie działa.
pub fn remote_art(appids: &[u32]) -> Result<HashMap<u32, Art>, String> {
    let mut out = HashMap::new();
    for chunk in appids.chunks(50) {
        let ids: Vec<Value> = chunk.iter().map(|id| serde_json::json!({ "appid": id })).collect();
        let input = serde_json::json!({
            "ids": ids,
            "context": { "language": "english", "country_code": "US" },
            "data_request": { "include_assets": true }
        });
        let url = format!(
            "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={}",
            crate::account::url_encode(&input.to_string())
        );
        let v: Value = ureq::get(&url)
            .timeout(std::time::Duration::from_secs(20))
            .call()
            .map_err(|e| e.to_string())?
            .into_json()
            .map_err(|e| e.to_string())?;
        for item in v["response"]["store_items"].as_array().into_iter().flatten() {
            let (Some(appid), Some(fmt)) = (item["appid"].as_u64(), item["assets"]["asset_url_format"].as_str()) else {
                continue;
            };
            let a = &item["assets"];
            let url = |key: &str| {
                a[key].as_str().map(|file| {
                    format!("https://shared.steamstatic.com/store_item_assets/{}", fmt.replace("${FILENAME}", file))
                })
            };
            out.insert(
                appid as u32,
                Art {
                    cover: url("library_capsule_2x").or_else(|| url("library_capsule")),
                    hero: url("library_hero"),
                    logo: url("library_logo"),
                    header: url("header"),
                },
            );
        }
    }
    Ok(out)
}

/* ---------------- Opis gry ze sklepu Steam ---------------- */

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Screenshot {
    pub thumb: String,
    pub full: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct GameDetails {
    pub name: String,
    pub short_description: String,
    pub about: String,
    pub header_image: String,
    pub developers: Vec<String>,
    pub publishers: Vec<String>,
    pub genres: Vec<String>,
    pub release_date: String,
    pub screenshots: Vec<Screenshot>,
    pub requirements_min: String,
    pub requirements_rec: String,
    pub platforms: Vec<String>,
    pub metacritic: Option<u64>,
    pub price: String,
    pub is_free: bool,
    pub website: String,
}

/// Bardzo prosty HTML -> tekst (opisy w sklepie Steam są w HTML).
pub fn html_to_text(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    let mut tag = String::new();
    for c in html.chars() {
        if in_tag {
            if c == '>' {
                in_tag = false;
                let closing = tag.starts_with('/');
                let name: String = tag
                    .trim_start_matches('/')
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric())
                    .collect::<String>()
                    .to_lowercase();
                match name.as_str() {
                    "li" if !closing => out.push_str("\n• "),
                    "br" | "p" | "div" | "ul" | "ol" | "h1" | "h2" | "h3" | "h4" | "h5" => out.push('\n'),
                    _ => {}
                }
                tag.clear();
            } else {
                tag.push(c);
            }
        } else if c == '<' {
            in_tag = true;
        } else {
            out.push(c);
        }
    }
    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&reg;", "®")
        .replace("&trade;", "™")
        .replace("&copy;", "©")
        .replace("&amp;", "&");
    let mut text = String::new();
    let mut blank = 0;
    for line in decoded.lines().map(str::trim) {
        if line.is_empty() {
            blank += 1;
            if blank == 1 && !text.is_empty() {
                text.push('\n');
            }
        } else {
            blank = 0;
            text.push_str(line);
            text.push('\n');
        }
    }
    text.trim().to_string()
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default()
}

fn req(v: &Value, which: &str) -> String {
    v[which].as_str().map(html_to_text).unwrap_or_default()
}

pub fn game_details(appid: u32, english: bool) -> Result<GameDetails, String> {
    let (lang, cc) = if english { ("english", "us") } else { ("polish", "pl") };
    let url = format!("https://store.steampowered.com/api/appdetails?appids={appid}&l={lang}&cc={cc}");
    let v: Value = match ureq::get(&url).timeout(std::time::Duration::from_secs(20)).call() {
        Ok(r) => r.into_json().map_err(|e| tr!("Błędna odpowiedź sklepu Steam: {e}", "Invalid Steam store response: {e}"))?,
        Err(ureq::Error::Status(429, _)) => {
            return Err(tr!("Sklep Steam chwilowo ogranicza zapytania. Spróbuj za minutę.", "The Steam store is rate-limiting requests. Try again in a minute."))
        }
        Err(e) => return Err(tr!("Brak połączenia ze sklepem Steam: {e}", "Could not reach the Steam store: {e}")),
    };
    let entry = &v[appid.to_string()];
    if entry["success"].as_bool() != Some(true) {
        return Err(tr!("Ta gra nie ma strony w sklepie Steam (lub jest niedostępna w Twoim regionie).", "This game has no Steam store page (or it is unavailable in your region)."));
    }
    let d = &entry["data"];
    let about_html = d["about_the_game"].as_str().or(d["detailed_description"].as_str()).unwrap_or("");
    let pc = &d["pc_requirements"];
    let mut platforms = Vec::new();
    for (k, label) in [("windows", "Windows"), ("mac", "macOS"), ("linux", "Linux")] {
        if d["platforms"][k].as_bool() == Some(true) {
            platforms.push(label.to_string());
        }
    }
    Ok(GameDetails {
        name: d["name"].as_str().unwrap_or("").to_string(),
        short_description: html_to_text(d["short_description"].as_str().unwrap_or("")),
        about: html_to_text(about_html),
        header_image: d["header_image"].as_str().unwrap_or("").to_string(),
        developers: strs(&d["developers"]),
        publishers: strs(&d["publishers"]),
        genres: d["genres"]
            .as_array()
            .map(|a| a.iter().filter_map(|g| g["description"].as_str().map(String::from)).collect())
            .unwrap_or_default(),
        release_date: d["release_date"]["date"].as_str().unwrap_or("").to_string(),
        screenshots: d["screenshots"]
            .as_array()
            .map(|a| {
                a.iter()
                    .take(12)
                    .filter_map(|s| {
                        Some(Screenshot {
                            thumb: s["path_thumbnail"].as_str()?.to_string(),
                            full: s["path_full"].as_str()?.to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default(),
        requirements_min: req(pc, "minimum"),
        requirements_rec: req(pc, "recommended"),
        platforms,
        metacritic: d["metacritic"]["score"].as_u64(),
        price: d["price_overview"]["final_formatted"].as_str().unwrap_or("").to_string(),
        is_free: d["is_free"].as_bool().unwrap_or(false),
        website: d["website"].as_str().unwrap_or("").to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_html() {
        let t = html_to_text("<h2>Tytuł</h2><p>Jazda &amp; fizyka</p><ul><li>Jeden</li><li>Dwa</li></ul><br><br><br>Koniec");
        assert_eq!(t, "Tytuł\n\nJazda & fizyka\n\n• Jeden\n• Dwa\n\nKoniec");
    }

    #[test]
    fn art_name_formats() {
        let mut a = Art::default();
        a.take("227300_library_600x900.jpg", Path::new("/x/old.jpg"));
        a.take("library_hero.jpg", Path::new("/x/hero.jpg"));
        assert_eq!(a.cover.as_deref(), Some("/x/old.jpg"));
        assert_eq!(a.hero.as_deref(), Some("/x/hero.jpg"));
    }
}

#[cfg(test)]
mod local_check {
    /// `cargo test local_store -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn local_store() {
        let sources = crate::steam::discover(&crate::settings::Settings::default());
        let idx = super::art_index(&super::librarycache_dirs(&sources));
        let covers = idx.values().filter(|a| a.cover.is_some()).count();
        println!("ART apps={} with_cover={}", idx.len(), covers);
        let r = super::remote_art(&[284160, 1042420, 227300]).unwrap();
        for (id, a) in &r { println!("REMOTE {id} cover={:?}", a.cover); }
        let d = super::game_details(284160, false).unwrap();
        println!("DETAILS {} | {} | dev={:?} | screens={} | about_len={}", d.name, d.release_date, d.developers, d.screenshots.len(), d.about.len());
        println!("SHORT {}", d.short_description);
    }
}
