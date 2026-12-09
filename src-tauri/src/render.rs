//! Ustawienia renderowania dla każdej gry: API grafiki i własne argumenty uruchomienia.
//!
//! Argumenty API są „uniwersalne”: silniki ignorują nieznane przełączniki, więc
//! podajemy warianty dla Unity (-force-…), Unreala (-dx11/-vulkan) i Source (-vulkan/-gl).
//! W środowisku Wine dodatkowo ustawiamy zaplecze Direct3D (OpenGL lub Vulkan) per plik .exe
//! w kluczu HKCU\Software\Wine\AppDefaults\<gra.exe>\Direct3D.

use crate::steam::{Kind, Source};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct GameOptions {
    /// "auto" | "dx11" | "dx12" | "vulkan" | "opengl"
    pub renderer: String,
    /// Zaplecze Direct3D w Wine: "auto" | "gl" | "vulkan"
    pub wine_backend: String,
    /// Dodatkowe argumenty uruchomienia
    pub args: String,
}

pub fn renderer_args(renderer: &str) -> Vec<String> {
    let a: &[&str] = match renderer {
        "dx11" => &["-dx11", "-force-d3d11"],
        "dx12" => &["-dx12", "-force-d3d12"],
        "vulkan" => &["-vulkan", "-force-vulkan"],
        "opengl" => &["-opengl", "-gl", "-force-glcore"],
        _ => &[],
    };
    a.iter().map(|s| s.to_string()).collect()
}

/// Dzieli argumenty jak powłoka (obsługuje cudzysłowy).
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut has = false;
    for c in s.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                has = true;
            }
            (None, c) if c.is_whitespace() => {
                if has || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if has || !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub fn launch_args(o: &GameOptions) -> Vec<String> {
    let mut v = renderer_args(&o.renderer);
    v.extend(split_args(&o.args));
    v
}

/// Pliki .exe gry (bez instalatorów i narzędzi redystrybucyjnych), maks. 3 poziomy w głąb.
fn game_exes(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, depth: u8, out: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            let low = name.to_lowercase();
            if p.is_dir() {
                if depth > 0 && !["_commonredist", "redist", "directx", "vcredist", "support"].contains(&low.as_str()) {
                    walk(&p, depth - 1, out);
                }
            } else if low.ends_with(".exe")
                && !["unins", "setup", "redist", "crashreport", "crashhandler", "dxsetup", "vc_redist", "ue4prereq"]
                    .iter()
                    .any(|bad| low.contains(bad))
                && !out.contains(&name)
            {
                out.push(name);
            }
            if out.len() >= 24 {
                return;
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, 3, &mut out);
    out
}

fn wine_env(src: &Source) -> Option<(PathBuf, PathBuf)> {
    match &src.kind {
        Kind::Wine { prefix, wine } => Some((wine.clone(), prefix.clone())),
        _ => None,
    }
}

/// Ustawia zaplecze Direct3D Wine dla plików .exe gry. Działa tylko w prefiksach Wine
/// (wbudowane środowisko Pitstopa i własne prefiksy); CrossOver ma własne ustawienia butelki.
pub fn apply_wine_backend(src: &Source, game_dir: &Path, backend: &str) -> Result<usize, String> {
    let Some((wine, prefix)) = wine_env(src) else { return Ok(0) };
    let exes = game_exes(game_dir);
    for exe in &exes {
        let key = format!("HKCU\\Software\\Wine\\AppDefaults\\{exe}\\Direct3D");
        let mut cmd = Command::new(&wine);
        cmd.env("WINEPREFIX", &prefix).env("WINEDEBUG", "-all").arg("reg");
        match backend {
            "gl" | "vulkan" => {
                cmd.args(["add", &key, "/v", "renderer", "/t", "REG_SZ", "/d", backend, "/f"]);
            }
            _ => {
                cmd.args(["delete", &key, "/v", "renderer", "/f"]);
            }
        }
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let _ = cmd.status();
    }
    Ok(exes.len())
}

pub fn supports_wine_backend(src: &Source) -> bool {
    wine_env(src).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_args() {
        assert_eq!(split_args(r#"-windowed -w 1280  "-name=Jan K" ''"#), vec!["-windowed", "-w", "1280", "-name=Jan K", ""]);
        assert!(split_args("   ").is_empty());
    }

    #[test]
    fn builds_launch_args() {
        let o = GameOptions { renderer: "vulkan".into(), wine_backend: String::new(), args: "-novid".into() };
        assert_eq!(launch_args(&o), vec!["-vulkan", "-force-vulkan", "-novid"]);
        assert!(launch_args(&GameOptions::default()).is_empty());
    }
}
