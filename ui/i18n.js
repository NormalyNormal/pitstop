// Tłumaczenia interfejsu / UI translations. Klucze z {nazwa} są podmieniane w t().
const I18N = {
  pl: {
    'nav.library': 'Biblioteka',
    'nav.installed': 'Zainstalowane',
    'nav.others': 'Inne osoby',
    'nav.addProfile': '+ Dodaj profil',
    'nav.sources': 'Instalacje Steama',
    'nav.settings': 'Ustawienia',
    'nav.fullLibrary': 'Cała biblioteka · {name}',
    'nav.fullLibraryTitle': 'Wszystkie gry na koncie {name}',
    'nav.removeProfile': 'Usuń profil',
    'nav.startSteam': 'Uruchom Steama (np. aby się zalogować)',
    'nav.noSteam': 'Nie znaleziono Steama',
    'search': 'Szukaj gier…',
    'refresh': 'Odśwież',
    'installed': 'Zainstalowane',

    'play': '▶ Graj',
    'stop': '■ Zatrzymaj',
    'launching': 'Uruchamianie…',
    'running': 'Uruchomiona',
    'install': '⬇ Zainstaluj',
    'store': 'Sklep',
    'storePage': 'Strona w sklepie Steam',
    'gameFolder': 'Folder gry',
    'optionsMods': 'Opcje i mody',
    'installedBadge': 'Zainstalowana',
    'ownedBadge': 'Masz',
    'installIn': '⬇ Zainstaluj w: {source}',

    'toast.launching': 'Uruchamianie: {name}…',
    'toast.stopping': 'Zatrzymywanie: {name}…',
    'toast.stopped': 'Zatrzymano: {name}',
    'toast.installing': 'Otwieram instalację w: {source}…',
    'toast.noInstallSource': 'Nie znaleziono instalacji Steama, w której można zainstalować grę',
    'toast.startingSteam': 'Uruchamianie Steama…',
    'toast.settingsSaved': 'Zapisano ustawienia',
    'toast.gfxSaved': 'Zapisano renderer',
    'toast.argsSaved': 'Zapisano argumenty',
    'toast.cacheCleared': 'Wyczyszczono cache ({size})',
    'toast.needKey': 'Najpierw dodaj klucz Steam Web API w Ustawieniach',
    'toast.ownAccount': 'To Twoje konto: jest już w sekcji Biblioteka',
    'toast.prefixMissing': 'Podaj ścieżkę prefiksu i plik wine',
    'confirm.stop': 'Zatrzymać {name}?\nNiezapisane postępy w grze mogą zostać utracone.',

    'size.empty': 'pusty',
    'playtime.never': 'Nie grano',
    'gfx.default': 'Grafika: domyślna',

    'empty.noResults': 'Brak wyników dla „{q}”',
    'empty.noWinSteam.title': 'Nie znaleziono Steama dla Windowsa',
    'empty.noWinSteam.body': `<p>BeamNG.drive i inne gry tylko na Windowsa uruchomisz przez Steama zainstalowanego w CrossOver (lub Whisky / Wine).</p>
      <ol>
        <li>Zainstaluj CrossOver i utwórz butelkę z aplikacją <b>Steam</b>.</li>
        <li>Uruchom Steama, zaloguj się i zainstaluj grę.</li>
        <li>Wróć tutaj i kliknij <b>Odśwież</b>.</li>
      </ol>
      <p>Masz własny prefiks Wine (np. GPTK)? Dodaj go w <b>Ustawieniach</b>.</p>`,
    'empty.noSteam': '<h3>Nie znaleziono Steama</h3><p>Zainstaluj Steama i kliknij <b>Odśwież</b>.</p>',
    'empty.noGames.title': 'Brak zainstalowanych gier',
    'empty.noGames.withAccount': 'Kliknij <b>Cała biblioteka</b> w panelu bocznym, żeby zobaczyć wszystkie gry z konta i je zainstalować.',
    'empty.noGames.noAccount': 'Zainstaluj gry w Steamie (przycisk <b>Steam</b> obok instalacji w panelu bocznym), a potem kliknij <b>Odśwież</b>.',
    'empty.loadingLibrary': 'Wczytywanie biblioteki…',
    'empty.needKey': 'Potrzebny klucz Steam Web API',
    'empty.libraryError': 'Nie udało się wczytać biblioteki',
    'empty.keySteps': `<ol>
        <li>Wejdź na <a href="#" data-url="https://steamcommunity.com/dev/apikey">steamcommunity.com/dev/apikey</a> i zaloguj się.</li>
        <li>Jako domenę wpisz <code>localhost</code> i skopiuj klucz.</li>
        <li>Wklej go w <b>Ustawieniach</b> Pitstopa.</li>
      </ol>`,
    'empty.openSettings': 'Otwórz ustawienia',
    'empty.noneInView': 'Brak gier w tym widoku',

    'lib.games': '{n} gier',
    'lib.total': '{time} łącznie',
    'lib.installedCount': '{n} zainstalowanych',
    'lib.shared': '{n} wspólnych z Tobą',
    'lib.all': 'Wszystkie',
    'lib.installed': 'Zainstalowane',
    'lib.missing': 'Niezainstalowane',
    'lib.common': 'Wspólne',
    'lib.notOwned': 'Nie masz',
    'lib.yourPlaytime': 'Twój czas gry',
    'lib.theirPlaytime': 'Czas gry ({name})',
    'lib.noSource': 'Nie znaleziono instalacji Steama.',
    'lib.notOwnedHint': 'Nie masz tej gry na swoim koncie.',
    'lib.macHint': 'Gry tylko na Windowsa (np. BeamNG.drive) instaluj w Steamie z CrossOver / Wine. Steam na Maca pokaże je jako niedostępne.',

    'beam.title': 'Uruchamianie BeamNG.drive',
    'beam.renderer': 'Renderer',
    'beam.rendererDefault': 'Domyślny (z ustawień gry)',
    'beam.args': 'Dodatkowe argumenty',
    'beam.argsPh': 'np. -console',
    'beam.autosave': 'Zapisuje się automatycznie i działa przy każdym uruchomieniu z Pitstopa.',
    'beam.searching': 'Szukam folderu użytkownika…',
    'beam.modsCache': 'Mody i cache',
    'beam.noUserFolder': 'Nie znaleziono folderu użytkownika BeamNG. Uruchom grę raz, a potem otwórz ten panel ponownie.',
    'beam.noMods': 'Brak modów (.zip) w folderze mods.',
    'beam.mods': 'Mody ({n})',
    'beam.openMods': 'Otwórz folder modów',
    'beam.userFolder': 'Folder użytkownika',
    'beam.cache': 'Cache',
    'beam.cacheHint': 'Folder <code>temp</code>: {size}. Wyczyszczenie pomaga przy błędach po aktualizacji gry lub modów; gra odbuduje go przy starcie.',
    'beam.clear': 'Wyczyść cache',
    'beam.clearConfirm': 'Usunąć folder temp BeamNG.drive ({size})?\nMody i zapisy pozostaną nietknięte.',

    'set.title': 'Ustawienia',
    'set.general': 'Ogólne',
    'set.language': 'Język',
    'set.langAuto': 'Systemowy',
    'set.apiKey': 'Klucz Steam Web API',
    'set.apiKeyHint': 'Potrzebny, żeby pokazać <b>wszystkie</b> gry z konta (także niezainstalowane) oraz biblioteki innych osób. Wygenerujesz go za darmo na <a href="#" data-url="https://steamcommunity.com/dev/apikey">steamcommunity.com/dev/apikey</a> (jako domenę wpisz np. <code>localhost</code>). Klucz jest zapisywany tylko na tym komputerze.',
    'set.apiKeyPh': 'Wklej klucz API',
    'set.sources': 'Instalacje Steama',
    'set.native': 'Pokazuj gry z natywnego Steama',
    'set.bottles': 'Szukaj Steama w butelkach CrossOver i Whisky',
    'set.prefixes': 'Własne prefiksy Wine',
    'set.prefixesHint': 'Np. Game Porting Toolkit. Prefiks musi zawierać Steama dla Windowsa (<code>drive_c/Program Files (x86)/Steam/steam.exe</code>).',
    'set.noPrefixes': 'Brak własnych prefiksów.',
    'set.pfName': 'Nazwa (np. GPTK)',
    'set.pfPrefix': 'Ścieżka prefiksu, np. /Users/ja/my-game-prefix',
    'set.pfWine': 'Plik wine, np. /opt/homebrew/bin/wine64',
    'set.add': 'Dodaj',
    'set.remove': 'Usuń',
    'set.updates': 'Aktualizacje',
    'set.autoUpdate': 'Sprawdzaj aktualizacje przy starcie',
    'set.checkUpdates': 'Sprawdź aktualizacje',
    'set.version': 'Wersja {v}',
    'cancel': 'Anuluj',
    'save': 'Zapisz',

    'upd.checking': 'Sprawdzanie…',
    'upd.none': 'Masz najnowszą wersję.',
    'upd.available': 'Dostępna nowa wersja {v}',
    'upd.install': 'Zaktualizuj i uruchom ponownie',
    'upd.later': 'Później',
    'upd.downloading': 'Pobieranie aktualizacji… {p}',
    'upd.installing': 'Instalowanie…',
    'upd.error': 'Nie udało się sprawdzić aktualizacji: {e}',

    'friend.title': 'Dodaj profil Steam',
    'friend.hint': 'Wklej link do profilu (np. <code>steamcommunity.com/id/nazwa</code>), SteamID64 albo nazwę z linku. Lista gier tej osoby musi być publiczna.',
    'friend.searching': 'Szukam…',
  },

  en: {
    'nav.library': 'Library',
    'nav.installed': 'Installed',
    'nav.others': 'Other people',
    'nav.addProfile': '+ Add profile',
    'nav.sources': 'Steam installations',
    'nav.settings': 'Settings',
    'nav.fullLibrary': 'Full library · {name}',
    'nav.fullLibraryTitle': 'All games on account {name}',
    'nav.removeProfile': 'Remove profile',
    'nav.startSteam': 'Start Steam (e.g. to sign in)',
    'nav.noSteam': 'Steam not found',
    'search': 'Search games…',
    'refresh': 'Refresh',
    'installed': 'Installed',

    'play': '▶ Play',
    'stop': '■ Stop',
    'launching': 'Launching…',
    'running': 'Running',
    'install': '⬇ Install',
    'store': 'Store',
    'storePage': 'Steam store page',
    'gameFolder': 'Game folder',
    'optionsMods': 'Options & mods',
    'installedBadge': 'Installed',
    'ownedBadge': 'Owned',
    'installIn': '⬇ Install in: {source}',

    'toast.launching': 'Launching {name}…',
    'toast.stopping': 'Stopping {name}…',
    'toast.stopped': 'Stopped {name}',
    'toast.installing': 'Opening install in: {source}…',
    'toast.noInstallSource': 'No Steam installation found to install the game in',
    'toast.startingSteam': 'Starting Steam…',
    'toast.settingsSaved': 'Settings saved',
    'toast.gfxSaved': 'Renderer saved',
    'toast.argsSaved': 'Arguments saved',
    'toast.cacheCleared': 'Cache cleared ({size})',
    'toast.needKey': 'Add a Steam Web API key in Settings first',
    'toast.ownAccount': 'That is your account: it is already under Library',
    'toast.prefixMissing': 'Enter the prefix path and the wine binary',
    'confirm.stop': 'Stop {name}?\nUnsaved game progress may be lost.',

    'size.empty': 'empty',
    'playtime.never': 'Never played',
    'gfx.default': 'Graphics: default',

    'empty.noResults': 'No results for “{q}”',
    'empty.noWinSteam.title': 'Steam for Windows not found',
    'empty.noWinSteam.body': `<p>Run BeamNG.drive and other Windows-only games through Steam installed in CrossOver (or Whisky / Wine).</p>
      <ol>
        <li>Install CrossOver and create a bottle with the <b>Steam</b> application.</li>
        <li>Start Steam, sign in and install the game.</li>
        <li>Come back here and click <b>Refresh</b>.</li>
      </ol>
      <p>Have your own Wine prefix (e.g. GPTK)? Add it in <b>Settings</b>.</p>`,
    'empty.noSteam': '<h3>Steam not found</h3><p>Install Steam and click <b>Refresh</b>.</p>',
    'empty.noGames.title': 'No installed games',
    'empty.noGames.withAccount': 'Click <b>Full library</b> in the sidebar to see every game on your account and install it.',
    'empty.noGames.noAccount': 'Install games in Steam (the <b>Steam</b> button next to an installation in the sidebar), then click <b>Refresh</b>.',
    'empty.loadingLibrary': 'Loading library…',
    'empty.needKey': 'Steam Web API key required',
    'empty.libraryError': 'Could not load the library',
    'empty.keySteps': `<ol>
        <li>Go to <a href="#" data-url="https://steamcommunity.com/dev/apikey">steamcommunity.com/dev/apikey</a> and sign in.</li>
        <li>Enter <code>localhost</code> as the domain and copy the key.</li>
        <li>Paste it into Pitstop <b>Settings</b>.</li>
      </ol>`,
    'empty.openSettings': 'Open settings',
    'empty.noneInView': 'No games in this view',

    'lib.games': '{n} games',
    'lib.total': '{time} total',
    'lib.installedCount': '{n} installed',
    'lib.shared': '{n} in common with you',
    'lib.all': 'All',
    'lib.installed': 'Installed',
    'lib.missing': 'Not installed',
    'lib.common': 'In common',
    'lib.notOwned': 'You don’t own',
    'lib.yourPlaytime': 'Your playtime',
    'lib.theirPlaytime': 'Playtime ({name})',
    'lib.noSource': 'No Steam installation found.',
    'lib.notOwnedHint': 'You don’t own this game.',
    'lib.macHint': 'Install Windows-only games (e.g. BeamNG.drive) in Steam inside CrossOver / Wine. Steam for Mac shows them as unavailable.',

    'beam.title': 'BeamNG.drive launch options',
    'beam.renderer': 'Renderer',
    'beam.rendererDefault': 'Default (from game settings)',
    'beam.args': 'Extra arguments',
    'beam.argsPh': 'e.g. -console',
    'beam.autosave': 'Saved automatically and applied every time you launch from Pitstop.',
    'beam.searching': 'Looking for the user folder…',
    'beam.modsCache': 'Mods & cache',
    'beam.noUserFolder': 'BeamNG user folder not found. Launch the game once, then reopen this panel.',
    'beam.noMods': 'No mods (.zip) in the mods folder.',
    'beam.mods': 'Mods ({n})',
    'beam.openMods': 'Open mods folder',
    'beam.userFolder': 'User folder',
    'beam.cache': 'Cache',
    'beam.cacheHint': 'The <code>temp</code> folder: {size}. Clearing it helps with errors after game or mod updates; the game rebuilds it on start.',
    'beam.clear': 'Clear cache',
    'beam.clearConfirm': 'Delete the BeamNG.drive temp folder ({size})?\nMods and saves stay untouched.',

    'set.title': 'Settings',
    'set.general': 'General',
    'set.language': 'Language',
    'set.langAuto': 'System',
    'set.apiKey': 'Steam Web API key',
    'set.apiKeyHint': 'Needed to show <b>all</b> games on your account (including uninstalled ones) and other people’s libraries. Get one for free at <a href="#" data-url="https://steamcommunity.com/dev/apikey">steamcommunity.com/dev/apikey</a> (enter e.g. <code>localhost</code> as the domain). The key is stored only on this computer.',
    'set.apiKeyPh': 'Paste your API key',
    'set.sources': 'Steam installations',
    'set.native': 'Show games from native Steam',
    'set.bottles': 'Look for Steam in CrossOver and Whisky bottles',
    'set.prefixes': 'Custom Wine prefixes',
    'set.prefixesHint': 'E.g. Game Porting Toolkit. The prefix must contain Steam for Windows (<code>drive_c/Program Files (x86)/Steam/steam.exe</code>).',
    'set.noPrefixes': 'No custom prefixes.',
    'set.pfName': 'Name (e.g. GPTK)',
    'set.pfPrefix': 'Prefix path, e.g. /Users/me/my-game-prefix',
    'set.pfWine': 'Wine binary, e.g. /opt/homebrew/bin/wine64',
    'set.add': 'Add',
    'set.remove': 'Remove',
    'set.updates': 'Updates',
    'set.autoUpdate': 'Check for updates on startup',
    'set.checkUpdates': 'Check for updates',
    'set.version': 'Version {v}',
    'cancel': 'Cancel',
    'save': 'Save',

    'upd.checking': 'Checking…',
    'upd.none': 'You’re on the latest version.',
    'upd.available': 'New version {v} available',
    'upd.install': 'Update and restart',
    'upd.later': 'Later',
    'upd.downloading': 'Downloading update… {p}',
    'upd.installing': 'Installing…',
    'upd.error': 'Could not check for updates: {e}',

    'friend.title': 'Add a Steam profile',
    'friend.hint': 'Paste a profile link (e.g. <code>steamcommunity.com/id/name</code>), a SteamID64 or the name from the link. The person’s game list must be public.',
    'friend.searching': 'Searching…',
  },
};

let LANG = 'pl';

function resolveLanguage(setting) {
  if (setting === 'pl' || setting === 'en') return setting;
  return (navigator.language || 'en').toLowerCase().startsWith('pl') ? 'pl' : 'en';
}

/** t('key', {name: 'x'}) – tekst w bieżącym języku. Wartości NIE są escapowane. */
function t(key, vars = {}) {
  const s = I18N[LANG][key] ?? I18N.en[key] ?? key;
  return s.replace(/\{(\w+)\}/g, (_, k) => (k in vars ? vars[k] : `{${k}}`));
}

/** Tłumaczy statyczny HTML: data-i18n (textContent), data-i18n-html, data-i18n-ph (placeholder). */
function applyStaticTranslations(root = document) {
  document.documentElement.lang = LANG;
  root.querySelectorAll('[data-i18n]').forEach((el) => { el.textContent = t(el.dataset.i18n); });
  root.querySelectorAll('[data-i18n-html]').forEach((el) => { el.innerHTML = t(el.dataset.i18nHtml); });
  root.querySelectorAll('[data-i18n-ph]').forEach((el) => { el.placeholder = t(el.dataset.i18nPh); });
}
