# Pitstop

Launcher gier ze Steama dla **macOS** i **Windowsa** (Tauri 2), z dodatkowymi opcjami dla BeamNG.drive.

## Jak działa
- **Windows:** czyta bibliotekę natywnego Steama i uruchamia gry przez `steam.exe -applaunch <id>`.
- **macOS:** szuka Steama dla Windowsa w butelkach **CrossOver** i **Whisky** oraz we własnych prefiksach Wine (np. Game Porting Toolkit), które dodasz w Ustawieniach. Pokazuje też gry z natywnego Steama na Maca.
- Gry są uruchamiane przez Steama, więc logowanie, licencje i aktualizacje działają normalnie.
- **BeamNG.drive:** wybór renderera (`-gfx dx11` lub `-gfx vk`), własne argumenty, lista modów, otwieranie folderów i czyszczenie folderu `temp`.

- **Status gry** jak w Steamie: „Uruchomiona” i przycisk „Zatrzymaj”.
- **Język:** polski lub angielski (Ustawienia → Ogólne).
- **Aktualizacje przez internet (OTA):** przycisk w Ustawieniach i pasek z informacją o nowej wersji.

## Wydawanie aktualizacji
1. Klucz podpisu jest w `~/.tauri/pitstop.key` (poza repozytorium). Zrób jego kopię zapasową.
2. W repozytorium na GitHubie musi być sekret `TAURI_SIGNING_PRIVATE_KEY` z zawartością tego pliku.
3. Wydanie nowej wersji: `scripts/release.sh 0.2.0`. GitHub Actions zbuduje wersje na macOS i Windows i opublikuje je w Releases razem z `latest.json`.
4. Aplikacja sprawdza `https://github.com/NormalyNormal/pitstop/releases/latest/download/latest.json`. Działa to tylko w **publicznym** repozytorium (albo z osobnym publicznym repozytorium na wydania).

## Wymagania
- Rust (`rustup`) i Tauri CLI: `cargo install tauri-cli --version "^2" --locked`
- Windows: WebView2 (jest w Windows 10 i 11) i Visual Studio Build Tools (C++)

## Uruchomienie
```bash
cd src-tauri
cargo tauri icon ../app-icon.svg   # jednorazowo: generuje ikony
cargo tauri dev                    # tryb deweloperski
cargo tauri build                  # .app/.dmg na Macu, .exe/.msi na Windowsie
```
Wersję na Windowsa buduje się na Windowsie (albo przez GitHub Actions).
