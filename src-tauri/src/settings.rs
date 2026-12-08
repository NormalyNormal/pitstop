use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

fn yes() -> bool {
    true
}

/// Własny prefiks Wine (np. Game Porting Toolkit) z zainstalowanym Steamem dla Windowsa.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WinePrefix {
    pub name: String,
    pub prefix: String,
    pub wine_bin: String,
}

/// Profil innej osoby, której bibliotekę można przeglądać.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Friend {
    pub steamid: String,
    pub name: String,
    #[serde(default)]
    pub avatar: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Pokazuj gry z natywnego Steama (Windows / macOS / Linux).
    #[serde(default = "yes")]
    pub scan_native: bool,
    /// Automatycznie szukaj Steama w butelkach CrossOver i Whisky.
    #[serde(default = "yes")]
    pub scan_bottles: bool,
    #[serde(default)]
    pub wine_prefixes: Vec<WinePrefix>,
    /// "" (domyślny), "dx11" lub "vk".
    #[serde(default)]
    pub beamng_gfx: String,
    #[serde(default)]
    pub beamng_extra_args: String,
    /// Klucz Steam Web API (https://steamcommunity.com/dev/apikey).
    #[serde(default)]
    pub steam_api_key: String,
    #[serde(default)]
    pub friends: Vec<Friend>,
    /// "" (język systemu), "pl" lub "en".
    #[serde(default)]
    pub language: String,
    /// Sprawdzaj aktualizacje Pitstopa przy starcie.
    #[serde(default = "yes")]
    pub auto_update_check: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            scan_native: true,
            scan_bottles: true,
            wine_prefixes: Vec::new(),
            beamng_gfx: String::new(),
            beamng_extra_args: String::new(),
            steam_api_key: String::new(),
            friends: Vec::new(),
            language: String::new(),
            auto_update_check: true,
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Settings {
        fs::read_to_string(path)
            .ok()
            .and_then(|txt| serde_json::from_str(&txt).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let txt = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(path, txt).map_err(|e| tr!("Nie udało się zapisać ustawień: {e}", "Could not save settings: {e}"))
    }
}
