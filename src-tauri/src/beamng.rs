//! Dodatki dla BeamNG.drive: argumenty startowe, folder użytkownika, mody, cache.

use crate::settings::Settings;
use crate::steam::Source;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

pub const APPID: u32 = 284160;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModInfo {
    pub name: String,
    pub size: u64,
    pub repo: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BeamInfo {
    pub user_folder: Option<String>,
    pub mods_dir: Option<String>,
    pub mods: Vec<ModInfo>,
    pub temp_size: u64,
}

pub fn launch_args(settings: &Settings) -> Vec<String> {
    let mut args = Vec::new();
    match settings.beamng_gfx.as_str() {
        "dx11" | "vk" => {
            args.push("-gfx".to_string());
            args.push(settings.beamng_gfx.clone());
        }
        _ => {}
    }
    args.extend(settings.beamng_extra_args.split_whitespace().map(String::from));
    args
}

fn local_appdata_dirs(src: &Source) -> Vec<PathBuf> {
    let mut out = Vec::new();
    match src.prefix() {
        Some(prefix) => {
            if let Ok(rd) = fs::read_dir(prefix.join("drive_c/users")) {
                for e in rd.flatten() {
                    if e.file_name() != "Public" {
                        out.push(e.path().join("AppData/Local"));
                    }
                }
            }
        }
        None => {
            if cfg!(target_os = "windows") {
                if let Some(d) = dirs::data_local_dir() {
                    out.push(d);
                }
            } else {
                // Linux: gra uruchamiana przez Proton
                for lib in src.library_dirs() {
                    out.push(lib.join(format!(
                        "steamapps/compatdata/{APPID}/pfx/drive_c/users/steamuser/AppData/Local"
                    )));
                }
                if let Some(d) = dirs::data_local_dir() {
                    out.push(d);
                }
            }
        }
    }
    out
}

fn version_key(name: &str) -> Vec<u32> {
    name.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

fn newest_version_dir(parent: &Path) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(parent)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
        })
        .collect();
    dirs.sort_by_key(|p| version_key(p.file_name().and_then(|n| n.to_str()).unwrap_or("")));
    dirs.pop()
}

pub fn find_user_folder(src: &Source, install_dir: Option<&Path>) -> Option<PathBuf> {
    // 1. Własna ścieżka ustawiona w startup.ini gry
    if let Some(dir) = install_dir {
        if let Ok(txt) = fs::read_to_string(dir.join("startup.ini")) {
            for line in txt.lines() {
                if let Some((k, v)) = line.trim().split_once('=') {
                    let v = v.trim().trim_matches('"');
                    if k.trim().eq_ignore_ascii_case("UserPath") && !v.is_empty() {
                        let p = src.map_path(v);
                        if p.is_dir() {
                            return Some(p);
                        }
                    }
                }
            }
        }
    }
    // 2. Domyślne położenia (nowe: BeamNG/BeamNG.drive/current, starsze: BeamNG.drive/<wersja>)
    for base in local_appdata_dirs(src) {
        for cand in [base.join("BeamNG/BeamNG.drive/current"), base.join("BeamNG.drive/current")] {
            if cand.is_dir() {
                return Some(cand);
            }
        }
        for parent in [base.join("BeamNG/BeamNG.drive"), base.join("BeamNG.drive")] {
            if let Some(v) = newest_version_dir(&parent) {
                return Some(v);
            }
        }
    }
    None
}

fn dir_size(p: &Path) -> u64 {
    let Ok(rd) = fs::read_dir(p) else { return 0 };
    rd.flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

fn list_zips(dir: &Path, repo: bool, out: &mut Vec<ModInfo>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let path = e.path();
        if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")) {
            out.push(ModInfo {
                name: path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
                size: e.metadata().map(|m| m.len()).unwrap_or(0),
                repo,
            });
        }
    }
}

pub fn info(src: &Source, install_dir: Option<&Path>) -> BeamInfo {
    let Some(uf) = find_user_folder(src, install_dir) else {
        return BeamInfo { user_folder: None, mods_dir: None, mods: Vec::new(), temp_size: 0 };
    };
    let mods_dir = uf.join("mods");
    let mut mods = Vec::new();
    list_zips(&mods_dir, false, &mut mods);
    list_zips(&mods_dir.join("repo"), true, &mut mods);
    mods.sort_by_key(|m| m.name.to_lowercase());
    BeamInfo {
        user_folder: Some(uf.to_string_lossy().into_owned()),
        mods_dir: Some(mods_dir.to_string_lossy().into_owned()),
        mods,
        temp_size: dir_size(&uf.join("temp")),
    }
}

/// Usuwa folder `temp` w folderze użytkownika BeamNG (gra odtworzy go przy starcie).
pub fn clear_cache(src: &Source, install_dir: Option<&Path>) -> Result<u64, String> {
    let uf = find_user_folder(src, install_dir).ok_or_else(|| tr!("Nie znaleziono folderu użytkownika BeamNG.drive", "BeamNG.drive user folder not found"))?;
    let temp = uf.join("temp");
    if !temp.is_dir() {
        return Ok(0);
    }
    let size = dir_size(&temp);
    let shown = temp.display();
    fs::remove_dir_all(&temp).map_err(|e| tr!("Nie udało się usunąć {shown}: {e}", "Could not delete {shown}: {e}"))?;
    Ok(size)
}
