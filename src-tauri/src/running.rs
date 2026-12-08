//! Wykrywanie uruchomionych gier (jak „Running” w Steamie) i ich zatrzymywanie.
//!
//! Gra jest uruchomiona, jeśli działa proces, którego plik lub linia poleceń
//! wskazuje na `steamapps/common/<folder gry>/`. Działa to także dla gier
//! w Wine/CrossOver, bo tam w linii poleceń jest windowsowa ścieżka do .exe.

use crate::steam::Game;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, Signal, System, UpdateKind};

fn normalize(s: &str) -> String {
    s.replace('\\', "/").to_lowercase()
}

fn needle(game: &Game) -> Option<String> {
    let dir = std::path::Path::new(&game.install_dir).file_name()?.to_string_lossy().into_owned();
    if dir.is_empty() {
        return None;
    }
    Some(normalize(&format!("steamapps/common/{dir}/")))
}

pub struct Tracker {
    /// None, jeśli system nie pozwala czytać listy procesów.
    sys: Option<System>,
}

impl Tracker {
    pub fn new() -> Self {
        Tracker { sys: System::new().ok() }
    }

    /// Zwraca (appid, pidy procesów gry) dla każdej uruchomionej gry.
    pub fn scan(&mut self, games: &[Game]) -> Vec<(u32, Vec<Pid>)> {
        let Some(sys) = self.sys.as_mut() else { return Vec::new() };
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cmd(UpdateKind::OnlyIfNotSet)
                .with_exe(UpdateKind::OnlyIfNotSet),
        );
        let me = sysinfo::get_current_pid().ok();
        let watched: Vec<(u32, String)> = games.iter().filter_map(|g| Some((g.appid, needle(g)?))).collect();
        let mut out: Vec<(u32, Vec<Pid>)> = Vec::new();

        for (pid, proc_) in sys.processes() {
            if Some(*pid) == me {
                continue;
            }
            let mut hay = proc_.exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            for arg in proc_.cmd() {
                hay.push(' ');
                hay.push_str(&arg.to_string_lossy());
            }
            let hay = normalize(&hay);
            for (appid, n) in &watched {
                if hay.contains(n.as_str()) {
                    match out.iter_mut().find(|(a, _)| a == appid) {
                        Some((_, pids)) => pids.push(*pid),
                        None => out.push((*appid, vec![*pid])),
                    }
                }
            }
        }
        out
    }

    /// Zatrzymuje wszystkie procesy gry. Zwraca liczbę zatrzymanych procesów.
    pub fn stop(&mut self, games: &[Game], appid: u32) -> usize {
        let targets: Vec<Pid> = self
            .scan(games)
            .into_iter()
            .filter(|(a, _)| *a == appid)
            .flat_map(|(_, pids)| pids)
            .collect();
        let Some(sys) = self.sys.as_mut() else { return 0 };
        let mut stopped = 0;
        for pid in &targets {
            if let Some(p) = sys.process(*pid) {
                // najpierw grzecznie (SIGTERM), a jeśli system tego nie obsługuje, na twardo
                let ok = p.kill_with(Signal::Term).unwrap_or_else(|| p.kill());
                if ok {
                    stopped += 1;
                }
            }
        }
        // procesy, które zignorowały SIGTERM, zabijamy po chwili
        if stopped > 0 {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            sys.refresh_processes(ProcessesToUpdate::Some(&targets), true);
            for pid in &targets {
                if let Some(p) = sys.process(*pid) {
                    p.kill();
                }
            }
        }
        stopped
    }
}
