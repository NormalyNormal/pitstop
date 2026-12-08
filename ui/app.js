const { invoke } = window.__TAURI__.core;

const BEAMNG = 284160;
const LAUNCH_TIMEOUT_MS = 90_000;
const state = {
  platform: '',
  settings: null,
  sources: [],
  games: [],             // zainstalowane gry (ze wszystkich instalacji Steama)
  accounts: [],          // konta zalogowane na tym komputerze
  libraries: {},         // steamid -> { games, error, loading }
  view: { type: 'installed', source: 'all' },
  libFilter: 'all',      // all | installed | missing
  query: '',
  running: new Set(),    // appid uruchomionych gier
  launching: new Map(),  // appid -> czas kliknięcia „Graj”
  drawer: null,          // { kind: 'installed', game } | { kind: 'library', appid }
};

const $ = (sel) => document.querySelector(sel);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const cdn = (id, file) => `https://cdn.cloudflare.steamstatic.com/steam/apps/${id}/${file}`;
const key = (g) => `${g.sourceId}|${g.appid}`;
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

/* ---------------- Dane ---------------- */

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
    if (state.view.type === 'installed' && state.view.source !== 'all' && !sources.some((s) => s.id === state.view.source)) {
      state.view = { type: 'installed', source: 'all' };
    }
  } finally {
    grid.classList.remove('loading');
  }
  if (state.view.type === 'library') loadLibrary(state.view.steamid, true);
  render();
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
  } catch (e) {
    state.libraries[steamid] = { loading: false, games: null, error: String(e) };
  }
  render();
}

function installedByAppid(appid) {
  return state.games.find((g) => g.appid === appid);
}

/** Gry, które posiadasz na swoich kontach (z wczytanych bibliotek) lub masz zainstalowane. */
function myOwnedSet() {
  const set = new Set(state.games.map((g) => g.appid));
  for (const acc of state.accounts) {
    for (const g of state.libraries[acc.steamid]?.games ?? []) set.add(g.appid);
  }
  return set;
}

function pickInstallSource() {
  if (!state.sources.length) return null;
  // Na Macu gry tylko na Windowsa (np. BeamNG) instalujemy w Steamie z CrossOver/Wine.
  if (state.platform === 'macos') return state.sources.find((s) => s.kind !== 'native') ?? state.sources[0];
  return state.sources[0];
}

/* ---------------- Uruchomione gry (jak „Running” w Steamie) ---------------- */

function gameStatus(appid) {
  if (state.running.has(appid)) return 'running';
  if (state.launching.has(appid)) return 'launching';
  return 'idle';
}

/** Przycisk na okładce: Graj / Uruchamianie… / Zatrzymaj. */
function playButton(g, extraClass = 'play') {
  switch (gameStatus(g.appid)) {
    case 'running': return `<button class="${extraClass} stop" data-stop="${g.appid}">${t('stop')}</button>`;
    case 'launching': return `<button class="${extraClass} wait" disabled>${t('launching')}</button>`;
    default: return `<button class="${extraClass}" data-play="${esc(key(g))}">${t('play')}</button>`;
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
    if (changed) { render(); refreshDrawer(); }
  } catch { /* lista procesów chwilowo niedostępna */ } finally {
    polling = false;
  }
}

/* ---------------- Render ---------------- */

function render() {
  renderSidebar();
  if (state.view.type === 'installed') {
    $('#profile-head').hidden = true;
    renderFeatured();
    renderInstalledGrid();
  } else {
    $('#featured').hidden = true;
    renderLibrary();
  }
}

function isActive(type, id) {
  const v = state.view;
  if (type === 'installed') return v.type === 'installed' && v.source === id;
  return v.type === 'library' && v.steamid === id;
}

function renderSidebar() {
  $('#count-all').textContent = state.games.length;
  document.querySelector('.nav-item[data-filter="all"]').classList.toggle('active', isActive('installed', 'all'));

  $('#account-list').innerHTML = state.accounts.map((a) => {
    const lib = state.libraries[a.steamid];
    const n = lib?.games ? lib.games.length : '';
    const name = esc(a.persona || a.accountName);
    return `<button class="nav-item ${isActive('library', a.steamid) ? 'active' : ''}" data-lib="${esc(a.steamid)}" title="${t('nav.fullLibraryTitle', { name: esc(a.accountName) })}">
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
  el.style.backgroundImage = `url("${cdn(g.appid, 'library_hero.jpg')}")`;
  const status = gameStatus(g.appid);
  el.innerHTML = `<div class="featured-inner">
      <img class="featured-logo" src="${cdn(g.appid, 'logo.png')}" alt="${esc(g.name)}"
           onerror="this.replaceWith(Object.assign(document.createElement('h2'),{className:'featured-name',textContent:${esc(JSON.stringify(g.name))}}))">
      <div class="featured-meta">
        ${status === 'running' ? `<span class="chip"><span class="running-dot"></span>${t('running')}</span>` : ''}
        <span class="chip">${esc(g.sourceLabel)}</span>
        <span class="chip">${esc(gfxLabel(state.settings.beamngGfx))}</span>
        ${g.sizeOnDisk ? `<span class="chip">${fmtSize(g.sizeOnDisk)}</span>` : ''}
      </div>
      <div class="featured-actions">
        ${playButton(g, 'btn primary big')}
        <button class="btn big" data-open="${esc(key(g))}">${t('optionsMods')}</button>
      </div>
    </div>`;
}

function coverHtml(appid, name, { badge = '', badgeOk = false, action = '' } = {}) {
  return `<div class="cover">
      <div class="fallback">${esc(initials(name))}</div>
      <img loading="lazy" alt="" src="${cdn(appid, 'library_600x900.jpg')}" data-appid="${appid}">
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
  const games = state.games.filter((g) => (src === 'all' || g.sourceId === src) && matchesQuery(g.name));
  $('#grid-title').hidden = games.length === 0;
  $('#grid-title').textContent = t('installed');

  $('#grid').innerHTML = games.map((g) => {
    const status = gameStatus(g.appid);
    return `
    <article class="card ${status}" data-open="${esc(key(g))}">
      ${coverHtml(g.appid, g.name, { badge: runningBadge(g.appid), badgeOk: true, action: playButton(g) })}
      <div class="card-title" title="${esc(g.name)}">${esc(g.name)}</div>
      <div class="card-meta">${esc(g.sourceLabel)}${g.sizeOnDisk ? ' · ' + fmtSize(g.sizeOnDisk) : ''}</div>
    </article>`;
  }).join('');

  if (games.length) return setEmpty('');
  if (state.query) return setEmpty(`<h3>${t('empty.noResults', { q: esc(state.query) })}</h3>`);
  if (state.sources.length === 0) {
    return setEmpty(state.platform === 'macos'
      ? `<h3>${t('empty.noWinSteam.title')}</h3>${t('empty.noWinSteam.body')}`
      : t('empty.noSteam'));
  }
  setEmpty(`<h3>${t('empty.noGames.title')}</h3>
    <p>${state.accounts.length ? t('empty.noGames.withAccount') : t('empty.noGames.noAccount')}</p>`);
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
  const games = all.filter((g) => matchesQuery(g.name)
    && (state.libFilter === 'all' || (state.libFilter === 'installed') === has(g)));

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
      action = `<button class="play alt" data-install="${g.appid}">${t('install')}</button>`;
      if (!v.mine) badge = t('ownedBadge');
    } else {
      action = `<button class="play alt" data-store="${g.appid}">${t('store')}</button>`;
    }
    const status = inst ? gameStatus(g.appid) : '';
    return `<article class="card ${inst ? status : 'dim'}" data-libgame="${g.appid}">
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
      ${noKey ? `${t('empty.keySteps')}<button class="btn primary" data-settings="1">${t('empty.openSettings')}</button>` : ''}`);
  }
  setEmpty(games.length ? '' : `<h3>${t('empty.noneInView')}</h3>`);
}

/* ---------------- Akcje ---------------- */

function findGame(k) {
  return state.games.find((g) => key(g) === k);
}

async function play(g) {
  if (gameStatus(g.appid) !== 'idle') return;
  state.launching.set(g.appid, Date.now());
  render();
  refreshDrawer();
  toast(t('toast.launching', { name: g.name }));
  try {
    await call('launch_game', { sourceId: g.sourceId, appid: g.appid });
  } catch {
    state.launching.delete(g.appid);
    render();
    refreshDrawer();
  }
}

async function stop(appid) {
  const g = installedByAppid(appid);
  const name = g?.name ?? `App ${appid}`;
  if (!confirm(t('confirm.stop', { name }))) return;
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
}

function openLibrary(steamid) {
  const acc = state.accounts.find((a) => a.steamid === steamid);
  const fr = state.settings.friends.find((f) => f.steamid === steamid);
  state.view = acc
    ? { type: 'library', steamid, mine: true, name: acc.persona || acc.accountName, avatar: '' }
    : { type: 'library', steamid, mine: false, name: fr?.name ?? steamid, avatar: fr?.avatar ?? '' };
  state.libFilter = 'all';
  loadLibrary(steamid);
  // do porównania „wspólnych gier” potrzebujemy też własnej biblioteki
  if (!acc && state.accounts[0] && state.settings.steamApiKey) loadLibrary(state.accounts[0].steamid);
  render();
  $('.content').scrollTop = 0;
}

/* ---------------- Panel gry ---------------- */

function showDrawer(html) {
  $('#drawer-body').innerHTML = html;
  $('#drawer').classList.add('open');
  $('#drawer').setAttribute('aria-hidden', 'false');
  $('#drawer-backdrop').hidden = false;
}

function heroHtml(appid) {
  return `<div class="drawer-hero" style="background-image:url('${cdn(appid, 'library_hero.jpg')}')"></div>`;
}

function drawerActionsHtml(g) {
  return `${gameStatus(g.appid) === 'running' ? `<div class="status-line"><span class="running-dot"></span>${t('running')}</div>` : ''}
    <div class="drawer-actions">
      ${playButton(g, 'btn primary big')}
      <button class="btn" data-folder="1">${t('gameFolder')}</button>
      <button class="btn" data-url="${storeUrl(g.appid)}">${t('store')}</button>
    </div>`;
}

function openDrawer(g) {
  state.drawer = { kind: 'installed', game: g };
  showDrawer(`${heroHtml(g.appid)}
    <div class="drawer-content">
      <h2>${esc(g.name)}</h2>
      <div class="sub">${esc(g.sourceLabel)}${g.sizeOnDisk ? ' · ' + fmtSize(g.sizeOnDisk) : ''} · ID ${g.appid}</div>
      <div id="d-actions">${drawerActionsHtml(g)}</div>
      <div id="d-extra"></div>
    </div>`);
  if (g.appid === BEAMNG) renderBeamPanel(g);
}

/** Odświeża przyciski w otwartym panelu po zmianie stanu gry. */
function refreshDrawer() {
  if (!$('#drawer').classList.contains('open') || state.drawer?.kind !== 'installed') return;
  const box = $('#d-actions');
  if (box) box.innerHTML = drawerActionsHtml(state.drawer.game);
}

function openLibraryGame(appid) {
  const inst = installedByAppid(appid);
  if (inst) return openDrawer(inst);
  const lib = state.libraries[state.view.steamid]?.games ?? [];
  const g = lib.find((x) => x.appid === appid);
  if (!g) return;
  state.drawer = { kind: 'library', appid };
  const canInstall = state.view.mine || myOwnedSet().has(appid);
  const preferred = pickInstallSource();
  const sources = state.sources.map((s) => `
    <button class="btn ${s === preferred ? 'primary' : ''}" data-install="${appid}" data-src="${esc(s.id)}">${t('installIn', { source: esc(s.label) })}</button>`).join('');
  const who = state.view.mine ? t('lib.yourPlaytime') : t('lib.theirPlaytime', { name: esc(state.view.name) });
  showDrawer(`${heroHtml(appid)}
    <div class="drawer-content">
      <h2>${esc(g.name)}</h2>
      <div class="sub">${who}: ${fmtPlaytime(g.playtimeMinutes)} · ID ${appid}</div>
      <div class="drawer-actions" style="flex-direction:column;align-items:stretch">
        ${canInstall ? (sources || `<div class="hint">${t('lib.noSource')}</div>`) : `<div class="hint">${t('lib.notOwnedHint')}</div>`}
        <button class="btn" data-url="${storeUrl(appid)}">${t('storePage')}</button>
      </div>
      ${canInstall && state.platform === 'macos' ? `<p class="hint">${t('lib.macHint')}</p>` : ''}
    </div>`);
}

function closeDrawer() {
  state.drawer = null;
  $('#drawer').classList.remove('open');
  $('#drawer').setAttribute('aria-hidden', 'true');
  $('#drawer-backdrop').hidden = true;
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
  gfx.onchange = async () => { await saveSettings({ beamngGfx: gfx.value }); renderFeatured(); toast(t('toast.gfxSaved')); };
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

function renderPrefixes() {
  $('#prefix-list').innerHTML = draftPrefixes.map((p, i) => `
    <div class="prefix-item">
      <div><b>${esc(p.name || 'Wine')}</b><br>${esc(p.prefix)}<br><span class="hint">${esc(p.wineBin)}</span></div>
      <button type="button" class="btn ghost danger" data-rm="${i}">${t('set.remove')}</button>
    </div>`).join('') || `<div class="hint">${t('set.noPrefixes')}</div>`;
}

function openSettings() {
  const s = state.settings;
  $('#set-lang').value = s.language || '';
  $('#set-apikey').value = s.steamApiKey;
  $('#set-native').checked = s.scanNative;
  $('#set-bottles').checked = s.scanBottles;
  $('#set-autoupdate').checked = s.autoUpdateCheck;
  $('#update-status').textContent = '';
  draftPrefixes = s.winePrefixes.map((p) => ({ ...p }));
  renderPrefixes();
  $('#settings').showModal();
}

async function applyLanguage() {
  LANG = resolveLanguage(state.settings.language);
  await invoke('set_language', { lang: LANG });
  applyStaticTranslations();
  const v = await window.__TAURI__.app.getVersion().catch(() => '');
  $('#app-version').textContent = v ? t('set.version', { v }) : '';
}

async function addFriend() {
  const input = $('#friend-input').value.trim();
  if (!input) return;
  const btn = $('#friend-ok');
  btn.disabled = true;
  btn.textContent = t('friend.searching');
  try {
    const p = await call('resolve_profile', { input });
    if (state.accounts.some((a) => a.steamid === p.steamid)) {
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

/* ---------------- Zdarzenia ---------------- */

function bind() {
  document.addEventListener('click', (e) => {
    const el = e.target.closest('[data-play],[data-stop],[data-install],[data-store],[data-url],[data-folder],[data-open],[data-libgame],[data-filter],[data-lib],[data-libfilter],[data-steam],[data-rm],[data-rmfriend],[data-settings]');
    if (!el) return;
    const d = el.dataset;
    if (d.play) { e.stopPropagation(); const g = findGame(d.play); if (g) play(g); return; }
    if (d.stop) { e.stopPropagation(); stop(Number(d.stop)); return; }
    if (d.install) { e.stopPropagation(); install(Number(d.install), d.src); return; }
    if (d.store) { e.stopPropagation(); call('open_url', { url: storeUrl(d.store) }); return; }
    if (d.url) { e.preventDefault(); call('open_url', { url: d.url }); return; }
    if (d.folder) { const g = state.drawer?.game; if (g) call('open_path', { path: g.installDir }); return; }
    if (d.open) { const g = findGame(d.open); if (g) openDrawer(g); return; }
    if (d.libgame) { openLibraryGame(Number(d.libgame)); return; }
    if (d.filter) { state.view = { type: 'installed', source: d.filter }; render(); return; }
    if (d.lib) { openLibrary(d.lib); return; }
    if (d.libfilter) { state.libFilter = d.libfilter; render(); return; }
    if (d.steam) { toast(t('toast.startingSteam')); call('start_steam', { sourceId: d.steam }); return; }
    if (d.settings) { openSettings(); return; }
    if (d.rmfriend) {
      saveSettings({ friends: state.settings.friends.filter((f) => f.steamid !== d.rmfriend) });
      if (state.view.steamid === d.rmfriend) state.view = { type: 'installed', source: 'all' };
      render();
      return;
    }
    if (d.rm) { draftPrefixes.splice(Number(d.rm), 1); renderPrefixes(); }
  });

  // Okładki: library_600x900 -> header.jpg -> inicjały
  $('#grid').addEventListener('error', (e) => {
    const img = e.target;
    if (img.tagName !== 'IMG') return;
    if (!img.dataset.retried) {
      img.dataset.retried = '1';
      img.classList.add('wide');
      img.src = cdn(img.dataset.appid, 'header.jpg');
    } else {
      img.remove();
    }
  }, true);

  $('#search').addEventListener('input', (e) => { state.query = e.target.value; render(); });
  $('#btn-refresh').onclick = refresh;
  $('#btn-settings').onclick = openSettings;
  $('#btn-add-friend').onclick = () => {
    if (!state.settings.steamApiKey) { toast(t('toast.needKey'), 'error'); openSettings(); return; }
    $('#add-friend').showModal();
    $('#friend-input').focus();
  };
  $('#friend-ok').onclick = addFriend;
  $('#friend-input').addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); addFriend(); } });
  $('#drawer-close').onclick = closeDrawer;
  $('#drawer-backdrop').onclick = closeDrawer;
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape') closeDrawer(); });

  $('#btn-check-updates').onclick = () => checkForUpdates({ manual: true });
  $('#update-install').onclick = installUpdate;
  $('#update-later').onclick = () => { $('#update-bar').hidden = true; };

  $('#pf-add').onclick = () => {
    const name = $('#pf-name').value.trim();
    const prefix = $('#pf-prefix').value.trim();
    const wineBin = $('#pf-wine').value.trim();
    if (!prefix || !wineBin) { toast(t('toast.prefixMissing'), 'error'); return; }
    draftPrefixes.push({ name, prefix, wineBin });
    $('#pf-name').value = $('#pf-prefix').value = $('#pf-wine').value = '';
    renderPrefixes();
  };

  $('#settings').addEventListener('close', async () => {
    if ($('#settings').returnValue !== 'save') return;
    const keyChanged = $('#set-apikey').value.trim() !== state.settings.steamApiKey;
    const langChanged = $('#set-lang').value !== (state.settings.language || '');
    await saveSettings({
      language: $('#set-lang').value,
      steamApiKey: $('#set-apikey').value.trim(),
      scanNative: $('#set-native').checked,
      scanBottles: $('#set-bottles').checked,
      autoUpdateCheck: $('#set-autoupdate').checked,
      winePrefixes: draftPrefixes,
    });
    if (keyChanged) state.libraries = {};
    if (langChanged) await applyLanguage();
    toast(t('toast.settingsSaved'));
    refresh();
  });
}

async function init() {
  state.platform = await invoke('platform');
  document.body.dataset.platform = state.platform;
  state.settings = await invoke('get_settings');
  await applyLanguage();
  bind();
  await refresh();
  setInterval(pollRunning, 2500);
  if (state.settings.autoUpdateCheck) checkForUpdates();
}

init();
