const { invoke, convertFileSrc } = window.__TAURI__.core;

const BEAMNG = 284160;
const LAUNCH_TIMEOUT_MS = 90_000;
const REMOTE_ART_KEY = 'pitstop.remoteArt.v1';
const REMOTE_ART_TTL = 7 * 24 * 3600 * 1000;

const DEFAULTS = {
  scanNative: true, scanBottles: true, beamngGfx: '', beamngExtraArgs: '',
  language: '', autoUpdateCheck: true, afterLaunch: 'none', confirmStop: true,
  defaultView: 'installed', sort: 'recent', coverSize: 'm', defaultInstallSource: '',
};

const state = {
  platform: '',
  settings: null,
  sources: [],
  games: [],             // zainstalowane gry (ze wszystkich instalacji Steama)
  accounts: [],          // konta Steama zalogowane na tym komputerze
  libraries: {},         // steamid -> { games, error, loading }
  view: { type: 'installed', source: 'all' },
  libFilter: 'all',      // all | installed | missing
  query: '',
  running: new Set(),    // appid uruchomionych gier
  launching: new Map(),  // appid -> czas kliknięcia „Graj”
  localArt: {},          // appid -> ścieżki grafik z dysku (cache Steama)
  remoteArt: {},         // appid -> adresy grafik ze sklepu Steam (lub null)
  details: {},           // appid -> opis ze sklepu | { error }
};

const $ = (sel) => document.querySelector(sel);
const $$ = (sel) => document.querySelectorAll(sel);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const cdn = (id, file) => `https://cdn.cloudflare.steamstatic.com/steam/apps/${id}/${file}`;
const storeUrl = (id) => `https://store.steampowered.com/app/${id}/`;

function fmtSize(bytes) {
  if (!bytes) return '';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  while (bytes >= 1024 && i < units.length - 1) { bytes /= 1024; i++; }
  return `${bytes.toLocaleString(LANG, { maximumFractionDigits: i >= 3 ? 1 : 0 })} ${units[i]}`;
}

function fmtPlaytime(min) {
  if (!min) return t('playtime.never');
  if (min < 60) return `${min} min`;
  const h = min / 60;
  return `${h.toLocaleString(LANG, { maximumFractionDigits: h < 10 ? 1 : 0 })} h`;
}

function fmtDate(unixSec) {
  return unixSec ? new Date(unixSec * 1000).toLocaleDateString(LANG, { day: 'numeric', month: 'short', year: 'numeric' }) : '—';
}

function initials(name) {
  return name.split(/\s+/).filter(Boolean).slice(0, 3).map((w) => w[0]).join('').toUpperCase();
}

function toast(msg, kind = 'info') {
  const el = $('#toast');
  el.textContent = msg;
  el.className = `show ${kind}`;
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => { el.className = ''; }, 3800);
}

async function call(cmd, args, { quiet = false } = {}) {
  try {
    return await invoke(cmd, args);
  } catch (e) {
    if (!quiet) toast(String(e), 'error');
    throw e;
  }
}

/* ---------------- Grafiki: dysk -> sklep Steam -> stary CDN ---------------- */

function artCandidates(appid, kind) {
  const local = state.localArt[appid] ?? {};
  const remote = state.remoteArt[appid] ?? {};
  const legacy = { cover: 'library_600x900.jpg', hero: 'library_hero.jpg', logo: 'logo.png', header: 'header.jpg' }[kind];
  const list = [local[kind] && convertFileSrc(local[kind]), remote[kind], cdn(appid, legacy)];
  return [...new Set(list.filter(Boolean))];
}

/** <img> z listą zapasowych adresów. Dla okładki na końcu są poziome nagłówki (klasa .wide). */
function imgHtml(appid, kind, { cls = '', alt = '', title = '' } = {}) {
  const urls = artCandidates(appid, kind);
  if (kind === 'cover') urls.push(...artCandidates(appid, 'header').map((u) => `W|${u}`));
  const [first, ...rest] = urls;
  return `<img class="${cls}" alt="${esc(alt)}" loading="lazy" src="${esc(first)}"
    data-fb="${esc(JSON.stringify(rest))}" ${title ? `data-title="${esc(title)}"` : ''}>`;
}

function onImgError(e) {
  const img = e.target;
  if (img.tagName !== 'IMG' || !img.dataset.fb) return;
  const rest = JSON.parse(img.dataset.fb);
  if (rest.length) {
    let next = rest.shift();
    if (next.startsWith('W|')) { next = next.slice(2); img.classList.add('wide'); }
    img.dataset.fb = JSON.stringify(rest);
    img.src = next;
  } else if (img.dataset.title) {
    // logo nie istnieje: pokaż nazwę gry
    const cls = img.classList.contains('gp-logo') ? 'gp-title' : 'featured-name';
    img.replaceWith(Object.assign(document.createElement('h1'), { className: cls, textContent: img.dataset.title }));
  } else {
    img.remove();
  }
}

async function loadLocalArt() {
  try { state.localArt = await invoke('art_index'); } catch { state.localArt = {}; }
}

function loadRemoteArtCache() {
  try {
    const saved = JSON.parse(localStorage.getItem(REMOTE_ART_KEY) || '{}');
    if (Date.now() - (saved.at || 0) < REMOTE_ART_TTL) state.remoteArt = saved.art || {};
  } catch { /* uszkodzony cache */ }
}

const remoteRequested = new Set();
/** Pobiera aktualne adresy grafik dla gier, których okładek nie ma na dysku. */
async function ensureRemoteArt(appids) {
  const need = [...new Set(appids)].filter((id) => !state.localArt[id]?.cover && !(id in state.remoteArt) && !remoteRequested.has(id));
  if (!need.length) return;
  need.forEach((id) => remoteRequested.add(id));
  try {
    const found = await invoke('remote_art', { appids: need });
    for (const id of need) state.remoteArt[id] = found[id] ?? null;
    localStorage.setItem(REMOTE_ART_KEY, JSON.stringify({ at: Date.now(), art: state.remoteArt }));
    if (state.view.type !== 'game') render();
  } catch { need.forEach((id) => remoteRequested.delete(id)); }
}

/* ---------------- Dane ---------------- */

/** Konta „moje”: zalogowane w Pitstopie + zalogowane w Steamie na tym komputerze. */
function myAccounts() {
  const out = [];
  const acc = state.settings.account;
  if (acc) out.push({ steamid: acc.steamid, persona: acc.name, accountName: acc.name, avatar: acc.avatar });
  for (const a of state.accounts) if (!out.some((o) => o.steamid === a.steamid)) out.push(a);
  return out;
}

async function refresh() {
  const grid = $('#grid');
  grid.classList.add('loading');
  try {
    const [sources, games, accounts] = await Promise.all([
      call('list_sources'), call('list_games'), call('list_accounts'),
    ]);
    state.sources = sources;
    state.games = games;
    state.accounts = accounts;
    await loadLocalArt();
    if (state.view.type === 'installed' && state.view.source !== 'all' && !sources.some((s) => s.id === state.view.source)) {
      state.view = { type: 'installed', source: 'all' };
    }
  } finally {
    grid.classList.remove('loading');
  }
  if (state.view.type === 'library') loadLibrary(state.view.steamid, true);
  render();
  ensureRemoteArt(games.map((g) => g.appid));
  pollRunning();
}

async function loadLibrary(steamid, force = false) {
  const cur = state.libraries[steamid];
  if (cur && (cur.loading || (cur.games && !force))) return;
  state.libraries[steamid] = { loading: true, games: cur?.games ?? null, error: null };
  render();
  try {
    const games = await call('owned_games', { steamid }, { quiet: true });
    state.libraries[steamid] = { loading: false, games, error: null };
    ensureRemoteArt(games.map((g) => g.appid));
  } catch (e) {
    state.libraries[steamid] = { loading: false, games: null, error: String(e) };
  }
  render();
}

function installedByAppid(appid) {
  return state.games.find((g) => g.appid === appid);
}

/** Wpis z biblioteki konta (czas gry itd.): najpierw moje konta, potem oglądany profil. */
function ownedEntry(appid) {
  const ids = myAccounts().map((a) => a.steamid);
  if (state.view.back?.type === 'library') ids.push(state.view.back.steamid);
  for (const id of ids) {
    const g = state.libraries[id]?.games?.find((x) => x.appid === appid);
    if (g) return { ...g, mine: myAccounts().some((a) => a.steamid === id) };
  }
  return null;
}

/** Gry, które posiadasz na swoich kontach (z wczytanych bibliotek) lub masz zainstalowane. */
function myOwnedSet() {
  const set = new Set(state.games.map((g) => g.appid));
  for (const acc of myAccounts()) {
    for (const g of state.libraries[acc.steamid]?.games ?? []) set.add(g.appid);
  }
  return set;
}

function pickInstallSource() {
  if (!state.sources.length) return null;
  const chosen = state.sources.find((s) => s.id === state.settings.defaultInstallSource);
  if (chosen) return chosen;
  // Na Macu gry tylko na Windowsa (np. BeamNG) instalujemy w Steamie z CrossOver/Wine.
  if (state.platform === 'macos') return state.sources.find((s) => s.kind !== 'native') ?? state.sources[0];
  return state.sources[0];
}

function playtimeOf(appid) {
  return ownedEntry(appid)?.playtimeMinutes ?? 0;
}

function sortGames(list, { lastPlayed, size }) {
  const by = state.settings.sort;
  const name = (g) => g.name.toLowerCase();
  return [...list].sort((a, b) => {
    let d = 0;
    if (by === 'recent') d = lastPlayed(b) - lastPlayed(a);
    else if (by === 'playtime') d = playtimeOf(b.appid) - playtimeOf(a.appid);
    else if (by === 'size') d = size(b) - size(a);
    return d || name(a).localeCompare(name(b), LANG);
  });
}

/* ---------------- Uruchomione gry (jak „Running” w Steamie) ---------------- */

function gameStatus(appid) {
  if (state.running.has(appid)) return 'running';
  if (state.launching.has(appid)) return 'launching';
  return 'idle';
}

/** Przycisk: Graj / Uruchamianie… / Zatrzymaj. */
function playButton(g, cls = 'play') {
  switch (gameStatus(g.appid)) {
    case 'running': return `<button class="${cls} stop" data-stop="${g.appid}">${t('stop')}</button>`;
    case 'launching': return `<button class="${cls} wait" disabled>${t('launching')}</button>`;
    default: return `<button class="${cls}" data-play="${g.appid}" data-src="${esc(g.sourceId)}">${t('play')}</button>`;
  }
}

let polling = false;
async function pollRunning() {
  if (polling) return;
  polling = true;
  try {
    const ids = new Set(await invoke('running_games'));
    const now = Date.now();
    let changed = ids.size !== state.running.size || [...ids].some((id) => !state.running.has(id));
    for (const [appid, at] of state.launching) {
      if (ids.has(appid) || now - at > LAUNCH_TIMEOUT_MS) { state.launching.delete(appid); changed = true; }
    }
    state.running = ids;
    if (changed) {
      if (state.view.type === 'game') refreshGameActions(); else render();
    }
  } catch { /* lista procesów chwilowo niedostępna */ } finally {
    polling = false;
  }
}

/* ---------------- Render ---------------- */

function render() {
  renderSidebar();
  const isGame = state.view.type === 'game';
  $('#game-page').hidden = !isGame;
  for (const id of ['#grid', '#grid-title']) $(id).hidden = isGame;
  if (isGame) {
    $('#featured').hidden = true;
    $('#profile-head').hidden = true;
    $('#empty').hidden = true;
    renderGame();
  } else if (state.view.type === 'installed') {
    $('#profile-head').hidden = true;
    renderFeatured();
    renderInstalledGrid();
  } else {
    $('#featured').hidden = true;
    renderLibrary();
  }
}

function listView() {
  return state.view.type === 'game' ? state.view.back : state.view;
}

function isActive(type, id) {
  const v = listView();
  if (type === 'installed') return v.type === 'installed' && v.source === id;
  return v.type === 'library' && v.steamid === id;
}

function renderSidebar() {
  $('#count-all').textContent = state.games.length;
  document.querySelector('.nav-item[data-filter="all"]').classList.toggle('active', isActive('installed', 'all'));

  $('#account-list').innerHTML = myAccounts().map((a) => {
    const lib = state.libraries[a.steamid];
    const n = lib?.games ? lib.games.length : '';
    const name = esc(a.persona || a.accountName);
    return `<button class="nav-item ${isActive('library', a.steamid) ? 'active' : ''}" data-lib="${esc(a.steamid)}" title="${t('nav.fullLibraryTitle', { name })}">
      <span class="who"><span>${t('nav.fullLibrary', { name })}</span></span><span class="count">${n}</span>
    </button>`;
  }).join('');

  $('#friend-list').innerHTML = state.settings.friends.map((f) => {
    const lib = state.libraries[f.steamid];
    const n = lib?.games ? lib.games.length : '';
    return `<div class="friend-row">
      <button class="nav-item ${isActive('library', f.steamid) ? 'active' : ''}" data-lib="${esc(f.steamid)}">
        <span class="who">${f.avatar ? `<img class="avatar" src="${esc(f.avatar)}" alt="">` : ''}<span>${esc(f.name)}</span></span>
        <span class="count">${n}</span>
      </button>
      <button class="friend-rm" data-rmfriend="${esc(f.steamid)}" title="${t('nav.removeProfile')}">✕</button>
    </div>`;
  }).join('');

  $('#source-list').innerHTML = state.sources.length
    ? state.sources.map((s) => {
      const n = state.games.filter((g) => g.sourceId === s.id).length;
      return `<div class="source-row">
        <button class="nav-item ${isActive('installed', s.id) ? 'active' : ''}" data-filter="${esc(s.id)}" title="${esc(s.steamRoot)}">
          <span>${esc(s.label)}</span><span class="count">${n}</span>
        </button>
        <button class="source-steam" data-steam="${esc(s.id)}" title="${t('nav.startSteam')}">Steam</button>
      </div>`;
    }).join('')
    : `<div class="hint" style="padding:4px 10px">${t('nav.noSteam')}</div>`;

  const acc = state.settings.account;
  $('#user-name').textContent = acc?.name ?? '';
  const av = $('#user-avatar');
  av.hidden = !acc?.avatar;
  if (acc?.avatar) av.src = acc.avatar;
}

function gfxLabel(gfx) {
  return { dx11: 'DirectX 11', vk: 'Vulkan' }[gfx] || t('gfx.default');
}

function renderFeatured() {
  const el = $('#featured');
  const src = state.view.source;
  const g = state.games.find((x) => x.appid === BEAMNG && (src === 'all' || x.sourceId === src));
  if (!g || state.query) { el.hidden = true; return; }
  el.hidden = false;
  el.style.backgroundImage = `url("${artCandidates(g.appid, 'hero')[0]}")`;
  const status = gameStatus(g.appid);
  el.innerHTML = `<div class="featured-inner">
      ${imgHtml(g.appid, 'logo', { cls: 'featured-logo', alt: g.name, title: g.name })}
      <div class="featured-meta">
        ${status === 'running' ? `<span class="chip"><span class="running-dot"></span>${t('running')}</span>` : ''}
        <span class="chip">${esc(g.sourceLabel)}</span>
        <span class="chip">${esc(gfxLabel(state.settings.beamngGfx))}</span>
        ${g.sizeOnDisk ? `<span class="chip">${fmtSize(g.sizeOnDisk)}</span>` : ''}
      </div>
      <div class="featured-actions">
        ${playButton(g, 'btn primary big')}
        <button class="btn big" data-game="${g.appid}">${t('optionsMods')}</button>
      </div>
    </div>`;
}

function coverHtml(appid, name, { badge = '', badgeOk = false, action = '' } = {}) {
  return `<div class="cover">
      <div class="fallback">${esc(initials(name))}</div>
      ${imgHtml(appid, 'cover')}
      ${badge ? `<span class="badge ${badgeOk ? 'ok' : ''}">${badge}</span>` : ''}
      ${action}
    </div>`;
}

function setEmpty(html) {
  const empty = $('#empty');
  empty.hidden = !html;
  empty.innerHTML = html || '';
}

function matchesQuery(name) {
  const q = state.query.trim().toLowerCase();
  return !q || name.toLowerCase().includes(q);
}

function runningBadge(appid) {
  return gameStatus(appid) === 'running' ? `<span class="running-dot"></span>${t('running')}` : '';
}

function renderInstalledGrid() {
  const src = state.view.source;
  const games = sortGames(
    state.games.filter((g) => (src === 'all' || g.sourceId === src) && matchesQuery(g.name)),
    { lastPlayed: (g) => g.lastPlayed, size: (g) => g.sizeOnDisk },
  );
  $('#grid-title').hidden = games.length === 0;
  $('#grid-title').textContent = t('installed');

  $('#grid').innerHTML = games.map((g) => `
    <article class="card ${gameStatus(g.appid)}" data-game="${g.appid}">
      ${coverHtml(g.appid, g.name, { badge: runningBadge(g.appid), badgeOk: true, action: playButton(g) })}
      <div class="card-title" title="${esc(g.name)}">${esc(g.name)}</div>
      <div class="card-meta">${esc(g.sourceLabel)}${g.sizeOnDisk ? ' · ' + fmtSize(g.sizeOnDisk) : ''}</div>
    </article>`).join('');

  if (games.length) return setEmpty('');
  if (state.query) return setEmpty(`<h3>${t('empty.noResults', { q: esc(state.query) })}</h3>`);
  if (state.sources.length === 0) {
    return setEmpty(state.platform === 'macos'
      ? `<h3>${t('empty.noWinSteam.title')}</h3>${t('empty.noWinSteam.body')}`
      : t('empty.noSteam'));
  }
  setEmpty(`<h3>${t('empty.noGames.title')}</h3>
    <p>${myAccounts().length ? t('empty.noGames.withAccount') : t('empty.noGames.noAccount')}</p>`);
}

function renderLibrary() {
  const v = state.view;
  const lib = state.libraries[v.steamid] ?? { loading: true };
  const owned = v.mine ? null : myOwnedSet();

  const head = $('#profile-head');
  head.hidden = false;
  const all = lib.games ?? [];
  const installedCount = all.filter((g) => installedByAppid(g.appid)).length;
  const totalMin = all.reduce((s, g) => s + g.playtimeMinutes, 0);
  const shared = owned ? all.filter((g) => owned.has(g.appid)).length : 0;
  const seg = (value, label) => `<button data-libfilter="${value}" class="${state.libFilter === value ? 'on' : ''}">${label}</button>`;
  head.innerHTML = `
    ${v.avatar ? `<img src="${esc(v.avatar)}" alt="">` : ''}
    <div>
      <h1>${esc(v.name)}</h1>
      <div class="stats">
        ${lib.games ? `<span>${t('lib.games', { n: all.length })}</span><span>${t('lib.total', { time: fmtPlaytime(totalMin) })}</span>` : ''}
        ${lib.games && v.mine ? `<span>${t('lib.installedCount', { n: installedCount })}</span>` : ''}
        ${lib.games && !v.mine ? `<span>${t('lib.shared', { n: shared })}</span>` : ''}
      </div>
    </div>
    <div class="seg">
      ${seg('all', t('lib.all'))}
      ${seg('installed', v.mine ? t('lib.installed') : t('lib.common'))}
      ${seg('missing', v.mine ? t('lib.missing') : t('lib.notOwned'))}
    </div>`;

  const has = (g) => (v.mine ? !!installedByAppid(g.appid) : owned.has(g.appid));
  const games = sortGames(
    all.filter((g) => matchesQuery(g.name) && (state.libFilter === 'all' || (state.libFilter === 'installed') === has(g))),
    { lastPlayed: (g) => g.lastPlayed, size: (g) => installedByAppid(g.appid)?.sizeOnDisk ?? 0 },
  );

  $('#grid-title').hidden = true;
  $('#grid').innerHTML = games.map((g) => {
    const inst = installedByAppid(g.appid);
    let action;
    let badge = '';
    let badgeOk = false;
    if (inst) {
      action = playButton(inst);
      badge = runningBadge(g.appid) || t('installedBadge');
      badgeOk = true;
    } else if (v.mine || owned.has(g.appid)) {
      action = `<button class="play alt" data-install="${g.appid}">${t('game.download')}</button>`;
      if (!v.mine) badge = t('ownedBadge');
    } else {
      action = `<button class="play alt" data-store="${g.appid}">${t('store')}</button>`;
    }
    return `<article class="card ${inst ? gameStatus(g.appid) : 'dim'}" data-game="${g.appid}">
      ${coverHtml(g.appid, g.name, { badge, badgeOk, action })}
      <div class="card-title" title="${esc(g.name)}">${esc(g.name)}</div>
      <div class="card-meta">${fmtPlaytime(g.playtimeMinutes)}</div>
    </article>`;
  }).join('');

  if (lib.loading && !lib.games) return setEmpty(`<h3>${t('empty.loadingLibrary')}</h3>`);
  if (lib.error) {
    const noKey = !state.settings.steamApiKey;
    return setEmpty(`<h3>${noKey ? t('empty.needKey') : t('empty.libraryError')}</h3>
      <p>${esc(lib.error)}</p>
      ${noKey ? `${t('empty.keySteps')}<button class="btn primary" data-settings="account">${t('empty.openSettings')}</button>` : ''}`);
  }
  setEmpty(games.length ? '' : `<h3>${t('empty.noneInView')}</h3>`);
}

/* ---------------- Strona gry ---------------- */

function openGame(appid) {
  const back = state.view.type === 'game' ? state.view.back : state.view;
  state.view = { type: 'game', appid, back };
  render();
  $('.content').scrollTop = 0;
  ensureRemoteArt([appid]);
  loadDetails(appid);
}

function goBack() {
  if (state.view.type !== 'game') return;
  state.view = state.view.back;
  render();
}

async function loadDetails(appid) {
  if (state.details[appid]) return;
  try {
    state.details[appid] = await call('game_details', { appid }, { quiet: true });
  } catch (e) {
    state.details[appid] = { error: String(e) };
  }
  if (state.view.type === 'game' && state.view.appid === appid) renderGame();
}

function gameActionsHtml(appid) {
  const inst = installedByAppid(appid);
  if (inst) {
    return `${playButton(inst, 'btn primary big')}
      <button class="btn" data-folder="${appid}">${t('gameFolder')}</button>
      <button class="btn" data-url="${storeUrl(appid)}">${t('store')}</button>`;
  }
  const owned = ownedEntry(appid);
  const canInstall = myOwnedSet().has(appid) || owned?.mine;
  if (canInstall && state.sources.length) {
    const preferred = pickInstallSource();
    const opts = state.sources.map((s) => `<option value="${esc(s.id)}" ${s === preferred ? 'selected' : ''}>${esc(s.label)}</option>`).join('');
    return `<button class="btn primary big" data-install="${appid}" data-src-select="1">${t('game.download')}</button>
      <span class="hint">${t('game.downloadIn')}</span><select id="gp-src">${opts}</select>
      <button class="btn" data-url="${storeUrl(appid)}">${t('store')}</button>`;
  }
  return `<button class="btn primary big" data-url="${storeUrl(appid)}">${t('storePage')}</button>`;
}

function gameStatsHtml(appid) {
  const inst = installedByAppid(appid);
  const owned = ownedEntry(appid);
  const stat = (k, v) => `<div class="gp-stat"><div class="k">${k}</div><div class="v">${v}</div></div>`;
  const status = gameStatus(appid) === 'running'
    ? `<span class="running-dot"></span>${t('running')}`
    : inst ? `${t('game.installedIn')} ${esc(inst.sourceLabel)}` : t('game.notInstalled');
  return [
    stat('Status', status),
    owned ? stat(t('game.playtime'), fmtPlaytime(owned.playtimeMinutes)) : '',
    stat(t('game.lastPlayed'), fmtDate(inst?.lastPlayed || owned?.lastPlayed)),
    inst?.sizeOnDisk ? stat(t('game.size'), fmtSize(inst.sizeOnDisk)) : '',
  ].join('');
}

/** Odświeża tylko przyciski i statystyki (np. po uruchomieniu/zatrzymaniu gry). */
function refreshGameActions() {
  if (state.view.type !== 'game') return;
  const { appid } = state.view;
  const a = $('#gp-actions');
  const s = $('#gp-stats');
  if (a) a.innerHTML = gameActionsHtml(appid);
  if (s) s.innerHTML = gameStatsHtml(appid);
}

function renderGame() {
  const { appid } = state.view;
  const inst = installedByAppid(appid);
  const owned = ownedEntry(appid);
  const d = state.details[appid];
  const name = inst?.name || owned?.name || (d && !d.error && d.name) || `App ${appid}`;

  let details;
  if (!d) {
    details = `<p class="hint">${t('game.loadingDetails')}</p>`;
  } else if (d.error) {
    details = `<p class="hint">${esc(d.error)}</p>`;
  } else {
    const row = (k, v) => (v ? `<dt>${k}</dt><dd>${v}</dd>` : '');
    details = `
      <div class="gp-cols">
        <div>
          ${d.shortDescription ? `<p class="gp-short">${esc(d.shortDescription)}</p>` : ''}
          <div id="d-extra"></div>
          ${d.about ? `<div class="gp-section"><h3>${t('game.about')}</h3>
            <div class="gp-about" id="gp-about">${esc(d.about)}</div>
            <button class="gp-more" id="gp-more">${t('game.showMore')}</button></div>` : ''}
          ${d.screenshots.length ? `<div class="gp-section"><h3>${t('game.screenshots')}</h3>
            <div class="gp-shots">${d.screenshots.map((s) => `<img src="${esc(s.thumb)}" data-full="${esc(s.full)}" alt="" loading="lazy">`).join('')}</div></div>` : ''}
          ${d.requirementsMin || d.requirementsRec ? `<div class="gp-section"><h3>${t('game.requirements')}</h3>
            <div class="gp-req">
              ${d.requirementsMin ? `<div><b>${t('game.reqMin')}</b><pre>${esc(d.requirementsMin.replace(/^(Minimum|Minimalne):?\s*/i, ''))}</pre></div>` : ''}
              ${d.requirementsRec ? `<div><b>${t('game.reqRec')}</b><pre>${esc(d.requirementsRec.replace(/^(Recommended|Zalecane):?\s*/i, ''))}</pre></div>` : ''}
            </div></div>` : ''}
        </div>
        <aside>
          <div class="panel">
            <h3>${t('game.info')}</h3>
            <dl class="gp-info">
              ${row(t('game.developer'), esc(d.developers.join(', ')))}
              ${row(t('game.publisher'), esc(d.publishers.join(', ')))}
              ${row(t('game.released'), esc(d.releaseDate))}
              ${row(t('game.genres'), esc(d.genres.join(', ')))}
              ${row(t('game.platforms'), esc(d.platforms.join(', ')))}
              ${row(t('game.metacritic'), d.metacritic ? String(d.metacritic) : '')}
              ${row(t('game.price'), d.isFree ? t('game.free') : esc(d.price))}
              ${d.website ? row(t('game.website'), `<a href="#" data-url="${esc(d.website)}">${esc(d.website.replace(/^https?:\/\//, '').replace(/\/$/, ''))}</a>`) : ''}
            </dl>
          </div>
        </aside>
      </div>`;
  }

  $('#game-page').innerHTML = `
    <div class="gp-hero">
      ${imgHtml(appid, 'hero', { cls: 'gp-hero-img' })}
      <button class="btn gp-back" data-back="1">${t('game.back')}</button>
      ${imgHtml(appid, 'logo', { cls: 'gp-logo', alt: name, title: name })}
    </div>
    <div class="gp-main">
      <div class="gp-cover">${imgHtml(appid, 'cover', { alt: name })}</div>
      <div>
        <div class="gp-actions" id="gp-actions">${gameActionsHtml(appid)}</div>
        <div class="gp-stats" id="gp-stats">${gameStatsHtml(appid)}</div>
        ${details}
      </div>
    </div>`;

  const more = $('#gp-more');
  if (more) {
    more.onclick = () => {
      const open = $('#gp-about').classList.toggle('open');
      more.textContent = open ? t('game.showLess') : t('game.showMore');
    };
  }
  if (inst && appid === BEAMNG && $('#d-extra')) renderBeamPanel(inst);
}

/* ---------------- Akcje ---------------- */

async function play(appid, sourceId) {
  const g = state.games.find((x) => x.appid === appid && (!sourceId || x.sourceId === sourceId)) ?? installedByAppid(appid);
  if (!g || gameStatus(appid) !== 'idle') return;
  state.launching.set(appid, Date.now());
  if (state.view.type === 'game') refreshGameActions(); else render();
  toast(t('toast.launching', { name: g.name }));
  try {
    await call('launch_game', { sourceId: g.sourceId, appid });
    const after = state.settings.afterLaunch;
    if (after !== 'none') {
      setTimeout(() => {
        const win = window.__TAURI__.window.getCurrentWindow();
        if (after === 'minimize') win.minimize(); else win.close();
      }, 1500);
    }
  } catch {
    state.launching.delete(appid);
    if (state.view.type === 'game') refreshGameActions(); else render();
  }
}

async function stop(appid) {
  const name = installedByAppid(appid)?.name ?? `App ${appid}`;
  if (state.settings.confirmStop && !confirm(t('confirm.stop', { name }))) return;
  toast(t('toast.stopping', { name }));
  try {
    await call('stop_game', { appid });
    toast(t('toast.stopped', { name }));
  } catch { /* błąd pokazany w toaście */ }
  pollRunning();
}

async function install(appid, sourceId) {
  const src = sourceId ? state.sources.find((s) => s.id === sourceId) : pickInstallSource();
  if (!src) { toast(t('toast.noInstallSource'), 'error'); return; }
  toast(t('toast.installing', { source: src.label }));
  await call('install_game', { sourceId: src.id, appid });
}

async function saveSettings(patch) {
  const next = { ...state.settings, ...patch };
  await call('save_settings', { settings: next });
  state.settings = next;
  document.body.dataset.cover = next.coverSize;
}

function openLibrary(steamid) {
  const acc = myAccounts().find((a) => a.steamid === steamid);
  const fr = state.settings.friends.find((f) => f.steamid === steamid);
  state.view = acc
    ? { type: 'library', steamid, mine: true, name: acc.persona || acc.accountName, avatar: acc.avatar || '' }
    : { type: 'library', steamid, mine: false, name: fr?.name ?? steamid, avatar: fr?.avatar ?? '' };
  state.libFilter = 'all';
  loadLibrary(steamid);
  // do porównania „wspólnych gier” potrzebujemy też własnej biblioteki
  const mine = myAccounts()[0];
  if (!acc && mine && state.settings.steamApiKey) loadLibrary(mine.steamid);
  render();
  $('.content').scrollTop = 0;
}

async function renderBeamPanel(g) {
  const extra = $('#d-extra');
  const s = state.settings;
  extra.innerHTML = `
    <div class="panel">
      <h3>${t('beam.title')}</h3>
      <div class="field">
        <label for="b-gfx">${t('beam.renderer')}</label>
        <select id="b-gfx">
          <option value="">${t('beam.rendererDefault')}</option>
          <option value="dx11">DirectX 11</option>
          <option value="vk">Vulkan</option>
        </select>
      </div>
      <div class="field">
        <label for="b-args">${t('beam.args')}</label>
        <input id="b-args" placeholder="${t('beam.argsPh')}" value="${esc(s.beamngExtraArgs)}">
      </div>
      <div class="hint">${t('beam.autosave')}</div>
    </div>
    <div class="panel" id="b-user"><div class="hint">${t('beam.searching')}</div></div>`;

  const gfx = $('#b-gfx');
  gfx.value = s.beamngGfx || '';
  gfx.onchange = async () => { await saveSettings({ beamngGfx: gfx.value }); toast(t('toast.gfxSaved')); };
  const args = $('#b-args');
  args.onchange = async () => { await saveSettings({ beamngExtraArgs: args.value.trim() }); toast(t('toast.argsSaved')); };

  let info;
  try {
    info = await call('beamng_info', { sourceId: g.sourceId });
  } catch { return; }
  const box = $('#b-user');
  if (!box) return;
  if (!info.userFolder) {
    box.innerHTML = `<h3>${t('beam.modsCache')}</h3><div class="hint">${t('beam.noUserFolder')}</div>`;
    return;
  }
  const modsHtml = info.mods.length
    ? `<div class="mods">${info.mods.map((m) => `
        <div class="mod"><span>${esc(m.name)}${m.repo ? '<span class="tag">repo</span>' : ''}</span>
        <span class="sz">${fmtSize(m.size)}</span></div>`).join('')}</div>`
    : `<div class="hint" style="margin:8px 0 10px">${t('beam.noMods')}</div>`;

  box.innerHTML = `
    <h3>${t('beam.mods', { n: info.mods.length })}</h3>
    <div class="path">${esc(info.modsDir)}</div>
    ${modsHtml}
    <div class="row">
      <button class="btn" id="b-mods">${t('beam.openMods')}</button>
      <button class="btn" id="b-uf">${t('beam.userFolder')}</button>
    </div>
    <h3 style="margin-top:18px">${t('beam.cache')}</h3>
    <div class="hint" style="margin-bottom:10px">${t('beam.cacheHint', { size: fmtSize(info.tempSize) || t('size.empty') })}</div>
    <button class="btn danger" id="b-clear" ${info.tempSize ? '' : 'disabled'}>${t('beam.clear')}</button>`;

  $('#b-mods').onclick = () => call('open_path', { path: info.modsDir });
  $('#b-uf').onclick = () => call('open_path', { path: info.userFolder });
  $('#b-clear').onclick = async () => {
    if (!confirm(t('beam.clearConfirm', { size: fmtSize(info.tempSize) }))) return;
    const freed = await call('beamng_clear_cache', { sourceId: g.sourceId });
    toast(t('toast.cacheCleared', { size: fmtSize(freed) || '0 B' }));
    renderBeamPanel(g);
  };
}

/* ---------------- Aktualizacje (OTA) ---------------- */

let pendingUpdate = null;

async function checkForUpdates({ manual = false } = {}) {
  const status = $('#update-status');
  if (manual) status.textContent = t('upd.checking');
  try {
    const update = await window.__TAURI__.updater.check();
    if (update) {
      pendingUpdate = update;
      $('#update-text').textContent = t('upd.available', { v: update.version });
      $('#update-bar').hidden = false;
      if (manual) status.textContent = t('upd.available', { v: update.version });
    } else if (manual) {
      status.textContent = t('upd.none');
    }
  } catch (e) {
    if (manual) status.textContent = t('upd.error', { e: String(e) });
  }
}

async function installUpdate() {
  if (!pendingUpdate) return;
  const text = $('#update-text');
  const btn = $('#update-install');
  btn.disabled = true;
  $('#update-later').disabled = true;
  let total = 0;
  let got = 0;
  try {
    await pendingUpdate.downloadAndInstall((ev) => {
      if (ev.event === 'Started') total = ev.data.contentLength || 0;
      if (ev.event === 'Progress') {
        got += ev.data.chunkLength;
        text.textContent = t('upd.downloading', { p: total ? `${Math.round((got / total) * 100)}%` : fmtSize(got) });
      }
      if (ev.event === 'Finished') text.textContent = t('upd.installing');
    });
    await window.__TAURI__.process.relaunch();
  } catch (e) {
    text.textContent = t('upd.error', { e: String(e) });
    btn.disabled = false;
    $('#update-later').disabled = false;
  }
}

/* ---------------- Ustawienia ---------------- */

let draftPrefixes = [];
let autostartWas = false;

function renderPrefixes() {
  $('#prefix-list').innerHTML = draftPrefixes.map((p, i) => `
    <div class="prefix-item">
      <div><b>${esc(p.name || 'Wine')}</b><br>${esc(p.prefix)}<br><span class="hint">${esc(p.wineBin)}</span></div>
      <button type="button" class="btn ghost danger" data-rm="${i}">${t('set.remove')}</button>
    </div>`).join('') || `<div class="hint">${t('set.noPrefixes')}</div>`;
}

function showTab(tab) {
  $$('.settings-tabs [data-tab]').forEach((b) => b.classList.toggle('on', b.dataset.tab === tab));
  $$('.tab-pane').forEach((p) => { p.hidden = p.dataset.pane !== tab; });
}

async function openSettings(tab = 'general') {
  const s = state.settings;
  $('#set-lang').value = s.language || '';
  $('#set-after').value = s.afterLaunch;
  $('#set-confirmstop').checked = s.confirmStop;
  $('#set-apikey').value = s.steamApiKey;
  $('#set-view').value = s.defaultView;
  $('#set-sort').value = s.sort;
  $('#set-cover').value = s.coverSize;
  $('#set-native').checked = s.scanNative;
  $('#set-bottles').checked = s.scanBottles;
  $('#set-gfx').value = s.beamngGfx || '';
  $('#set-beamargs').value = s.beamngExtraArgs;
  $('#set-autoupdate').checked = s.autoUpdateCheck;
  $('#update-status').textContent = '';
  $('#set-installsrc').innerHTML = `<option value="">${t('set.installAuto')}</option>`
    + state.sources.map((src) => `<option value="${esc(src.id)}">${esc(src.label)}</option>`).join('');
  $('#set-installsrc').value = s.defaultInstallSource || '';

  const acc = s.account;
  $('#acc-name').textContent = acc?.name ?? '';
  $('#acc-id').textContent = acc ? `SteamID ${acc.steamid}` : '';
  $('#acc-avatar').hidden = !acc?.avatar;
  if (acc?.avatar) $('#acc-avatar').src = acc.avatar;

  draftPrefixes = s.winePrefixes.map((p) => ({ ...p }));
  renderPrefixes();
  try { autostartWas = await window.__TAURI__.autostart.isEnabled(); } catch { autostartWas = false; }
  $('#set-autostart').checked = autostartWas;
  showTab(tab);
  $('#settings').showModal();
}

async function saveSettingsDialog() {
  const s = state.settings;
  const keyChanged = $('#set-apikey').value.trim() !== s.steamApiKey;
  const langChanged = $('#set-lang').value !== (s.language || '');
  await saveSettings({
    language: $('#set-lang').value,
    afterLaunch: $('#set-after').value,
    confirmStop: $('#set-confirmstop').checked,
    steamApiKey: $('#set-apikey').value.trim(),
    defaultView: $('#set-view').value,
    sort: $('#set-sort').value,
    coverSize: $('#set-cover').value,
    defaultInstallSource: $('#set-installsrc').value,
    scanNative: $('#set-native').checked,
    scanBottles: $('#set-bottles').checked,
    beamngGfx: $('#set-gfx').value,
    beamngExtraArgs: $('#set-beamargs').value.trim(),
    autoUpdateCheck: $('#set-autoupdate').checked,
    winePrefixes: draftPrefixes,
  });
  const autostart = $('#set-autostart').checked;
  if (autostart !== autostartWas) {
    try {
      if (autostart) await window.__TAURI__.autostart.enable(); else await window.__TAURI__.autostart.disable();
    } catch (e) { toast(String(e), 'error'); }
  }
  if (keyChanged) state.libraries = {};
  if (langChanged) { await applyLanguage(); state.details = {}; }
  toast(t('toast.settingsSaved'));
  refresh();
}

async function applyLanguage() {
  LANG = resolveLanguage(state.settings.language);
  await invoke('set_language', { lang: LANG });
  applyStaticTranslations();
  const v = await window.__TAURI__.app.getVersion().catch(() => '');
  $$('.app-version').forEach((el) => { el.textContent = v ? t('set.version', { v }) : ''; });
}

async function signOut() {
  if (!confirm(t('account.confirmSignOut'))) return;
  await saveSettings({ account: null });
  location.reload();
}

async function resetSettings() {
  if (!confirm(t('set.resetConfirm'))) return;
  await saveSettings({ ...DEFAULTS });
  $('#settings').close();
  await applyLanguage();
  toast(t('set.resetDone'));
  refresh();
}

async function addFriend() {
  const input = $('#friend-input').value.trim();
  if (!input) return;
  const btn = $('#friend-ok');
  btn.disabled = true;
  btn.textContent = t('friend.searching');
  try {
    const p = await call('resolve_profile', { input });
    if (myAccounts().some((a) => a.steamid === p.steamid)) {
      toast(t('toast.ownAccount'));
    } else if (!state.settings.friends.some((f) => f.steamid === p.steamid)) {
      await saveSettings({ friends: [...state.settings.friends, { steamid: p.steamid, name: p.name, avatar: p.avatar }] });
    }
    $('#add-friend').close();
    $('#friend-input').value = '';
    openLibrary(p.steamid);
  } catch { /* błąd pokazany w toaście */ } finally {
    btn.disabled = false;
    btn.textContent = t('set.add');
  }
}

/* ---------------- Logowanie ---------------- */

function requireLogin() {
  return new Promise((resolve) => {
    $('#login').hidden = false;
    const btn = $('#login-btn');
    const status = $('#login-status');
    btn.onclick = async () => {
      btn.disabled = true;
      status.textContent = t('login.waiting');
      try {
        const acc = await invoke('steam_login');
        state.settings.account = acc;
        $('#login').hidden = true;
        toast(t('login.welcome', { name: acc.name }));
        resolve();
      } catch (e) {
        status.textContent = String(e);
        btn.querySelector('span').textContent = t('login.retry');
      } finally {
        btn.disabled = false;
      }
    };
  });
}

/* ---------------- Zdarzenia ---------------- */

function bind() {
  document.addEventListener('click', (e) => {
    const el = e.target.closest('[data-play],[data-stop],[data-install],[data-store],[data-url],[data-folder],[data-back],[data-game],[data-filter],[data-lib],[data-libfilter],[data-steam],[data-rm],[data-rmfriend],[data-settings],[data-tab],.gp-shots img');
    if (!el) return;
    const d = el.dataset;
    if (d.play) { e.stopPropagation(); play(Number(d.play), d.src); return; }
    if (d.stop) { e.stopPropagation(); stop(Number(d.stop)); return; }
    if (d.install) {
      e.stopPropagation();
      install(Number(d.install), d.srcSelect ? $('#gp-src')?.value : d.src);
      return;
    }
    if (d.store) { e.stopPropagation(); call('open_url', { url: storeUrl(d.store) }); return; }
    if (d.url) { e.preventDefault(); e.stopPropagation(); call('open_url', { url: d.url }); return; }
    if (d.folder) { const g = installedByAppid(Number(d.folder)); if (g) call('open_path', { path: g.installDir }); return; }
    if (d.back) { goBack(); return; }
    if (d.full) { const lb = $('#lightbox'); lb.querySelector('img').src = d.full; lb.hidden = false; return; }
    if (d.game) { openGame(Number(d.game)); return; }
    if (d.filter) { state.view = { type: 'installed', source: d.filter }; render(); return; }
    if (d.lib) { openLibrary(d.lib); return; }
    if (d.libfilter) { state.libFilter = d.libfilter; render(); return; }
    if (d.steam) { toast(t('toast.startingSteam')); call('start_steam', { sourceId: d.steam }); return; }
    if (d.tab) { showTab(d.tab); return; }
    if (d.settings) { openSettings(d.settings); return; }
    if (d.rmfriend) {
      saveSettings({ friends: state.settings.friends.filter((f) => f.steamid !== d.rmfriend) });
      if (listView().steamid === d.rmfriend) state.view = { type: 'installed', source: 'all' };
      render();
      return;
    }
    if (d.rm) { draftPrefixes.splice(Number(d.rm), 1); renderPrefixes(); }
  });

  document.addEventListener('error', onImgError, true);
  $('#lightbox').onclick = () => { $('#lightbox').hidden = true; };

  $('#search').addEventListener('input', (e) => {
    state.query = e.target.value;
    if (state.view.type === 'game') state.view = state.view.back;
    render();
  });
  $('#btn-refresh').onclick = refresh;
  $('#btn-add-friend').onclick = () => {
    if (!state.settings.steamApiKey) { toast(t('toast.needKey'), 'error'); openSettings('account'); return; }
    $('#add-friend').showModal();
    $('#friend-input').focus();
  };
  $('#friend-ok').onclick = addFriend;
  $('#friend-input').addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); addFriend(); } });
  document.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape') return;
    if (!$('#lightbox').hidden) { $('#lightbox').hidden = true; return; }
    if (!document.querySelector('dialog[open]')) goBack();
  });

  $('#btn-check-updates').onclick = () => checkForUpdates({ manual: true });
  $('#update-install').onclick = installUpdate;
  $('#update-later').onclick = () => { $('#update-bar').hidden = true; };
  $('#btn-signout').onclick = signOut;
  $('#btn-reset').onclick = resetSettings;

  $('#pf-add').onclick = () => {
    const name = $('#pf-name').value.trim();
    const prefix = $('#pf-prefix').value.trim();
    const wineBin = $('#pf-wine').value.trim();
    if (!prefix || !wineBin) { toast(t('toast.prefixMissing'), 'error'); return; }
    draftPrefixes.push({ name, prefix, wineBin });
    $('#pf-name').value = $('#pf-prefix').value = $('#pf-wine').value = '';
    renderPrefixes();
  };

  $('#settings').addEventListener('close', () => {
    if ($('#settings').returnValue === 'save') saveSettingsDialog();
  });
}

async function init() {
  state.platform = await invoke('platform');
  document.body.dataset.platform = state.platform;
  state.settings = await invoke('get_settings');
  document.body.dataset.cover = state.settings.coverSize;
  loadRemoteArtCache();
  await applyLanguage();
  if (!state.settings.account) await requireLogin();
  bind();
  await refresh();
  if (state.settings.defaultView === 'library' && myAccounts()[0]) openLibrary(myAccounts()[0].steamid);
  setInterval(pollRunning, 2500);
  if (state.settings.autoUpdateCheck) checkForUpdates();
}

init();
