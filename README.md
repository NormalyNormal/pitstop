# Pitstop

Launcher gier ze Steama dla **macOS**, **Windowsa** i **Linuksa** (Tauri 2), z dodatkowymi opcjami dla BeamNG.drive.

## Jak działa
- **Windows:** czyta bibliotekę natywnego Steama i uruchamia gry przez `steam.exe -applaunch <id>`.
- **macOS:** szuka Steama dla Windowsa w butelkach **CrossOver** i **Whisky** oraz we własnych prefiksach Wine (np. Game Porting Toolkit), które dodasz w Ustawieniach. Pokazuje też gry z natywnego Steama na Maca.
- **Linux:** czyta bibliotekę natywnego Steama (paczka systemowa, Flatpak lub Snap). Gry tylko na Windowsa, np. BeamNG.drive, Steam uruchamia przez **Protona** (Steam → Ustawienia → Zgodność → Steam Play dla wszystkich tytułów). Pitstop znajduje też Steama dla Windowsa w butelkach **Bottles** i prefiksach **Lutrisa** (`~/Games`). Własne środowisko Wine używa `wine` z systemu albo pobiera build Kron4ek/Wine-Builds. Aktywność na Discordzie działa także z Discordem z Flatpaka i Snapa.
- Gry są uruchamiane przez Steama, więc logowanie, licencje i aktualizacje działają normalnie.
- **BeamNG.drive:** wybór renderera (`-gfx dx11` lub `-gfx vk`), własne argumenty, lista modów, otwieranie folderów i czyszczenie folderu `temp`.

- **Status gry** jak w Steamie: „Uruchomiona” i przycisk „Zatrzymaj”.
- **Język:** polski lub angielski (Ustawienia → Ogólne).
- **Aktualizacje przez internet (OTA):** przycisk w Ustawieniach i pasek z informacją o nowej wersji.

## Wydawanie aktualizacji
1. Klucz podpisu jest w `~/.tauri/pitstop.key` (poza repozytorium). Zrób jego kopię zapasową.
2. W repozytorium na GitHubie musi być sekret `TAURI_SIGNING_PRIVATE_KEY` z zawartością tego pliku.
3. Wydanie nowej wersji: `scripts/release.sh 0.2.0`. GitHub Actions zbuduje wersje na macOS, Windows i Linux i opublikuje je w Releases razem z `latest.json`.
4. Aplikacja sprawdza `https://github.com/NormalyNormal/pitstop/releases/latest/download/latest.json`. Działa to tylko w **publicznym** repozytorium (albo z osobnym publicznym repozytorium na wydania).

## Wymagania
- Rust (`rustup`) i Tauri CLI: `cargo install tauri-cli --version "^2" --locked`
- Linux (Ubuntu/Debian): `sudo apt install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf build-essential`
- Linux, SteamCMD: biblioteki 32-bitowe, np. `sudo dpkg --add-architecture i386 && sudo apt update && sudo apt install lib32gcc-s1`
- Windows: WebView2 (jest w Windows 10 i 11) i Visual Studio Build Tools (C++)

## Uruchomienie
```bash
cd src-tauri
cargo tauri icon ../app-icon.svg   # jednorazowo: generuje ikony
cargo tauri dev                    # tryb deweloperski
cargo tauri build                  # .app/.dmg na Macu, .exe/.msi na Windowsie, AppImage/.deb/.rpm na Linuksie
```
Wersję na Windowsa buduje się na Windowsie (albo przez GitHub Actions).
