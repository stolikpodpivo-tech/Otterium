/* Otterium chrome controller — Firefox-inspired layout, plain JS, no bundler. */
(() => {
  'use strict';
  const t = (s, vars) => (window.OT_I18N ? window.OT_I18N.t(s, vars) : s);
  if (window.OT_I18N) window.OT_I18N.translate(document.body);

  const T = window.__TAURI__;
  if (!T) { console.error('Tauri API unavailable'); return; }

  const invoke = (cmd, args) => T.core.invoke(cmd, args);
  const listen = (event, handler) => T.event.listen(event, handler);
  const getWin = () => { try { return T.window?.getCurrentWindow?.() ?? null; } catch { return null; } };

  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => Array.from(r.querySelectorAll(s));
  const el = (tag, cls, text) => { const n = document.createElement(tag); if (cls) n.className = cls; if (text != null) n.textContent = text; return n; };
  const esc = (v) => String(v).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const fmtTime = (iso) => { try { const d = new Date(iso); return Number.isNaN(d.getTime()) ? '' : d.toLocaleString('ru-RU', { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' }); } catch { return ''; } };
  const hostLabel = (url) => { try { return new URL(url).hostname.replace(/^www\./, ''); } catch { return ''; } };
  const faviconLetter = (u) => (hostLabel(u)[0] || '?').toUpperCase();
  const uid = () => Math.random().toString(36).slice(2, 10);
  const safe = (p) => { try { if (p && typeof p.catch === 'function') p.catch(() => {}); } catch {} };

  /* Quick access starts empty: the user adds their own sites. */
  const DEFAULT_SPEED_DIAL = [];
  const OLD_PRESET_IDS = ['sd1', 'sd2', 'sd3', 'sd4', 'sd5', 'sd6', 'sd7', 'sd8'];

  /* ------------------------------------------------------------------
     Site icons: the page's own favicon when known, otherwise the icon
     service, and the first letter while (or if) nothing loads.
     ------------------------------------------------------------------ */
  const iconState = new Map(); // src -> true (loaded) | false (failed)
  /* web.whatsapp.com -> https://whatsapp.com/: subdomains often have no icon of their own. */
  function parentSite(url) {
    try {
      const parts = new URL(url).hostname.split('.');
      return parts.length > 2 ? 'https://' + parts.slice(-2).join('.') + '/' : null;
    } catch { return null; }
  }
  function serviceIcon(url) {
    if (!url) return null;
    try {
      const u = new URL(url);
      if (!/^https?:$/.test(u.protocol)) return null;
      return `https://www.google.com/s2/favicons?domain=${encodeURIComponent(u.hostname)}&sz=128`;
    } catch { return null; }
  }
  /* Otterium's own icon for the new tab page and settings. */
  function otterIcon(cls) {
    const box = el('span', cls + ' has-img otter');
    const img = new Image();
    img.alt = ''; img.draggable = false; img.src = './assets/otter.png';
    box.appendChild(img);
    return box;
  }
  function siteIcon(cls, url, letter, pageIcon) {
    const box = el('span', cls, letter);
    const sources = [pageIcon, serviceIcon(url), serviceIcon(parentSite(url))].filter((s, i, all) => s && all.indexOf(s) === i && iconState.get(s) !== false);
    const tryNext = () => {
      const src = sources.shift();
      if (!src) return;
      const img = new Image();
      img.alt = ''; img.draggable = false; img.decoding = 'async'; img.referrerPolicy = 'no-referrer';
      const show = () => { box.textContent = ''; box.classList.add('has-img'); box.replaceChildren(img); };
      img.onload = () => {
        // The icon service answers unknown sites with a tiny generic globe.
        const tooSmall = src.includes('google.com/s2/favicons') && img.naturalWidth <= 16;
        if (!img.naturalWidth || tooSmall) { iconState.set(src, false); tryNext(); return; }
        iconState.set(src, true); show();
      };
      img.onerror = () => { iconState.set(src, false); tryNext(); };
      img.src = src;
      if (iconState.get(src) === true) show();
    };
    tryNext();
    return box;
  }

  const PRESET_SITES = [
    { name: 'Telegram', url: 'https://web.telegram.org/a/', icon: 'TG', color: '#229ED9' },
    { name: 'WhatsApp', url: 'https://web.whatsapp.com/', icon: 'WA', color: '#25D366' },
    { name: 'VK', url: 'https://vk.com/im', icon: 'VK', color: '#0077FF' },
    { name: 'YouTube Music', url: 'https://music.youtube.com/', icon: 'YM', color: '#FF0000' },
    { name: 'Discord', url: 'https://discord.com/app', icon: 'DC', color: '#5865F2' },
    { name: 'ChatGPT', url: 'https://chatgpt.com/', icon: 'AI', color: '#10A37F' },
    { name: 'Gmail', url: 'https://mail.google.com/', icon: 'GM', color: '#EA4335' },
    { name: 'Notion', url: 'https://www.notion.so/', icon: 'N', color: '#ffffff' },
  ];

  const store = {
    get(key, fallback) { try { const v = localStorage.getItem(key); return v ? JSON.parse(v) : fallback; } catch { return fallback; } },
    set(key, val) { try { localStorage.setItem(key, JSON.stringify(val)); return true; } catch { return false; } },
  };

  const state = {
    config: null, version: '',
    tabs: [], activeId: null,
    nav: { tabId: '', url: '', title: '', loading: false, canBack: false, canForward: false, secure: false },
    fullscreen: false,
    railVisible: store.get('ot.railVisible', true),
    dock: { open: false, type: null, panel: null, siteId: null, pinned: store.get('ot.dockPinned', false), width: store.get('ot.dockW', 360) },
    bookmarks: store.get('ot.bookmarks', []),
    railSites: store.get('ot.railSites', [
      { id: uid(), name: 'Telegram', url: 'https://web.telegram.org/a/', icon: 'TG', color: '#229ED9' },
      { id: uid(), name: 'WhatsApp', url: 'https://web.whatsapp.com/', icon: 'WA', color: '#25D366' },
    ]),
    speedDial: store.get('ot.speedDial', DEFAULT_SPEED_DIAL),
    wallpaper: store.get('ot.wallpaper', null),
    findOpen: false,
  };
  if (!Array.isArray(state.bookmarks)) state.bookmarks = [];
  if (!Array.isArray(state.railSites)) state.railSites = [];
  if (!Array.isArray(state.speedDial)) state.speedDial = DEFAULT_SPEED_DIAL.slice();
  // One tile per address.
  state.speedDial = state.speedDial.filter((s, i, all) => s && s.url && all.findIndex(x => x.url === s.url) === i);
  store.set('ot.speedDial', state.speedDial);
  // Drop the tiles older versions pre-filled; keep the ones the user added.
  if (!store.get('ot.sdNoPresets', false)) {
    state.speedDial = state.speedDial.filter(s => !OLD_PRESET_IDS.includes(s.id));
    store.set('ot.speedDial', state.speedDial);
    store.set('ot.sdNoPresets', true);
  }

  const dom = {
    rail: $('#rail'), railShow: $('#rail-show'), railToggle: $('#rail-toggle'),
    railSites: $('#rail-sites'), railAddSite: $('#rail-add-site'),
    dock: $('#dock'), dockTitle: $('#dock-title'), dockIcon: $('#dock-icon'),
    dockBody: $('#dock-body'), dockResizer: $('#dock-resizer'),
    dockPin: $('#dock-pin'), dockReload: $('#dock-reload'), dockOpenTab: $('#dock-open-tab'), dockClose: $('#dock-close'),
    chrome: $('#chrome'), tabstrip: $('#tabstrip'), tabs: $('#tabs'), newTab: $('#btn-new-tab'),
    dragSpacer: $('#drag-spacer'),
    minimize: $('#btn-minimize'), maximize: $('#btn-maximize'), close: $('#btn-close'),
    back: $('#btn-back'), forward: $('#btn-forward'), reload: $('#btn-reload'), home: $('#btn-home'),
    iconReload: $('#icon-reload'), iconStop: $('#icon-stop'),
    iconSearch: $('#icon-search'), iconLock: $('#icon-lock'),
    omnibox: $('#omnibox'), omniboxForm: $('#omnibox-form'), bookmarkBtn: $('#btn-bookmark'),
    menuBtn: $('#btn-menu'),
    progress: $('#progress'),
    start: $('#start-page'), startBg: $('#start-bg'), startBgVideo: $('#start-bg-video'),
    startForm: $('#start-search'), startInput: $('#start-input'), speedDial: $('#speed-dial'),
    wallpaperBtn: $('#wallpaper-btn'), wallpaperInput: $('#wallpaper-input'),
    settingsView: $('#settings-view'),
    setProvider: $('#set-provider'), setCustomWrap: $('#set-custom-wrap'), setCustomSearch: $('#set-custom-search'),
    setRestore: $('#set-restore'), setClearHistory: $('#set-clear-history'), setClearData: $('#set-clear-data'),
    setWallpaper: $('#set-wallpaper'), setWallpaperReset: $('#set-wallpaper-reset'),
    versions: $$('[data-version]'),
    findbar: $('#findbar'), findInput: $('#find-input'), findPrev: $('#find-prev'), findNext: $('#find-next'), findClose: $('#find-close'),
    toast: $('#toast'),
  };

  let toastTimer = 0;
  function toast(msg, err = false) {
    dom.toast.textContent = msg;
    dom.toast.className = 'toast show' + (err ? ' error' : '');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => dom.toast.classList.remove('show'), 2800);
  }
  const errText = (e) => typeof e === 'string' ? e : (e?.message || String(e));
  async function call(cmd, args = {}, opts = {}) {
    try { return await invoke(cmd, args); }
    catch (e) { if (!opts.silent) toast(errText(e), true); if (opts.rethrow) throw e; return null; }
  }

  /* ------------------------------------------------------------------
     Layout: keep the native content webview exactly under the chrome
     ------------------------------------------------------------------ */
  let lastH = 0, lastLeft = 0, raf = 0, layoutTimer = 0;
  function railWidth() { return state.railVisible && !state.fullscreen ? dom.rail.getBoundingClientRect().width : 0; }
  function dockWidth() { return state.dock.open && !state.fullscreen ? dom.dock.getBoundingClientRect().width : 0; }
  function layoutLeftOffset() { return Math.round(railWidth() + dockWidth()); }
  function reportLayout() {
    const h = Math.round(dom.chrome.getBoundingClientRect().height);
    const left = layoutLeftOffset();
    if (h > 10 && Math.abs(h - lastH) >= 1) {
      lastH = h;
      document.documentElement.style.setProperty('--chrome-h', h + 'px');
      call('set_chrome_height', { height: h }, { silent: true });
    }
    if (Math.abs(left - lastLeft) >= 1) {
      lastLeft = left;
      document.documentElement.style.setProperty('--rail-offset', (state.railVisible && !state.fullscreen ? Math.round(railWidth()) : 0) + 'px');
      document.documentElement.style.setProperty('--dock-offset', (state.dock.open && !state.fullscreen ? Math.round(dockWidth()) : 0) + 'px');
      call('set_sidebar_width', { width: left }, { silent: true });
    }
    syncNativeDock();
  }
  function scheduleLayout() {
    // rAF can be throttled when the window is not focused, so keep a timer fallback.
    if (!layoutTimer) {
      layoutTimer = setTimeout(() => { layoutTimer = 0; reportLayout(); }, 30);
    }
    if (raf) return;
    raf = requestAnimationFrame(() => { raf = 0; reportLayout(); });
  }
  function applyLayoutClasses() {
    document.body.classList.toggle('rail-hidden', !state.railVisible);
    document.body.classList.toggle('dock-open', state.dock.open);
    document.body.classList.toggle('fullscreen', state.fullscreen);
    dom.rail.classList.toggle('hidden', !state.railVisible);
    dom.railShow.classList.toggle('hidden', state.railVisible);
    dom.dock.classList.toggle('hidden', !state.dock.open);
    dom.dock.style.width = state.dock.open ? state.dock.width + 'px' : '';
    document.documentElement.style.setProperty('--dock-w', state.dock.width + 'px');
    document.documentElement.style.setProperty('--rail-offset', (state.railVisible && !state.fullscreen ? Math.round(railWidth()) : 0) + 'px');
    document.documentElement.style.setProperty('--dock-offset', (state.dock.open && !state.fullscreen ? Math.round(dockWidth()) : 0) + 'px');
    scheduleLayout();
  }

  /* ------------------------------------------------------------------
     Window controls
     ------------------------------------------------------------------ */
  function bindWindow() {
    const win = getWin();
    if (!win) return;
    dom.minimize.onclick = () => safe(win.minimize());
    dom.maximize.onclick = () => safe(win.toggleMaximize());
    dom.close.onclick = () => safe(win.close());
    if (dom.dragSpacer) dom.dragSpacer.addEventListener('dblclick', () => safe(win.toggleMaximize()));
  }

  /* ------------------------------------------------------------------
     Tabs
     ------------------------------------------------------------------ */
  function tabHue(url) {
    const s = hostLabel(url) || 'otterium';
    let h = 0;
    for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) % 360;
    return h;
  }
  function audioIcon(muted) {
    return muted
      ? '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5 6 9H3v6h3l5 4V5z"/><path d="m16 9 5 5m0-5-5 5"/></svg>'
      : '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5 6 9H3v6h3l5 4V5z"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/><path d="M18.5 6a9 9 0 0 1 0 12"/></svg>';
  }
  /* Tab animations. The strip is redrawn on every change (title, loading),
     so each animation remembers when it started and a redrawn tab continues
     it from the same point (negative animation-delay) instead of jumping. */
  const TAB_IN_MS = 200, TAB_OUT_MS = 130;
  let seenTabs = null;              // id -> time the tab first appeared
  const closingTabs = new Map();    // id -> time closing started
  /* Volume of one tab: a small slider over the tab itself (the page area
     is a native view drawn above the interface, so nothing may cover it). */
  async function openTabVolume(id, anchor) {
    $('#tab-vol')?.remove();
    const tabNode = anchor.closest('.tab') || anchor;
    const r = tabNode.getBoundingClientRect();
    const box = el('div', 'tab-vol');
    box.id = 'tab-vol';
    const w = Math.max(230, r.width);
    box.style.left = Math.max(4, Math.min(window.innerWidth - w - 4, r.left)) + 'px';
    box.style.top = r.top + 'px';
    box.style.width = w + 'px';
    box.style.height = r.height + 'px';
    const mute = el('button', 'tab-vol-mute');
    mute.type = 'button';
    const range = el('input', 'tab-vol-range');
    range.type = 'range'; range.min = 0; range.max = 100; range.step = 1;
    range.setAttribute('aria-label', t('Громкость'));
    const val = el('span', 'tab-vol-val');
    const cur = () => state.tabs.find(x => x.id === id);
    const drawMute = () => { const m = !!(cur() && cur().muted); mute.innerHTML = audioIcon(m); mute.title = m ? t('Включить звук') : t('Выключить звук'); };
    drawMute();
    const v0 = await call('get_media_volume', { target: 'tab:' + id }, { silent: true });
    range.value = Math.round((v0 ?? 1) * 100); val.textContent = range.value + '%';
    range.oninput = () => { val.textContent = range.value + '%'; call('set_media_volume', { target: 'tab:' + id, volume: Number(range.value) / 100 }, { silent: true }); };
    mute.onclick = async () => {
      const muted = await call('toggle_tab_mute', { id });
      if (muted === null) return;
      if (cur()) cur().muted = !!muted;
      drawMute(); renderTabs();
    };
    box.append(mute, range, val);
    document.body.appendChild(box);
    let leaveTimer = 0;
    const close = () => { box.remove(); document.removeEventListener('pointerdown', outside, true); document.removeEventListener('keydown', esc, true); };
    const outside = (e) => { if (!box.contains(e.target)) close(); };
    const esc = (e) => { if (e.key === 'Escape') close(); };
    box.onmouseleave = () => { leaveTimer = setTimeout(close, 900); };
    box.onmouseenter = () => clearTimeout(leaveTimer);
    setTimeout(() => { document.addEventListener('pointerdown', outside, true); document.addEventListener('keydown', esc, true); }, 0);
    range.focus();
  }

  /* ------------------------------------------------------------------
     Bottom player: a panel site that kept playing after the panel closed
     ------------------------------------------------------------------ */
  let player = null; // { url, label }
  let pbSeeking = false, pbTick = 0;
  const fmtClock = (sec) => {
    sec = Math.max(0, Math.floor(sec || 0));
    const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60), s2 = String(sec % 60).padStart(2, '0');
    return h ? `${h}:${String(m).padStart(2, '0')}:${s2}` : `${m}:${s2}`;
  };
  const ICON_PLAY = '<svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor"><path d="M8 5.5v13l11-6.5z"/></svg>';
  const ICON_PAUSE = '<svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor"><path d="M7 5h3.5v14H7zM13.5 5H17v14h-3.5z"/></svg>';
  function setPlayerVisible(on) {
    const bar = $('#player-bar');
    if (!bar || bar.classList.contains('hidden') === !on) return;
    bar.classList.toggle('hidden', !on);
    document.body.classList.toggle('has-player', on);
    call('set_bottom_inset', { height: on ? bar.getBoundingClientRect().height || 72 : 0 }, { silent: true });
    scheduleLayout();
  }
  async function refreshPlayer() {
    const info = await call('player_info', {}, { silent: true });
    const was = player && player.label;
    player = info || null;
    if (!player) { setPlayerVisible(false); return; }
    if (was !== player.label) {
      $('#pb-site').replaceChildren(siteIcon('pb-site-icon', player.url, faviconLetter(player.url)));
      const v = await call('get_media_volume', { target: 'player' }, { silent: true });
      $('#pb-vol').value = Math.round((v ?? 1) * 100);
    }
    setPlayerVisible(true);
    drawPlayer();
  }
  function playerPos(m) {
    if (!m) return 0;
    const p = m.position + (m.playing ? (Date.now() - m.at) / 1000 : 0);
    return m.duration ? Math.min(m.duration, p) : p;
  }
  function drawPlayer() {
    if (!player) return;
    const m = media[player.label];
    const host = hostLabel(player.url);
    $('#pb-title').textContent = (m && m.title) || host;
    $('#pb-artist').textContent = (m && m.artist) || (m && m.title ? host : '');
    const cover = $('#pb-cover');
    const art = m && m.art;
    if (cover.dataset.art !== (art || '')) {
      cover.dataset.art = art || '';
      cover.replaceChildren();
      if (art) { const img = new Image(); img.alt = ''; img.draggable = false; img.referrerPolicy = 'no-referrer'; img.src = art; img.onerror = () => cover.replaceChildren(); cover.appendChild(img); }
    }
    cover.classList.toggle('empty', !art);
    $('#pb-play').innerHTML = m && m.playing ? ICON_PAUSE : ICON_PLAY;
    $('#pb-prev').disabled = !(m && m.prev);
    $('#pb-next').disabled = !(m && m.next);
    const dur = (m && m.duration) || 0;
    $('#pb-dur').textContent = dur ? fmtClock(dur) : '';
    const seek = $('#pb-seek');
    seek.disabled = !dur;
    if (!pbSeeking) {
      const p = playerPos(m);
      $('#pb-pos').textContent = dur ? fmtClock(p) : '';
      seek.value = dur ? Math.round(p / dur * 1000) : 0;
      seek.style.setProperty('--p', (dur ? p / dur * 100 : 0) + '%');
    }
    clearTimeout(pbTick);
    if (m && m.playing) pbTick = setTimeout(drawPlayer, 500);
  }
  function bindPlayer() {
    const act = (action, time) => call('media_action', { target: 'player', action, time }, { silent: true });
    // The button changes at once; the site's own answer follows.
    $('#pb-play').onclick = () => {
      const m = player && media[player.label];
      if (m) { m.position = playerPos(m); m.at = Date.now(); m.playing = !m.playing; drawPlayer(); }
      act('toggle');
    };
    $('#pb-next').onclick = () => act('nexttrack');
    $('#pb-prev').onclick = () => act('previoustrack');
    const seek = $('#pb-seek');
    seek.oninput = () => {
      pbSeeking = true;
      const m = player && media[player.label];
      const dur = (m && m.duration) || 0;
      $('#pb-pos').textContent = fmtClock(dur * seek.value / 1000);
      seek.style.setProperty('--p', seek.value / 10 + '%');
    };
    seek.onchange = () => {
      const m = player && media[player.label];
      const dur = (m && m.duration) || 0;
      if (dur) {
        const to = dur * seek.value / 1000;
        act('seek', to);
        if (m) { m.position = to; m.at = Date.now(); }
      }
      pbSeeking = false;
      drawPlayer();
    };
    $('#pb-vol').oninput = (e) => call('set_media_volume', { target: 'player', volume: Number(e.target.value) / 100 }, { silent: true });
    const reopen = () => {
      if (!player) return;
      const site = state.railSites.find(x => x.url === player.url);
      if (site) openSiteDock(site.id);
      else { call('new_tab', { url: player.url }); call('close_player', {}, { silent: true }); }
    };
    $('#pb-site').onclick = reopen;
    $('#pb-cover').onclick = reopen;
    $('#pb-close').onclick = () => call('close_player', {}, { silent: true });
    $('#pb-mini').onclick = () => call('mini_open', { target: 'player' });
    $('#dock-mini').onclick = () => call('mini_open', { target: 'dock' });
  }

  /* Closing with the mouse: the other tabs keep their width while the
     mouse stays on the strip, so the next close button lands under it. */
  let lockedTabW = 0;
  function lockTabWidths() {
    const t = dom.tabs.querySelector('.tab:not(.pinned)');
    if (t && !lockedTabW) lockedTabW = Math.round(t.getBoundingClientRect().width);
  }
  function closeTabAnimated(id) {
    lockTabWidths();
    const reduce = document.documentElement.dataset.motion === 'off';
    if (reduce || !dom.tabs.querySelector(`.tab[data-id="${CSS.escape(id)}"]`)) { call('close_tab', { id }); return; }
    if (closingTabs.has(id)) return;
    closingTabs.set(id, performance.now());
    renderTabs();
    setTimeout(() => { call('close_tab', { id }); setTimeout(() => closingTabs.delete(id), 1000); }, TAB_OUT_MS - 10);
  }
  function tabMotion(node, id) {
    const now = performance.now();
    const closing = closingTabs.get(id);
    if (closing !== undefined) {
      node.classList.add('tab-closing');
      node.style.animationDelay = `-${Math.min(now - closing, TAB_OUT_MS)}ms`;
      return;
    }
    const born = seenTabs.get(id);
    if (born && now - born < TAB_IN_MS) {
      node.classList.add('tab-new');
      node.style.animationDelay = `-${now - born}ms`;
    }
  }
  function renderTabs() {
    const frag = document.createDocumentFragment();
    const first = seenTabs === null;
    if (first) seenTabs = new Map();
    for (const tab of state.tabs) {
      // Tabs restored at start-up appear at once; later ones grow in.
      if (!seenTabs.has(tab.id)) seenTabs.set(tab.id, first ? 0 : performance.now());
      const node = el('div', 'tab' + (tab.id === state.activeId ? ' active' : '') + (tab.audible ? ' audible' : '') + (tab.muted ? ' muted' : '') + (tab.pinned ? ' pinned' : '') + (tabTimers[tab.id] ? ' timed' : ''));
      if (lockedTabW && !tab.pinned) node.style.width = node.style.maxWidth = node.style.flexBasis = lockedTabW + 'px';
      tabMotion(node, tab.id);
      node.dataset.id = tab.id;
      node.setAttribute('role', 'tab');
      node.setAttribute('aria-selected', tab.id === state.activeId ? 'true' : 'false');
      node.tabIndex = 0;
      // Titles of the browser's own pages come from the core in Russian.
      const own = !tab.url || tab.url.startsWith('otterium://');
      const label = own ? t(tab.title || 'Новая вкладка') : (tab.title || tab.url);
      node.title = own ? label : (tab.url || label);

      const web = !!tab.url && /^https?:/.test(tab.url);
      const fav = web
        ? siteIcon('tab-favicon' + (tab.loading ? ' loading' : ''), tab.url, faviconLetter(tab.url), tab.favicon)
        : otterIcon('tab-favicon');
      fav.style.setProperty('--h', String(tabHue(tab.url)));
      const title = el('span', 'tab-title', label);

      const audio = el('button', 'tab-audio');
      audio.type = 'button';
      audio.title = tab.muted ? t('Включить звук') : t('Выключить звук');
      audio.innerHTML = audioIcon(!!tab.muted);
      audio.onclick = (e) => { e.stopPropagation(); openTabVolume(tab.id, audio); };

      const close = el('button', 'tab-close');
      close.type = 'button';
      close.title = t('Закрыть вкладку');
      close.innerHTML = '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M6 6l12 12M18 6 6 18"/></svg>';
      close.onclick = (e) => { e.stopPropagation(); closeTabAnimated(tab.id); };

      if (tab.pinned) node.append(fav, audio); else node.append(fav, title, audio, close);
      node.onclick = () => { if (dragMoved) return; if (tab.id !== state.activeId) call('select_tab', { id: tab.id }); };
      node.onauxclick = (e) => { if (e.button === 1) { e.preventDefault(); if (!tab.pinned) closeTabAnimated(tab.id); } };
      node.oncontextmenu = (e) => { e.preventDefault(); tabMenu(tab, e.clientX, e.clientY); };
      node.addEventListener('pointerdown', (e) => startTabDrag(e, tab, node));
      node.onkeydown = (e) => {
        if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); if (tab.id !== state.activeId) call('select_tab', { id: tab.id }); }
        if (e.key === 'Delete') { e.preventDefault(); closeTabAnimated(tab.id); }
      };
      frag.appendChild(node);
    }
    dom.tabs.replaceChildren(frag);
    // Forget closed tabs so the set does not grow forever.
    if (seenTabs.size > state.tabs.length) {
      const live = new Set(state.tabs.map(t => t.id));
      for (const id of seenTabs.keys()) if (!live.has(id)) seenTabs.delete(id);
    }
  }
  /* Menu of a tab (right click) and of the strip itself. Menus are drawn
     in their own view above the page (ctx_menu.rs). */
  const CTX = {};
  const SV = (d) => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">${d}</svg>`;
  const IC = {
    newtab: SV('<path d="M12 5v14M5 12h14"/>'),
    reload: SV('<path d="M20 11a8 8 0 1 0-2.3 5.7"/><path d="M20 4v7h-7"/>'),
    dup: SV('<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/>'),
    pin: SV('<path d="M14.5 3.5 20.5 9.5"/><path d="M16.5 5.5 11 11l-4-1-2 2 7 7 2-2-1-4 5.5-5.5"/><path d="M8.5 15.5 4 20"/>'),
    mute: SV('<path d="M4 9.5h3.5L12 5.5v13l-4.5-4H4z"/><path d="M16 9.5l5 5M21 9.5l-5 5"/>'),
    sound: SV('<path d="M4 9.5h3.5L12 5.5v13l-4.5-4H4z"/><path d="M15.5 9.5a3.5 3.5 0 0 1 0 5"/><path d="M18 7a7 7 0 0 1 0 10"/>'),
    timer: SV('<circle cx="12" cy="13" r="7.5"/><path d="M12 9.5V13l2.5 2M9.5 2.5h5"/>'),
    right: SV('<path d="M5 12h12M13 7l5 5-5 5"/><path d="M20 5v14"/>'),
    others: SV('<rect x="3.5" y="5" width="7" height="14" rx="1.5"/><path d="M14 9l6 6M20 9l-6 6"/>'),
    dupes: SV('<rect x="4" y="4" width="10" height="10" rx="2"/><path d="M14 10h4a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2h-6a2 2 0 0 1-2-2v-4"/><path d="M7 7l4 4M11 7l-4 4"/>'),
    undo: SV('<path d="M9 14 4 9l5-5"/><path d="M4 9h11a5 5 0 0 1 0 10h-3"/>'),
    list: SV('<path d="M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01"/>'),
    close: SV('<path d="M6 6l12 12M18 6 6 18"/>'),
  };
  function showCtx(items, x, y, handlers, opts = {}) {
    for (const k of Object.keys(CTX)) delete CTX[k];
    Object.assign(CTX, handlers);
    if (dropKind) { $$('#btn-dl, #btn-ext').forEach(b => b.classList.remove('active')); dropKind = ''; }
    call('show_ctx', { items, x, y, search: !!opts.search, title: opts.title || null, placeholder: opts.placeholder || null, passive: !!opts.passive, width: opts.width || null, right: !!opts.right }, { silent: true });
  }
  const tabTimers = {};
  function setTabTimer(id, sec) {
    clearInterval(tabTimers[id]); delete tabTimers[id];
    if (sec) tabTimers[id] = setInterval(() => { if (state.tabs.some(t => t.id === id)) call('reload_tab', { id }, { silent: true }); else setTabTimer(id, 0); }, sec * 1000);
    renderTabs();
  }
  function tabMenu(tab, x, y) {
    const i = state.tabs.findIndex(t => t.id === tab.id);
    const right = state.tabs.slice(i + 1).filter(t => !t.pinned).map(t => t.id);
    const others = state.tabs.filter(t => t.id !== tab.id && !t.pinned).map(t => t.id);
    const seen = new Set(), dupes = [];
    for (const t of state.tabs) { if (!t.url) continue; if (seen.has(t.url) && !t.pinned) dupes.push(t.id); else seen.add(t.url); }
    const web = !!tab.url && /^https?:/.test(tab.url);
    const items = [
      { id: 'new', label: t('Новая вкладка справа'), svg: IC.newtab },
      { id: 'reload', label: t('Обновить'), svg: IC.reload, disabled: !web },
      { id: 'dup', label: t('Дублировать'), svg: IC.dup, disabled: !web },
      { id: 'pin', label: tab.pinned ? t('Открепить вкладку') : t('Закрепить вкладку'), svg: IC.pin, disabled: !web && !tab.pinned },
      { id: 'mute', label: tab.muted ? t('Включить звук') : t('Выключить звук'), svg: tab.muted ? IC.sound : IC.mute },
      { id: 'timer', label: tabTimers[tab.id] ? t('Автообновление: выключить') : t('Обновлять каждые…'), svg: IC.timer, disabled: !web },
      { sep: true },
      { id: 'right', label: t('Закрыть вкладки справа'), svg: IC.right, disabled: !right.length },
      { id: 'others', label: t('Закрыть другие вкладки'), svg: IC.others, disabled: !others.length },
      { id: 'dupes', label: t('Закрыть дубликаты'), svg: IC.dupes, disabled: !dupes.length },
      { sep: true },
      { id: 'reopen', label: t('Открыть закрытую вкладку'), hint: 'Ctrl+Shift+T', svg: IC.undo },
      { id: 'closed', label: t('Недавно закрытые…'), svg: IC.list },
      { sep: true },
      { id: 'close', label: t('Закрыть вкладку'), hint: tab.pinned ? '' : 'Ctrl+W', svg: IC.close, danger: true },
    ];
    showCtx(items, x, y, {
      new: () => call('new_tab_after', { id: tab.id }),
      reload: () => call('reload_tab', { id: tab.id }),
      dup: () => call('duplicate_tab', { id: tab.id }),
      pin: () => call('pin_tab', { id: tab.id, on: !tab.pinned }),
      mute: () => call('toggle_tab_mute', { id: tab.id }),
      timer: () => {
        if (tabTimers[tab.id]) return setTabTimer(tab.id, 0);
        const opts = [[15, t('15 секунд')], [30, t('30 секунд')], [60, t('1 минута')], [300, t('5 минут')], [900, t('15 минут')]];
        showCtx(opts.map(([s, l]) => ({ id: 't' + s, label: l, svg: IC.timer })), x, y,
          Object.fromEntries(opts.map(([s]) => ['t' + s, () => setTabTimer(tab.id, s)])), { title: t('Обновлять каждые…') });
      },
      right: () => { lockTabWidths(); call('close_tabs', { ids: right }); },
      others: () => call('close_tabs', { ids: others }),
      dupes: () => call('close_tabs', { ids: dupes }),
      reopen: () => call('reopen_tab'),
      closed: () => closedTabsMenu(x, y),
      close: () => call('close_tab', { id: tab.id, force: true }),
    });
  }
  async function closedTabsMenu(x, y) {
    const list = (await call('closed_tabs', {}, { silent: true })) || [];
    const items = list.map((c, i) => ({ id: 'c' + i, label: c.title || c.url, hint: hostLabel(c.url), img: serviceIcon(c.url) }));
    if (!items.length) items.push({ id: 'none', label: t('Закрытых вкладок пока нет'), disabled: true });
    showCtx(items, x, y, Object.fromEntries(list.map((_, i) => ['c' + i, () => call('reopen_closed', { index: i })])),
      { search: list.length > 5, title: t('Недавно закрытые'), placeholder: t('Поиск по закрытым вкладкам') });
  }

  /* Dragging tabs to change their order: the tab follows the mouse and
     the others slide aside; pinned tabs move only among the pinned. */
  let dragMoved = false;
  function startTabDrag(e, tab, node) {
    if (e.button !== 0 || e.target.closest('button')) return;
    const sx = e.clientX;
    const nodes = [...dom.tabs.querySelectorAll('.tab')];
    const from = nodes.indexOf(node);
    let drag = null;
    const move = (ev) => {
      const dx = ev.clientX - sx;
      if (!drag) {
        if (Math.abs(dx) < 6) return;
        dragMoved = true;
        const rects = nodes.map(n => n.getBoundingClientRect());
        drag = { rects, w: rects[from].width + 3, to: from };
        node.classList.add('dragging');
        try { node.setPointerCapture(ev.pointerId); } catch {}
      }
      const lo = tab.pinned ? 0 : state.tabs.filter(t => t.pinned).length;
      const hi = tab.pinned ? state.tabs.filter(t => t.pinned).length - 1 : nodes.length - 1;
      const r0 = drag.rects[from];
      const minX = drag.rects[lo].left - r0.left, maxX = drag.rects[hi].left - r0.left;
      const x = Math.max(minX, Math.min(maxX, dx));
      node.style.transform = `translateX(${x}px)`;
      const center = r0.left + r0.width / 2 + x;
      let to = from;
      for (let i = lo; i <= hi; i++) {
        const r = drag.rects[i];
        if (i < from && center < r.left + r.width / 2) { to = i; break; }
        if (i > from && center > r.left + r.width / 2) to = i;
      }
      drag.to = to;
      nodes.forEach((n, i) => {
        if (n === node) return;
        const shift = (from < to && i > from && i <= to) ? -drag.w : (from > to && i >= to && i < from) ? drag.w : 0;
        n.style.transform = shift ? `translateX(${shift}px)` : '';
      });
    };
    const up = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      if (!drag) return;
      const to = drag.to;
      nodes.forEach(n => { n.style.transform = ''; n.classList.remove('dragging'); });
      setTimeout(() => { dragMoved = false; }, 0);
      if (to !== from) call('move_tab', { id: tab.id, index: to });
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
  }

  function applyTabs(payload) {
    state.tabs = Array.isArray(payload?.tabs) ? payload.tabs : [];
    state.activeId = payload?.activeId || null;
    renderTabs();
    if ($('#btn-zoom')) syncZoom();
  }

  function updateStar() {
    const url = state.nav.url || '';
    const internal = url.startsWith('otterium://');
    const saved = !!url && !internal && state.bookmarks.some(b => b.url === url);
    dom.bookmarkBtn.disabled = !url || internal;
    dom.bookmarkBtn.classList.toggle('active', saved);
    dom.bookmarkBtn.title = saved ? t('Удалить из закладок') : t('Добавить в закладки');
  }
  function toggleBookmark() {
    const url = state.nav.url || '';
    if (!url || url.startsWith('otterium://')) return;
    const index = state.bookmarks.findIndex(b => b.url === url);
    if (index >= 0) {
      state.bookmarks.splice(index, 1);
      toast(t('Удалено из закладок'));
    } else {
      state.bookmarks.unshift({ id: uid(), url, title: state.nav.title || hostLabel(url) || url });
      toast(t('Добавлено в закладки'));
    }
    store.set('ot.bookmarks', state.bookmarks);
    updateStar();
    if (state.dock.open && state.dock.type === 'panel' && state.dock.panel === 'bookmarks') renderBookmarksDock();
  }

  function updateStartPlaceholder() {
    const provider = state.config?.searchProvider || 'google';
    const map = {
      google: t('Поиск в Google или адрес'),
      yandex: t('Поиск в Яндексе или адрес'),
      duckduckgo: t('Поиск в DuckDuckGo или адрес'),
      custom: t('Поиск или адрес'),
    };
    dom.startInput.placeholder = map[provider] || map.google;
  }

  /* Page zoom (Ctrl + wheel): remembered for each site, shown next to VPN
     while it is not 100%. */
  const tabZoom = {};
  const siteZoomOf = (host) => Number((store.get('ot.siteZoom', {}) || {})[host]) || 1;
  function syncZoom() {
    const id = state.activeId;
    const url = state.nav && state.nav.url;
    const web = !!url && /^https?:/.test(url);
    const host = web ? hostLabel(url) : '';
    if (web && id) {
      const want = siteZoomOf(host);
      if (Math.abs((tabZoom[id] ?? 1) - want) > 0.004) { tabZoom[id] = want; call('set_page_zoom', { id, zoom: want }, { silent: true }); }
    }
    const z = (id && tabZoom[id]) ?? 1;
    const pill = $('#btn-zoom');
    pill.classList.toggle('hidden', !web || Math.abs(z - 1) < 0.004);
    $('#btn-zoom-val').textContent = Math.round(z * 100) + '%';
  }
  function onPageZoom(p) {
    if (!p || !p.id) return;
    tabZoom[p.id] = p.zoom;
    const tab = state.tabs.find(x => x.id === p.id);
    const host = tab && tab.url && /^https?:/.test(tab.url) ? hostLabel(tab.url) : '';
    if (host) {
      const m = store.get('ot.siteZoom', {}) || {};
      if (Math.abs(p.zoom - 1) < 0.004) delete m[host]; else m[host] = Math.round(p.zoom * 1000) / 1000;
      store.set('ot.siteZoom', m);
    }
    if (p.id === state.activeId) syncZoom();
  }

  function applyNav(nav) {
    if (!nav) return;
    const prevUrl = state.nav.url;
    state.nav = nav;
    syncStorePill(nav.url);
    syncZoom();

    dom.back.disabled = !nav.canBack;
    dom.forward.disabled = !nav.canForward;
    const loading = !!nav.loading;
    dom.iconReload.classList.toggle('hidden', loading);
    dom.iconStop.classList.toggle('hidden', !loading);
    dom.reload.title = loading ? t('Остановить') : t('Обновить') + ' (F5)';
    dom.progress.classList.toggle('hidden', !loading);

    const secure = !!nav.secure && !loading;
    dom.iconLock.classList.toggle('hidden', !secure);
    dom.iconSearch.classList.toggle('hidden', secure);

    if (document.activeElement !== dom.omnibox) dom.omnibox.value = displayUrl(nav.url);

    const isInternal = !!nav.url && nav.url.startsWith('otterium://');
    const isSettings = isInternal && nav.url.startsWith('otterium://settings');
    dom.start.classList.toggle('hidden', !!nav.url);
    const wasSettings = !dom.settingsView.classList.contains('hidden');
    dom.settingsView.classList.toggle('hidden', !isSettings);
    if (isSettings && !wasSettings) renderSettingsView();

    if (!nav.url) {
      dom.startInput.value = '';
      updateStartPlaceholder();
    }
    if (nav.url !== prevUrl) closeFind(false);
    updateStar();
  }

  /* Human readable address: %D0%97... becomes Cyrillic again, like in
     Firefox. Spaces stay encoded so the text still parses as a URL. */
  function displayUrl(url) {
    if (!url) return '';
    try { return decodeURI(url).replace(/ /g, '%20'); } catch { return url; }
  }

  async function navigate(value) {
    const input = String(value ?? dom.omnibox.value).trim();
    if (!input) return;
    closeFind(false);
    dom.startInput.value = '';
    await call('navigate', { input });
  }
  function clearStartInput() { dom.startInput.value = ''; dom.omnibox.value = ''; }
  function newTab() { clearStartInput(); closeFind(false); call('new_tab', { url: null }); }
  function reloadPage() {
    if (state.nav.url.startsWith('otterium://settings')) { renderSettingsView(); return; }
    call('reload');
  }

  /* ------------------------------------------------------------------
     Native menu (renders above the page webview)
     ------------------------------------------------------------------ */
  async function handleMenuAction(a) {
    if (a === 'new-tab') return newTab();
    if (a === 'reopen-tab') return call('reopen_tab');
    if (a === 'bookmarks') return openPanelDock('bookmarks');
    if (a === 'history') return openPanelDock('history');
    if (a === 'find') return openFind();
    if (a === 'print') return call('print_page');
    if (a === 'settings') return navigate('otterium://settings');
    if (a === 'passwords') return openPasswordManager();
    if (a === 'vpn') return openVpn();
    if (a === 'extensions') return openExtensions();
    if (a === 'about') {
      await navigate('otterium://settings');
      setTimeout(() => $('#set-about')?.scrollIntoView({ behavior: 'smooth', block: 'start' }), 220);
      return;
    }
    if (a === 'exit') { try { await getWin()?.close(); } catch (e) { toast(errText(e), true); } }
  }
  let menuClosedAt = 0;
  function bindMenu() {
    document.addEventListener('mousedown', (e) => {
      if (dom.menuBtn.classList.contains('active') && !dom.menuBtn.contains(e.target)) call('hide_menu', {}, { silent: true });
    }, true);
    dom.menuBtn.onclick = async (e) => {
      e.stopPropagation();
      // A click on the button while the menu is open closes it (the menu hides itself on blur).
      if (Date.now() - menuClosedAt < 250) return;
      const r = dom.menuBtn.getBoundingClientRect();
      dom.menuBtn.classList.add('active');
      await call('show_menu', { right: r.right, top: r.bottom + 6 }, { silent: true });
    };
  }

  /* ------------------------------------------------------------------
     Rail and dock
     ------------------------------------------------------------------ */
  function setRailVisible(v) {
    state.railVisible = !!v;
    store.set('ot.railVisible', state.railVisible);
    if (!state.railVisible) closeDock(true);
    applyLayoutClasses();
  }
  async function openPanelDock(panel) {
    if (!state.railVisible) setRailVisible(true);
    state.dock.open = true; state.dock.type = 'panel'; state.dock.panel = panel; state.dock.siteId = null;
    applyLayoutClasses();
    await renderDock();
  }
  async function openSiteDock(siteId) {
    const site = state.railSites.find(s => s.id === siteId);
    if (!site) return;
    if (!state.railVisible) setRailVisible(true);
    state.dock.open = true; state.dock.type = 'site'; state.dock.siteId = siteId; state.dock.panel = null;
    applyLayoutClasses();
    await renderDock();
  }
  async function closeDock(force = false) {
    if (!state.dock.open) return;
    if (state.dock.pinned && !force) return;
    state.dock.open = false; state.dock.type = null; state.dock.panel = null; state.dock.siteId = null;
    applyLayoutClasses();
    await renderDock();
  }
  async function togglePanelDock(panel) {
    if (state.dock.open && state.dock.type === 'panel' && state.dock.panel === panel) return closeDock(true);
    return openPanelDock(panel);
  }
  async function toggleSiteDock(siteId) {
    if (state.dock.open && state.dock.type === 'site' && state.dock.siteId === siteId) return closeDock(true);
    return openSiteDock(siteId);
  }

  function renderRailSites() {
    dom.railSites.replaceChildren();
    for (const site of state.railSites) {
      const b = el('button', 'rail-site' + (state.dock.open && state.dock.siteId === site.id ? ' active' : ''));
      b.type = 'button';
      b.title = site.name;
      b.style.background = site.color ? `linear-gradient(135deg, ${site.color}33, rgba(255,255,255,0.05))` : '';
      b.appendChild(siteIcon('rail-site-icon', site.url, (site.icon || faviconLetter(site.url)).slice(0, 2).toUpperCase()));
      b.onclick = () => toggleSiteDock(site.id);
      if (hotkeySiteHas(site.url)) b.classList.add('has-hotkeys');
      b.oncontextmenu = (e) => { e.preventDefault(); openHotkeys(site); };
      dom.railSites.appendChild(b);
    }
  }

  function setDockHeader(title, icon, isSite) {
    dom.dockTitle.textContent = title;
    dom.dockIcon.textContent = icon || '•';
    dom.dockReload.classList.toggle('hidden', !isSite);
    dom.dockOpenTab.classList.toggle('hidden', !isSite);
    $('#dock-mobile').classList.toggle('hidden', !isSite);
    $('#dock-volume').classList.toggle('hidden', !isSite);
    $('#dock-mini').classList.toggle('hidden', !isSite);
    if (!isSite) $('#dock-vol').classList.add('hidden');
    dom.dockPin.classList.toggle('active', !!state.dock.pinned);
  }

  async function renderDock() {
    $$('.rail-btn[data-panel]').forEach(btn => {
      btn.classList.toggle('active', state.dock.open && state.dock.type === 'panel' && state.dock.panel === btn.dataset.panel);
    });
    renderRailSites();
    dom.dockBody.classList.remove('web');
    syncNativeDock();
    if (!state.dock.open) { dom.dockBody.replaceChildren(); return; }
    if (state.dock.type === 'site') return renderWebDock();
    const panel = state.dock.panel;
    if (panel === 'bookmarks') return renderBookmarksDock();
    if (panel === 'history') return renderHistoryDock();
    if (panel === 'downloads') return renderDownloadsDock();
    dom.dockBody.replaceChildren();
  }

  function renderBookmarksDock() {
    setDockHeader(t('Закладки'), '★', false);
    dom.dockBody.classList.remove('web');
    dom.dockBody.replaceChildren();

    const add = el('button', 'dock-item');
    add.type = 'button';
    add.innerHTML = '<span class="dock-item-icon">+</span><span class="dock-item-text"><span class="dock-item-title"></span><span class="dock-item-sub"></span></span>';
      add.querySelector('.dock-item-title').textContent = t('Сохранить текущую страницу');
      add.querySelector('.dock-item-sub').textContent = t('Добавить в закладки');
    add.onclick = () => {
      if (!state.nav.url || state.nav.url.startsWith('otterium://')) return toast(t('Нет страницы для закладки'));
      if (state.bookmarks.some(b => b.url === state.nav.url)) return toast(t('Уже в закладках'));
      state.bookmarks.unshift({ id: uid(), url: state.nav.url, title: state.nav.title || hostLabel(state.nav.url) });
      store.set('ot.bookmarks', state.bookmarks);
      updateStar();
      renderBookmarksDock();
      toast(t('Добавлено в закладки'));
    };
    dom.dockBody.appendChild(add);
    dom.dockBody.appendChild(el('div', 'dock-section-title', t('Сохранённые')));

    const list = el('div', 'dock-list');
    if (!state.bookmarks.length) list.appendChild(el('div', 'dock-empty', t('Закладок пока нет')));
    for (const b of state.bookmarks) {
      const item = el('button', 'dock-item');
      item.type = 'button';
      item.title = b.url;
      item.innerHTML = `<span class="dock-item-icon">${esc(faviconLetter(b.url))}</span><span class="dock-item-text"><span class="dock-item-title">${esc(b.title || b.url)}</span><span class="dock-item-sub">${esc(hostLabel(b.url) || b.url)}</span></span>`;
      item.querySelector('.dock-item-icon').replaceWith(siteIcon('dock-item-icon', b.url, faviconLetter(b.url)));
      item.onclick = () => navigate(b.url);
      item.oncontextmenu = (e) => {
        e.preventDefault();
        state.bookmarks = state.bookmarks.filter(x => x.id !== b.id);
        store.set('ot.bookmarks', state.bookmarks);
        updateStar();
        renderBookmarksDock();
      };
      list.appendChild(item);
    }
    dom.dockBody.appendChild(list);
  }

  async function renderHistoryDock() {
    setDockHeader(t('История'), '⏱', false);
    dom.dockBody.classList.remove('web');
    dom.dockBody.replaceChildren();
    dom.dockBody.appendChild(el('div', 'dock-section-title', t('Недавние посещения')));
    const list = await call('history_list', { query: null, limit: 80 }, { silent: true });
    const wrap = el('div', 'dock-list');
    if (!Array.isArray(list) || !list.length) {
      wrap.appendChild(el('div', 'dock-empty', t('История пуста')));
    } else {
      for (const item of list) {
        const row = el('button', 'dock-item');
        row.type = 'button';
        row.title = item.url;
        row.innerHTML = `<span class="dock-item-icon">${esc(faviconLetter(item.url))}</span><span class="dock-item-text"><span class="dock-item-title">${esc(item.title || hostLabel(item.url) || item.url)}</span><span class="dock-item-sub">${esc(fmtTime(item.visitedAt) || hostLabel(item.url))}</span></span>`;
        row.querySelector('.dock-item-icon').replaceWith(siteIcon('dock-item-icon', item.url, faviconLetter(item.url)));
        row.onclick = () => navigate(item.url);
        row.oncontextmenu = async (e) => {
          e.preventDefault();
          if (!(await askConfirm(t('Удалить эту запись из истории?'), t('Удалить')))) return;
          await call('history_delete', { id: item.id }, { silent: true });
          renderHistoryDock();
        };
        wrap.appendChild(row);
      }
    }
    dom.dockBody.appendChild(wrap);
  }

  /* Messenger panels are real page views placed over the dock body: sites
     like Telegram and WhatsApp refuse to work inside an <iframe>. */
  let nativeDockUrl = null, nativeDockRect = '', dockLabel = null;
  // What each page view plays (by view label), from the pages themselves.
  const media = {};
  const isPlaying = (label) => !!(label && media[label] && media[label].playing);
  // Phone mode and volume of each panel site (by its address).
  const dockMobile = (url) => { const m = store.get('ot.dockMobile', {}) || {}; return url in m ? !!m[url] : !/whatsapp|discord/i.test(url); };
  const dockVolume = (url) => { const m = store.get('ot.dockVol', {}) || {}; return url in m ? Number(m[url]) : 1; };
  function syncNativeDock() {
    const site = state.dock.open && state.dock.type === 'site' && !state.fullscreen
      ? state.railSites.find(s => s.id === state.dock.siteId) : null;
    if (!site) {
      if (nativeDockUrl) {
        const label = dockLabel;
        nativeDockUrl = null; nativeDockRect = ''; dockLabel = null;
        // Music keeps playing in the bottom player.
        if (isPlaying(label)) call('park_dock_player', {}, { silent: true }).then(refreshPlayer);
        else call('close_dock', {}, { silent: true });
      }
      return;
    }
    // The panel slides in: measure it once it stands still, or the page
    // view would stay shifted over the rail.
    const moving = (dom.dock.getAnimations ? dom.dock.getAnimations() : []).filter(x => x.playState === 'running');
    if (moving.length) { Promise.all(moving.map(x => x.finished.catch(() => {}))).then(() => syncNativeDock()); return; }
    const b = dom.dockBody.getBoundingClientRect();
    const r = { x: Math.round(b.left), y: Math.round(b.top), w: Math.round(b.width), h: Math.round(b.height) };
    if (r.w < 20 || r.h < 20) return;
    const key = `${r.x},${r.y},${r.w},${r.h}`;
    if (nativeDockUrl !== site.url) {
      const playing = nativeDockUrl && isPlaying(dockLabel);
      nativeDockUrl = site.url; nativeDockRect = key;
      const url = site.url;
      const open = async () => {
        const label = await call('open_dock', { url, ...r, mobile: dockMobile(url) });
        if (!label || nativeDockUrl !== url) return;
        dockLabel = label;
        call('set_media_volume', { target: 'dock', volume: dockVolume(url) }, { silent: true });
        refreshPlayer();
      };
      if (playing) call('park_dock_player', {}, { silent: true }).then(open);
      else open();
    } else if (key !== nativeDockRect) {
      nativeDockRect = key;
      call('resize_dock', r, { silent: true });
    }
  }

  function renderWebDock() {
    const site = state.railSites.find(s => s.id === state.dock.siteId);
    if (!site) { closeDock(true); return; }
    setDockHeader(site.name, (site.icon || faviconLetter(site.url)).slice(0, 2), true);
    dom.dockIcon.replaceChildren(siteIcon('dock-icon-img', site.url, (site.icon || faviconLetter(site.url)).slice(0, 2)));
    dom.dockBody.classList.add('web');
    dom.dockBody.replaceChildren(el('div', 'dock-empty', t('Загрузка…')));
    dom.dockReload.onclick = () => call('reload_dock');
    const mob = $('#dock-mobile');
    mob.classList.toggle('active', dockMobile(site.url));
    mob.title = dockMobile(site.url) ? t('Как на телефоне: включено') : t('Как на телефоне');
    mob.onclick = () => {
      const on = !dockMobile(site.url);
      const m = store.get('ot.dockMobile', {}) || {};
      m[site.url] = on; store.set('ot.dockMobile', m);
      mob.classList.toggle('active', on);
      mob.title = on ? t('Как на телефоне: включено') : t('Как на телефоне');
      call('set_dock_mobile', { on });
    };
    const volRow = $('#dock-vol'), volRange = $('#dock-vol-range'), volVal = $('#dock-vol-val');
    const showVol = (v) => { volRange.value = Math.round(v * 100); volVal.textContent = Math.round(v * 100) + '%'; };
    showVol(dockVolume(site.url));
    $('#dock-volume').onclick = () => { volRow.classList.toggle('hidden'); scheduleLayout(); };
    volRange.oninput = () => {
      const v = Number(volRange.value) / 100;
      showVol(v);
      const m = store.get('ot.dockVol', {}) || {};
      m[site.url] = v; store.set('ot.dockVol', m);
      call('set_media_volume', { target: 'dock', volume: v }, { silent: true });
    };
    dom.dockOpenTab.onclick = () => { call('new_tab', { url: site.url }); closeDock(true); };
    requestAnimationFrame(syncNativeDock);
  }

  function bindDockResizer() {
    let drag = null;
    dom.dockResizer.addEventListener('pointerdown', (e) => {
      drag = { x: e.clientX, w: state.dock.width };
      dom.dockResizer.classList.add('dragging');
      dom.dockResizer.setPointerCapture(e.pointerId);
    });
    dom.dockResizer.addEventListener('pointermove', (e) => {
      if (!drag) return;
      const max = Math.min(window.innerWidth * 0.5, 560);
      state.dock.width = Math.max(280, Math.min(max, drag.w + (e.clientX - drag.x)));
      dom.dock.style.width = state.dock.width + 'px';
      document.documentElement.style.setProperty('--dock-w', state.dock.width + 'px');
      scheduleLayout();
    });
    dom.dockResizer.addEventListener('pointerup', () => {
      if (!drag) return;
      drag = null;
      dom.dockResizer.classList.remove('dragging');
      store.set('ot.dockW', state.dock.width);
    });
  }

  /* ------------------------------------------------------------------
     New tab page: speed dial + wallpaper
     ------------------------------------------------------------------ */
  /* Tray menu: quick-access sites and labels in the UI language. */
  let trayTimer = 0;
  function syncTray() {
    clearTimeout(trayTimer);
    trayTimer = setTimeout(() => call('tray_update', {
      labels: { open: t('Открыть Otterium'), newTab: t('Новая вкладка'), settings: t('Настройки'), passwords: t('Менеджер паролей'), exit: t('Выйти из Otterium') },
      sites: state.speedDial.map(s => ({ title: s.title || hostLabel(s.url) || s.url, url: s.url })),
    }, { silent: true }), 300);
  }

  function renderSpeedDial() {
    syncTray();
    dom.speedDial.replaceChildren();
    const empty = !state.speedDial.length;
    dom.speedDial.classList.toggle('empty', empty);
    const head = $('.shortcuts-head');
    if (head) head.classList.toggle('hidden', empty);
    for (const site of state.speedDial) {
      const a = el('a', 'speed-tile');
      a.href = '#';
      a.title = `${site.title || hostLabel(site.url)}\n${site.url}\n${t('ПКМ — изменить')}`;
      a.append(siteIcon('speed-icon', site.url, faviconLetter(site.url)),
        el('span', 'speed-label', site.title || hostLabel(site.url)));
      a.onclick = (e) => { e.preventDefault(); navigate(site.url); };
      a.oncontextmenu = (e) => { e.preventDefault(); openTileModal(site); };
      dom.speedDial.appendChild(a);
    }
    const add = el('a', 'speed-tile speed-tile-add');
    add.href = '#';
    add.title = t('Добавить сайт');
    add.innerHTML = '<div class="speed-icon"><svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg></div><span class="speed-label"></span>';
    add.querySelector('.speed-label').textContent = t('Добавить');
    add.onclick = (e) => { e.preventDefault(); openTileModal(null); };
    dom.speedDial.appendChild(add);
  }

  /* Add or edit a quick-access tile: name (shown under the icon) + link. */
  function normalizeSiteUrl(raw) {
    let url = String(raw || '').trim();
    if (!url) return null;
    if (!/^https?:\/\//i.test(url)) url = 'https://' + url;
    try { const u = new URL(url); return u.hostname.includes('.') || u.hostname === 'localhost' ? u.href : null; } catch { return null; }
  }
  /* Themed replacement for window.confirm(). Resolves true on OK. */
  function askConfirm(title, okLabel = 'OK', text = '', cancelLabel = '') {
    return new Promise((resolve) => {
      const node = $('#tmpl-confirm').content.firstElementChild.cloneNode(true);
      if (window.OT_I18N) window.OT_I18N.translate(node);
      if (cancelLabel) node.querySelector('.confirm-cancel').textContent = cancelLabel;
      node.querySelector('h3').textContent = title;
      const p = node.querySelector('.confirm-text');
      p.textContent = text; p.classList.toggle('hidden', !text);
      const ok = node.querySelector('.confirm-ok');
      ok.textContent = okLabel;
      document.body.appendChild(node);
      call('set_overlay', { open: true }, { silent: true });
      // Another window (the password manager) may still be open underneath.
      const done = (v) => { node.remove(); if (!document.querySelector('.modal-backdrop')) call('set_overlay', { open: false }, { silent: true }); resolve(v); };
      ok.onclick = () => done(true);
      node.querySelector('.confirm-cancel').onclick = () => done(false);
      node.onclick = (e) => { if (e.target === node) done(false); };
      node.addEventListener('keydown', (e) => {
        if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); done(false); }
        if (e.key === 'Enter') { e.preventDefault(); done(true); }
      });
      ok.focus();
    });
  }

  function openTileModal(site) {
    const node = $('#tmpl-tile').content.firstElementChild.cloneNode(true);
    const name = node.querySelector('#tile-name');
    const link = node.querySelector('#tile-url');
    const del = node.querySelector('#tile-delete');
    node.querySelector('h3').textContent = site ? t('Изменить сайт') : t('Добавить сайт');
    node.querySelector('#tile-save').textContent = site ? t('Сохранить') : t('Добавить');
    del.classList.toggle('hidden', !site);
    if (site) { name.value = site.title || ''; link.value = site.url; }
    document.body.appendChild(node);
    call('set_overlay', { open: true }, { silent: true });
    const close = () => { node.remove(); call('set_overlay', { open: false }, { silent: true }); };
    const save = () => {
      const url = normalizeSiteUrl(link.value);
      if (!url) { link.classList.add('invalid'); link.focus(); toast(t('Введите адрес сайта, например youtube.com'), true); return; }
      const title = name.value.trim() || hostLabel(url);
      if (state.speedDial.some(s => s.url === url && s !== site)) { toast(t('Этот сайт уже есть в быстром доступе')); return; }
      if (site) Object.assign(site, { title, url });
      else state.speedDial.push({ id: uid(), title, url });
      store.set('ot.speedDial', state.speedDial);
      renderSpeedDial();
      close();
    };
    node.querySelector('.modal-close').onclick = close;
    node.querySelector('#tile-cancel').onclick = close;
    node.querySelector('#tile-save').onclick = save;
    del.onclick = () => {
      state.speedDial = state.speedDial.filter(s => s.id !== site.id);
      store.set('ot.speedDial', state.speedDial);
      renderSpeedDial();
      close();
    };
    node.onclick = (e) => { if (e.target === node) close(); };
    node.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') { e.stopPropagation(); close(); }
      if (e.key === 'Enter') { e.preventDefault(); save(); }
    });
    link.oninput = () => link.classList.remove('invalid');
    (site ? link : name).focus();
  }

  function applyWallpaper() {
    const w = typeof state.wallpaper === 'string' ? state.wallpaper : null;
    const isVideo = !!w && w.startsWith('data:video/');
    if (w && !isVideo) {
      dom.startBg.style.backgroundImage = `url("${w}")`;
      dom.startBg.classList.add('custom');
    } else {
      dom.startBg.style.backgroundImage = '';
      dom.startBg.classList.remove('custom');
    }
    if (isVideo) {
      dom.startBgVideo.src = w;
      dom.startBgVideo.classList.remove('hidden');
      safe(dom.startBgVideo.play());
    } else {
      try { dom.startBgVideo.pause(); } catch {}
      dom.startBgVideo.removeAttribute('src');
      dom.startBgVideo.classList.add('hidden');
    }
    dom.start.classList.toggle('has-wallpaper', !!w);
  }
  function pickWallpaper() { dom.wallpaperInput.click(); }
  function clearWallpaper() {
    state.wallpaper = null;
    store.set('ot.wallpaper', null);
    applyWallpaper();
    toast(t('Фон сброшен'));
  }
  function setWallpaperFromFile(file) {
    if (!file) return;
    if (file.size > 12 * 1024 * 1024) { toast(t('Файл больше 12 МБ — выберите файл поменьше'), true); return; }
    const reader = new FileReader();
    reader.onload = () => {
      state.wallpaper = String(reader.result || '');
      const saved = store.set('ot.wallpaper', state.wallpaper);
      applyWallpaper();
      toast(saved ? t('Фон обновлён') : t('Фон применён, но не сохранится после перезапуска'), !saved);
    };
    reader.onerror = () => toast(t('Не удалось прочитать файл'), true);
    reader.readAsDataURL(file);
  }
  /* The pencil on the start page opens a small menu: change or reset. */
  function closeWallpaperMenu() { $('#wallpaper-menu')?.remove(); }
  function toggleWallpaperMenu() {
    if ($('#wallpaper-menu')) return closeWallpaperMenu();
    const menu = el('div', 'popover-menu');
    menu.id = 'wallpaper-menu';
    menu.setAttribute('role', 'menu');
    const item = (text, icon, fn, disabled) => {
      const b = el('button', 'popover-item');
      b.type = 'button';
      b.setAttribute('role', 'menuitem');
      b.innerHTML = `${icon}<span>${esc(text)}</span>`;
      b.disabled = !!disabled;
      b.onclick = () => { closeWallpaperMenu(); fn(); };
      return b;
    };
    menu.append(
      item(t('Сменить фон…'), '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="3"/><circle cx="9" cy="10" r="1.6"/><path d="m21 16-5-5-9 9"/></svg>', pickWallpaper),
      item(t('Сбросить по умолчанию'), '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12a9 9 0 1 0 3-6.7"/><path d="M3 4v5h5"/></svg>', clearWallpaper, !state.wallpaper),
    );
    dom.start.appendChild(menu);
    setTimeout(() => document.addEventListener('pointerdown', function off(e) {
      if (!menu.contains(e.target) && e.target !== dom.wallpaperBtn && !dom.wallpaperBtn.contains(e.target)) closeWallpaperMenu();
      if (!$('#wallpaper-menu')) document.removeEventListener('pointerdown', off, true);
    }, true), 0);
  }
  function bindWallpaper() {
    dom.wallpaperBtn.onclick = (e) => { e.stopPropagation(); toggleWallpaperMenu(); };
    dom.wallpaperBtn.oncontextmenu = (e) => { e.preventDefault(); toggleWallpaperMenu(); };
    dom.wallpaperInput.onchange = () => {
      setWallpaperFromFile(dom.wallpaperInput.files?.[0]);
      dom.wallpaperInput.value = '';
    };
  }

  /* ------------------------------------------------------------------
     Settings tab
     ------------------------------------------------------------------ */
  const DL_ROUTE_DESC = {
    auto: 'Браузер сам ищет, где быстрее: напрямую или через VPN',
    browser: 'По настройкам VPN, без замеров скорости',
    vpn: 'Файлы всегда качаются через VPN-сервер',
    direct: 'Файлы всегда качаются без VPN',
  };
  let dlDefaultDir = '';
  function renderDownloadSettings(cfg) {
    const route = cfg.downloadRoute || 'auto';
    $('#set-dl-route').value = route;
    $('#set-dl-route-desc').textContent = t(DL_ROUTE_DESC[route] || DL_ROUTE_DESC.auto);
    const dir = cfg.downloadDir || '';
    $('#set-dl-dir').textContent = dir || dlDefaultDir || t('Папка «Загрузки»');
    $('#set-dl-dir').title = dir || dlDefaultDir;
    $('#set-dl-dir-reset').classList.toggle('hidden', !dir);
    $('#set-dl-popup').classList.toggle('on', cfg.downloadPopup !== false);
  }
  function bindDownloadSettings() {
    const save = async (update) => {
      const cfg = await call('update_settings', { update });
      if (cfg) { state.config = cfg; renderDownloadSettings(cfg); }
    };
    call('downloads_default_dir').then(d => { dlDefaultDir = d || ''; renderDownloadSettings(state.config || {}); });
    $('#set-dl-route').onchange = () => save({ downloadRoute: $('#set-dl-route').value });
    $('#set-dl-dir-pick').onclick = async () => {
      const dir = await call('pick_download_dir');
      if (dir) save({ downloadDir: dir });
    };
    $('#set-dl-dir-reset').onclick = () => save({ downloadDir: '' });
    $('#set-dl-popup').onclick = () => save({ downloadPopup: !$('#set-dl-popup').classList.contains('on') });
  }
  /* Traffic rules: site → VPN / direct / block (applied by the local proxy). */
  let trafficRules = [];
  function drawTrafficRules() {
    const box = $('#set-rules');
    box.textContent = '';
    trafficRules.forEach((r, i) => {
      const row = el('div', 'rule-row');
      const input = el('input', 'text-input rule-pattern');
      input.type = 'text'; input.value = r.pattern || ''; input.placeholder = 'example.com'; input.spellcheck = false;
      input.oninput = () => { r.pattern = input.value; };
      const sel = el('select', 'text-input rule-action');
      for (const [v, label] of [['vpn', 'Через VPN'], ['direct', 'Напрямую'], ['block', 'Блокировать']]) {
        const o = el('option'); o.value = v; o.textContent = t(label); sel.append(o);
      }
      sel.value = r.action || 'vpn';
      sel.onchange = () => { r.action = sel.value; };
      const del = el('button', 'icon-btn rule-del');
      del.type = 'button'; del.title = t('Удалить'); del.setAttribute('aria-label', t('Удалить'));
      del.innerHTML = '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"/></svg>';
      del.onclick = () => { trafficRules.splice(i, 1); drawTrafficRules(); };
      row.append(input, sel, del);
      box.append(row);
    });
  }
  async function loadTrafficRules() {
    const tr = await call('traffic_rules', {}, { silent: true });
    if (!tr) return;
    trafficRules = (tr.rules || []).map(r => ({ ...r }));
    $('#set-xray-rules').value = tr.xrayRules || '';
    drawTrafficMode(tr.mode || 'all');
    $('#set-rules-core').classList.toggle('hidden', !!tr.coreInstalled);
    drawTrafficRules();
  }
  function drawTrafficMode(mode) {
    for (const b of document.querySelectorAll('.traffic-mode')) {
      const on = b.dataset.mode === mode;
      b.classList.toggle('on', on);
      b.setAttribute('aria-checked', on ? 'true' : 'false');
    }
    $('#set-traffic-custom').classList.toggle('hidden', mode !== 'custom');
  }
  function bindTrafficRules() {
    loadTrafficRules();
    for (const b of document.querySelectorAll('.traffic-mode')) {
      b.onclick = async () => {
        const mode = b.dataset.mode;
        drawTrafficMode(mode);
        try {
          await call('traffic_rules_set', { mode, rules: trafficRules, xrayRules: $('#set-xray-rules').value }, { rethrow: true, silent: true });
          toast(mode === 'all' ? t('Весь трафик идёт через VPN') : t('Работают ваши правила'));
        } catch (e) {
          // Saved rules with a mistake: keep custom open to fix them.
          drawTrafficMode('custom');
          $('#set-rules-msg').className = 'rules-msg err';
          $('#set-rules-msg').textContent = errText(e);
        }
      };
    }
    $('#set-rule-add').onclick = () => {
      trafficRules.push({ pattern: '', action: 'vpn' });
      drawTrafficRules();
      const all = document.querySelectorAll('#set-rules .rule-pattern');
      if (all.length) all[all.length - 1].focus();
    };
    $('#set-rules-save').onclick = async () => {
      const msg = $('#set-rules-msg');
      msg.className = 'rules-msg';
      try {
        await call('traffic_rules_set', { mode: 'custom', rules: trafficRules, xrayRules: $('#set-xray-rules').value }, { rethrow: true, silent: true });
        msg.textContent = t('Сохранено, правила уже работают');
        await loadTrafficRules();
      } catch (e) {
        msg.classList.add('err');
        msg.textContent = errText(e);
      }
    };
  }
  function renderSettingsView() {
    const cfg = state.config || {};
    const provider = cfg.searchProvider || 'google';
    dom.setProvider.value = provider;
    dom.setCustomSearch.value = cfg.customSearchUrl || '';
    dom.setCustomWrap.classList.toggle('hidden', provider !== 'custom');
    dom.setRestore.classList.toggle('on', !!cfg.restoreSession);
    $('#set-pw-offer').classList.toggle('on', cfg.offerPasswords !== false);
    renderDownloadSettings(cfg);
    for (const node of dom.versions) node.textContent = state.version || '';
  }
  /* Otterium Dark / Otterium Light. The menu view reads the same key when it opens. */
  function applyTheme(theme) {
    theme = theme === 'light' ? 'light' : 'dark';
    document.documentElement.dataset.theme = theme;
    document.querySelectorAll('#set-theme button').forEach(b => {
      const on = b.dataset.theme === theme;
      b.classList.toggle('on', on);
      b.setAttribute('aria-checked', String(on));
    });
    return theme;
  }
  /* Furry mode: art over the new-tab background; the picture follows the theme (CSS). */
  function applyFurry(on) {
    $('#start-furry').classList.toggle('hidden', !on);
    const t = $('#set-furry');
    t.classList.toggle('on', on);
    t.setAttribute('aria-checked', String(on));
    return on;
  }
  /* Interface animations (tabs, menus, panels, windows). Stored like the theme. */
  /* Size of the whole interface, 50-500%. Changes apply when the slider is
     let go (each step relays out every page view). */
  async function applyUiZoom(pct) {
    const z = await call('set_ui_zoom', { zoom: pct / 100 }, { silent: true });
    if (z == null) return;
    lastH = 0; lastLeft = 0; nativeDockRect = '';
    setTimeout(() => { reportLayout(); scheduleLayout(); }, 60);
  }
  function bindUiZoom() {
    const range = $('#set-ui-zoom'), val = $('#set-ui-zoom-val');
    if (!range) return;
    const show = (p) => { range.value = p; val.textContent = p + '%'; };
    show(store.get('ot.uiZoom', 100));
    range.oninput = () => { val.textContent = range.value + '%'; };
    range.onchange = () => { const p = Number(range.value); store.set('ot.uiZoom', p); applyUiZoom(p); };
    $('#set-ui-zoom-reset').onclick = () => { show(100); store.set('ot.uiZoom', 100); applyUiZoom(100); };
  }

  function applyMotion(on) {
    if (on) delete document.documentElement.dataset.motion;
    else document.documentElement.dataset.motion = 'off';
    const b = $('#set-motion');
    b.classList.toggle('on', on);
    b.setAttribute('aria-checked', String(on));
    return on;
  }
  /* Interface language: the list of all languages; choosing one reloads the UI. */
  function bindLanguage() {
    const I = window.OT_I18N;
    const btn = $('#lang-current'), pop = $('#lang-pop'), input = $('#lang-search'), list = $('#lang-list');
    if (!I || !btn) return;
    const all = I.langs.slice().sort((a, b) => a[1].localeCompare(b[1], 'en'));
    const current = all.find(l => l[0] === I.code) || ['ru_ru', 'Русский (Россия)'];
    btn.textContent = current[1];
    const norm = (s) => String(s || '').toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '');
    let shown = [], sel = 0;
    const render = () => {
      const q = norm(input.value.trim());
      shown = !q ? all : all.filter(([code, name]) =>
        norm(name).includes(q) || norm(code).includes(q) || norm(I.ruNames[code]).includes(q));
      sel = Math.max(0, shown.findIndex(l => l[0] === I.code));
      list.replaceChildren(...shown.map(([code, name], i) => {
        const o = el('button', 'lang-opt' + (code === I.code ? ' on' : ''));
        o.type = 'button'; o.setAttribute('role', 'option'); o.dataset.code = code;
        o.append(el('span', 'lang-name', name));
        const sub = I.ruNames[code];
        if (sub && I.code === 'ru_ru') o.append(el('span', 'lang-sub', sub));
        o.onclick = () => choose(code);
        o.onmouseenter = () => { sel = i; mark(); };
        return o;
      }));
      if (!shown.length) list.append(el('div', 'lang-empty', t('Ничего не найдено')));
      mark(true);
    };
    const mark = (scroll) => {
      [...list.children].forEach((c, i) => c.classList.toggle('sel', i === sel));
      const it = list.children[sel];
      if (scroll && it) {
        // Scroll only the list, never the settings page.
        if (it.offsetTop < list.scrollTop) list.scrollTop = it.offsetTop;
        else if (it.offsetTop + it.offsetHeight > list.scrollTop + list.clientHeight) list.scrollTop = it.offsetTop + it.offsetHeight - list.clientHeight;
      }
    };
    const open = (on) => {
      pop.classList.toggle('hidden', !on);
      btn.classList.toggle('open', on);
      if (on) { input.value = ''; render(); input.focus({ preventScroll: true }); }
    };
    const choose = async (code) => {
      open(false);
      if (code === I.code) return;
      store.set('ot.lang', code);
      try { await window.__TAURI__.event.emitTo('menu', 'lang-changed', code); } catch {}
      location.reload();
    };
    btn.onclick = (e) => { e.stopPropagation(); open(pop.classList.contains('hidden')); };
    input.oninput = render;
    input.onkeydown = (e) => {
      if (e.key === 'ArrowDown') { e.preventDefault(); sel = Math.min(shown.length - 1, sel + 1); mark(true); }
      else if (e.key === 'ArrowUp') { e.preventDefault(); sel = Math.max(0, sel - 1); mark(true); }
      else if (e.key === 'Enter') { e.preventDefault(); if (shown[sel]) choose(shown[sel][0]); }
      else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); open(false); btn.focus(); }
    };
    document.addEventListener('mousedown', (e) => { if (!$('#lang-picker').contains(e.target)) open(false); });
  }

  /* Support bot in Telegram (settings, About). */
  function bindSupport() {
    const a = $('#support-bot');
    if (a) a.onclick = (e) => { e.preventDefault(); call('new_tab', { url: a.href }); };
  }

  /* "Support us" button: only on the new tab page (the page views cover it everywhere else). */
  function bindDonate() {
    const a = $('#donate-btn');
    if (!a) return;
    const icon = a.querySelector('.donate-icon');
    const img = new Image();
    img.alt = ''; img.draggable = false;
    img.onload = () => { if (img.naturalWidth > 16) { icon.replaceChildren(img); icon.classList.add('has-img'); } };
    img.src = 'https://www.google.com/s2/favicons?domain=donationalerts.com&sz=64';
    a.onclick = (e) => { e.preventDefault(); call('new_tab', { url: a.href }); };
  }

  /* Short first-run tour with the otter, in the spirit of other browsers' onboarding. */
  /* Raise TOUR_VER and mark new steps with `since` when something new is
     added: people who already took the tour are shown just what is new. */
  const TOUR_VER = 2;
  const TOUR_STEPS = [
    { since: 1, title: 'Вкладки и адресная строка', text: 'Пишите адрес или запрос — Otterium сам поймёт, что открыть. Ctrl+T — новая вкладка.', target: '.toolbar' },
    { since: 2, title: 'Удобные вкладки', text: 'Перетаскивайте вкладки мышкой. Правый клик — закрепить, дублировать или закрыть другие. Ctrl+Shift+T вернёт закрытую вкладку.', target: '#tabs' },
    { since: 2, title: 'Умная адресная строка', text: 'Посчитает пример, переведёт величины и покажет QR-код ссылки. Ctrl+K — быстрый поиск по всем командам браузера.', target: '#omnibox-form' },
    { since: 1, title: 'Боковая панель', text: 'Закладки, история и ваши сайты — Telegram, WhatsApp, Discord — открываются сбоку и не мешают странице.', target: '#rail' },
    { since: 1, title: 'Быстрый доступ', text: 'Нажмите «Добавить», чтобы вынести любимые сайты на новую вкладку. Правый клик — изменить.', target: '#speed-dial', home: true },
    { since: 2, title: 'Расширения', text: 'Пазл — ваши расширения. Закрепите нужные на панели: они открываются окошком прямо под кнопкой.', target: '#btn-ext' },
    { since: 2, title: 'Загрузки', text: 'Пропал интернет или выключили свет — файл докачается с того же места. Браузер сам выбирает самый быстрый путь для загрузки.', target: '#btn-dl' },
    { since: 2, title: 'Otterium VPN', text: 'Свой VPN только для браузера: включается одной кнопкой и не трогает другие программы.', target: '#btn-vpn' },
    { since: 2, title: 'Музыка и видео', text: 'Когда на сайте играет звук, плеер можно вынести в маленькое окошко поверх всех окон и управлять им оттуда.' },
    { since: 1, title: 'Меню и настройки', text: 'Через «…» — всё остальное: тема, язык, фон, фурри-мод и очистка данных.', target: '#btn-menu' },
    { since: 2, title: 'Для опытных', text: 'В настройках можно выбрать путь для загрузок и задать свои правила трафика: какой сайт через VPN, какой напрямую, а какой блокировать.' },
  ];
  /* What's new since the tour this person saw (nothing: no tour). */
  function tourNews() {
    if (!store.get('ot.tourDone', false)) return [];
    const seen = store.get('ot.tourVer', 1);
    return TOUR_STEPS.filter(s => s.since > seen);
  }
  function startTour(onlyNew = false) {
    if (document.querySelector('.tour')) return;
    const steps = onlyNew ? [
      { title: 'Что нового в Otterium', text: 'Привет! Пока вас не было, в браузере появилось новое. Покажу коротко.', next: 'Показать' },
      ...tourNews(),
      { title: 'Вот и всё!', text: 'Полное обучение можно пройти ещё раз в настройках.', next: 'Готово' },
    ] : [
      { title: 'Добро пожаловать в Otterium!', text: 'Привет! Я выдра-проводник. Покажу, что тут где — это займёт минуту.', next: 'Начать' },
      ...TOUR_STEPS,
      { title: 'Всё готово!', text: 'Приятного сёрфинга. Обучение можно пройти ещё раз в настройках.', next: 'Готово' },
    ];
    const node = $('#tmpl-tour').content.firstElementChild.cloneNode(true);
    if (window.OT_I18N) window.OT_I18N.translate(node);
    const spot = node.querySelector('.tour-spot'), card = node.querySelector('.tour-card');
    const dots = node.querySelector('.tour-dots');
    steps.forEach(() => dots.append(el('span', 'tour-dot')));
    document.body.appendChild(node);
    call('set_overlay', { open: true }, { silent: true });
    let i = 0;
    const finish = () => {
      const first = !store.get('ot.tourDone', false);
      store.set('ot.tourDone', true);
      store.set('ot.tourVer', TOUR_VER);
      node.remove();
      window.removeEventListener('resize', place);
      call('set_overlay', { open: false }, { silent: true });
      if (first) setTimeout(maybeAskDefaultBrowser, 700);
    };
    const place = () => {
      const s = steps[i];
      const target = s.target && document.querySelector(s.target);
      const r = target && target.getBoundingClientRect();
      if (!r || !r.width) {
        spot.classList.add('hidden');
        card.style.left = `${(innerWidth - card.offsetWidth) / 2}px`;
        card.style.top = `${(innerHeight - card.offsetHeight) / 2}px`;
        return;
      }
      const pad = 6;
      spot.classList.remove('hidden');
      Object.assign(spot.style, { left: `${r.left - pad}px`, top: `${r.top - pad}px`, width: `${r.width + pad * 2}px`, height: `${r.height + pad * 2}px` });
      const cw = card.offsetWidth, ch = card.offsetHeight;
      let x = r.left + r.width / 2 - cw / 2, y = r.bottom + 16;
      if (r.width > innerWidth * 0.6) x = r.left + 24;
      if (r.right + cw + 24 < innerWidth && r.height > innerHeight * 0.5) { x = r.right + 18; y = r.top + 40; }
      if (y + ch > innerHeight - 12) y = Math.max(12, r.top - ch - 16);
      card.style.left = `${Math.min(Math.max(12, x), innerWidth - cw - 12)}px`;
      card.style.top = `${y}px`;
    };
    const show = () => {
      const s = steps[i];
      if (s.home && state.nav.url) { /* the quick access tiles live on the new tab page */
        const tile = document.querySelector('#speed-dial');
        if (!tile || !tile.getBoundingClientRect().width) { i++; return show(); }
      }
      node.querySelector('.tour-step').textContent = (i > 0 && i < steps.length - 1) ? t('{n} из {total}', { n: i, total: steps.length - 2 }) : '';
      node.querySelector('.tour-title').textContent = t(s.title);
      node.querySelector('.tour-text').textContent = t(s.text);
      node.querySelector('.tour-next').textContent = t(s.next || 'Далее');
      node.querySelector('.tour-skip').classList.toggle('hidden', i === steps.length - 1);
      [...dots.children].forEach((d, n) => d.classList.toggle('on', n === i));
      card.classList.remove('pop'); void card.offsetWidth; card.classList.add('pop');
      place();
    };
    node.querySelector('.tour-next').onclick = () => { if (++i >= steps.length) finish(); else show(); };
    node.querySelector('.tour-skip').onclick = finish;
    node.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') { e.stopPropagation(); finish(); }
      if (e.key === 'Enter' || e.key === 'ArrowRight') { e.preventDefault(); node.querySelector('.tour-next').click(); }
    });
    window.addEventListener('resize', place);
    show();
    node.querySelector('.tour-next').focus();
  }

  /* Default browser. Windows only lets the user pick it in Settings, so we
     open that page and re-check when they come back to the window. */
  async function refreshDefaultBrowser() {
    const on = await call('default_browser_status', {}, { silent: true }) === true;
    $('#set-default-on').classList.toggle('hidden', !on);
    $('#set-default').classList.toggle('hidden', on);
    return on;
  }
  async function makeDefaultBrowser() {
    if (await call('make_default_browser') !== null) toast(t('Выберите Otterium в открывшемся окне Windows'));
  }
  async function maybeAskDefaultBrowser() {
    if (Date.now() < store.get('ot.defaultSnooze', 0)) return;
    if (document.querySelector('.tour, .modal-backdrop')) return;
    if (await refreshDefaultBrowser()) return;
    const yes = await askConfirm(
      t('Сделать Otterium браузером по умолчанию?'), t('Сделать по умолчанию'),
      t('Ссылки из Telegram, почты и других программ будут открываться в Otterium.'), t('Не сейчас'));
    if (yes) makeDefaultBrowser();
    else store.set('ot.defaultSnooze', Date.now() + 14 * 864e5);
  }

  /* Updates: each new version is offered once ("Update" or "Skip"). */
  async function checkForUpdate(tries = 0) {
    if (store.get('ot.autoUpdate', true) === false) return;
    const info = await call('check_update', {}, { silent: true });
    if (!info || store.get('ot.updateOffered', '') === info.version) return;
    if (document.querySelector('.tour, .modal-backdrop')) {
      if (tries < 20) setTimeout(() => checkForUpdate(tries + 1), 15000);
      return;
    }
    store.set('ot.updateOffered', info.version);
    const yes = await askConfirm(
      t('Доступна новая версия Otterium {v}', { v: info.version }), t('Обновить'),
      t('Обновление скачается и установится само, браузер перезапустится.'), t('Пропустить'));
    if (!yes) return;
    toast(t('Скачиваю обновление…'));
    await call('install_update', { url: info.url });
  }

  /* Settings → About: check for updates by hand and install. */
  let updateFound = null;
  function setUpdateStatus(text, kind = '') {
    const s = $('#update-status');
    s.textContent = text;
    s.className = 'setting-desc' + (kind ? ' update-' + kind : '');
  }
  async function manualUpdateCheck() {
    const btn = $('#update-check');
    const inst = $('#update-install');
    btn.disabled = true;
    inst.classList.add('hidden');
    btn.textContent = t('Проверяю…');
    setUpdateStatus(t('Проверяю…'));
    let info = null, failed = '';
    try { info = await call('check_update', {}, { rethrow: true, silent: true }); } catch (e) { failed = String(e || ''); }
    btn.disabled = false;
    btn.textContent = t('Проверить');
    updateFound = info || null;
    if (failed) return setUpdateStatus(t('Не удалось проверить обновления: нет связи с GitHub'), 'error');
    if (!info) return setUpdateStatus(t('У вас последняя версия'), 'ok');
    setUpdateStatus(t('Доступна новая версия Otterium {v}', { v: info.version }), 'new');
    inst.classList.remove('hidden');
  }
  async function manualUpdateInstall() {
    if (!updateFound) return;
    const inst = $('#update-install');
    const btn = $('#update-check');
    inst.disabled = btn.disabled = true;
    inst.textContent = t('Скачиваю обновление…');
    setUpdateStatus(t('Обновление скачается и установится само, браузер перезапустится.'));
    try {
      await call('install_update', { url: updateFound.url }, { rethrow: true, silent: true });
    } catch (e) {
      inst.disabled = btn.disabled = false;
      inst.textContent = t('Установить');
      setUpdateStatus(t('Не удалось скачать обновление'), 'error');
    }
  }
  function bindUpdates() {
    $('#update-check').onclick = manualUpdateCheck;
    $('#update-install').onclick = manualUpdateInstall;
    const auto = $('#set-autoupdate');
    auto.classList.toggle('on', store.get('ot.autoUpdate', true) !== false);
    auto.onclick = () => {
      const on = !auto.classList.contains('on');
      auto.classList.toggle('on', on);
      store.set('ot.autoUpdate', on);
    };
  }

  function bindTheme() {
    bindLanguage();
    $('#set-default').onclick = makeDefaultBrowser;
    window.addEventListener('focus', () => refreshDefaultBrowser());
    refreshDefaultBrowser();
    applyTheme(store.get('ot.theme', 'dark'));
    applyFurry(store.get('ot.furry', false) === true);
    bindDonate();
    $('#set-tour').onclick = () => startTour();
    $('#set-furry').onclick = () => store.set('ot.furry', applyFurry(!$('#set-furry').classList.contains('on')));
    applyMotion(store.get('ot.motion', true) !== false);
    bindUiZoom();
    $('#set-motion').onclick = () => store.set('ot.motion', applyMotion(!$('#set-motion').classList.contains('on')));
    bindUpdates();
    document.querySelectorAll('#set-theme button').forEach(b => {
      b.onclick = () => store.set('ot.theme', applyTheme(b.dataset.theme));
    });
  }

  function bindSettings() {
    bindTheme();
    dom.setProvider.onchange = async () => {
      const provider = dom.setProvider.value;
      dom.setCustomWrap.classList.toggle('hidden', provider !== 'custom');
      const cfg = await call('update_settings', { update: { searchProvider: provider } });
      if (cfg) state.config = cfg;
      updateStartPlaceholder();
    };
    dom.setCustomSearch.onchange = async () => {
      const cfg = await call('update_settings', { update: { customSearchUrl: dom.setCustomSearch.value.trim() } });
      if (cfg) state.config = cfg;
    };
    bindDownloadSettings();
    bindTrafficRules();
    dom.setRestore.onclick = async () => {
      const on = !dom.setRestore.classList.contains('on');
      dom.setRestore.classList.toggle('on', on);
      const cfg = await call('update_settings', { update: { restoreSession: on } });
      if (cfg) state.config = cfg;
    };
    dom.setClearHistory.onclick = async () => {
      if (!(await askConfirm(t('Очистить историю посещений?'), t('Очистить'), t('Вся история посещений будет удалена с этого компьютера.')))) return;
      await call('history_clear');
      toast(t('История очищена'));
    };
    dom.setClearData.onclick = async () => {
      if (!(await askConfirm(t('Очистить данные сайтов?'), t('Очистить'), t('Cookies и кэш будут удалены, из сайтов придётся выйти. Закладки, панели и фон останутся.')))) return;
      // The browser's own data (bookmarks, panels, wallpaper) lives in the same
      // profile: keep it across the wipe.
      const keep = {};
      for (let i = 0; i < localStorage.length; i++) {
        const k = localStorage.key(i);
        if (k && k.startsWith('ot.')) keep[k] = localStorage.getItem(k);
      }
      await call('clear_browsing_data');
      for (const [k, v] of Object.entries(keep)) { try { localStorage.setItem(k, v); } catch {} }
      toast(t('Данные сайтов очищены'));
    };
    dom.setWallpaper.onclick = pickWallpaper;
    dom.setWallpaperReset.onclick = clearWallpaper;
    $$('.settings-nav a[data-scroll]').forEach(a => {
      a.onclick = (e) => {
        e.preventDefault();
        const target = document.getElementById(a.dataset.scroll);
        if (target) target.scrollIntoView({ behavior: 'smooth', block: 'start' });
      };
    });
  }

  /* ------------------------------------------------------------------
     Find bar
     ------------------------------------------------------------------ */
  function openFind() {
    state.findOpen = true;
    dom.findbar.classList.remove('hidden');
    dom.findInput.focus();
    dom.findInput.select();
    scheduleLayout();
  }
  function closeFind(clearSelection = true) {
    if (!state.findOpen && dom.findbar.classList.contains('hidden')) return;
    state.findOpen = false;
    dom.findbar.classList.add('hidden');
    if (clearSelection) call('eval_js', { js: 'try{window.getSelection().removeAllRanges()}catch(e){}' }, { silent: true });
    scheduleLayout();
  }
  function runFind(forward = true) {
    const query = dom.findInput.value.trim();
    if (!query) return;
    call('find_in_page', { query, backwards: !forward }, { silent: true });
  }
  function bindFind() {
    dom.findInput.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') { e.preventDefault(); runFind(!e.shiftKey); }
      if (e.key === 'Escape') { e.preventDefault(); closeFind(); }
    });
    dom.findPrev.onclick = () => runFind(false);
    dom.findNext.onclick = () => runFind(true);
    dom.findClose.onclick = () => closeFind();
  }

  /* ------------------------------------------------------------------
     Add-site modal
     ------------------------------------------------------------------ */
  function openAddSiteModal() {
    const tpl = $('#tmpl-add-site');
    const node = tpl.content.firstElementChild.cloneNode(true);
    document.body.appendChild(node);
    // Page views are drawn above the chrome, hide them while the modal is open.
    call('set_overlay', { open: true }, { silent: true });
    const close = () => { node.remove(); call('set_overlay', { open: false }, { silent: true }); };
    node.addEventListener('keydown', (e) => { if (e.key === 'Escape') { e.stopPropagation(); close(); } });
    node.querySelector('.modal-close').onclick = close;
    node.onclick = (e) => { if (e.target === node) close(); };
    const presets = node.querySelector('#preset-sites');
    for (const p of PRESET_SITES) {
      const b = el('button', 'preset-site');
      b.type = 'button';
      // Real site icon; the coloured letters stay only as a fallback.
      const icon = siteIcon('preset-icon', p.url, p.icon);
      icon.style.background = p.color + '22';
      icon.style.color = p.color === '#ffffff' ? '#ddd' : p.color;
      b.append(icon, el('span', '', p.name));
      b.onclick = () => { addRailSite({ name: p.name, url: p.url, icon: p.icon, color: p.color }); close(); };
      presets.appendChild(b);
    }
    node.querySelector('#custom-site-add').onclick = () => {
      const name = node.querySelector('#custom-site-name').value.trim();
      let url = node.querySelector('#custom-site-url').value.trim();
      if (!url) return toast(t('Введите URL'), true);
      if (!/^https?:\/\//i.test(url)) url = 'https://' + url;
      addRailSite({ name: name || hostLabel(url), url, icon: faviconLetter(url), color: '#8b5cf6' });
      close();
    };
  }
  function addRailSite(site) {
    if (state.railSites.some(s => s.url === site.url)) { toast(t('Сайт уже на панели')); return; }
    state.railSites.push({ id: uid(), ...site });
    store.set('ot.railSites', state.railSites);
    renderRailSites();
    toast(t('Добавлено на панель'));
  }

  /* ------------------------------------------------------------------
     Bindings
     ------------------------------------------------------------------ */
  function bindNav() {
    dom.newTab.onclick = newTab;
    dom.back.onclick = () => call('go_back');
    dom.forward.onclick = () => call('go_forward');
    dom.reload.onclick = () => state.nav.loading ? call('stop_loading') : reloadPage();
    dom.home.onclick = () => call('go_home');
    dom.bookmarkBtn.onclick = toggleBookmark;
    dom.omniboxForm.onsubmit = (e) => { e.preventDefault(); const it = omni.pick(); if (it) omni.run(it); else { omni.hide(); navigate(); } };
    omni.bind();
    bindOmniboxMenu();
    dom.omnibox.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') { dom.omnibox.value = displayUrl(state.nav.url); dom.omnibox.blur(); }
    });
    dom.omnibox.addEventListener('focus', () => dom.omnibox.select());
    dom.startForm.onsubmit = (e) => {
      e.preventDefault();
      const pick = startSuggest.current();
      const value = dom.startInput.value;
      startSuggest.hide();
      dom.startInput.value = '';
      navigate(pick || value);
    };
    startSuggest.bind();
  }

  /* New tab search: earlier searches and pages from history, then what the
     search engine suggests. The typed part stays plain, the rest is bold. */
  const startSuggest = (() => {
    let box = null, items = [], sel = -1, seq = 0, timer = 0;
    const SEARCH_PARAM = { 'google.': 'q', 'yandex.': 'text', 'duckduckgo.com': 'q', 'bing.com': 'q', 'ya.ru': 'text' };
    const searchOf = (url) => {
      try {
        const u = new URL(url);
        const key = Object.keys(SEARCH_PARAM).find(k => u.hostname.includes(k));
        if (!key || (!/search/.test(u.pathname) && key !== 'duckduckgo.com')) return '';
        return (u.searchParams.get(SEARCH_PARAM[key]) || '').trim();
      } catch { return ''; }
    };
    const hide = () => { if (box) box.classList.add('hidden'); items = []; sel = -1; };
    const current = () => (sel >= 0 && items[sel]) ? items[sel].go : '';
    const mark = (text, q) => {
      const frag = document.createDocumentFragment();
      const i = text.toLowerCase().indexOf(q.toLowerCase());
      if (i < 0) { frag.appendChild(el('b', '', text)); return frag; }
      if (i > 0) frag.appendChild(el('b', '', text.slice(0, i)));
      frag.appendChild(document.createTextNode(text.slice(i, i + q.length)));
      if (i + q.length < text.length) frag.appendChild(el('b', '', text.slice(i + q.length)));
      return frag;
    };
    const ICON_CLOCK = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/></svg>';
    const ICON_SEARCH = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="11" cy="11" r="6.5"/><path d="M20 20l-4.2-4.2"/></svg>';
    const draw = (q) => {
      if (!box) return;
      box.replaceChildren();
      if (!items.length) { box.classList.add('hidden'); return; }
      items.forEach((it, i) => {
        const row = el('div', 'start-suggest-row' + (i === sel ? ' active' : ''));
        row.setAttribute('role', 'option');
        if (it.kind === 'page') {
          row.appendChild(siteIcon('start-suggest-icon site', it.go, faviconLetter(it.go)));
          const text = el('div', 'start-suggest-text');
          text.append(el('span', 'start-suggest-title', it.title || it.go), el('span', 'start-suggest-url', hostLabel(it.go)));
          row.appendChild(text);
        } else {
          const ic = el('span', 'start-suggest-icon'); ic.innerHTML = it.kind === 'past' ? ICON_CLOCK : ICON_SEARCH;
          const text = el('div', 'start-suggest-text');
          text.appendChild(mark(it.go, q));
          row.append(ic, text);
        }
        row.onmousedown = (e) => { e.preventDefault(); sel = i; dom.startForm.requestSubmit(); };
        row.onmouseenter = () => { sel = i; box.querySelectorAll('.start-suggest-row').forEach((r, k) => r.classList.toggle('active', k === i)); };
        box.appendChild(row);
      });
      box.classList.remove('hidden');
    };
    const update = async () => {
      const q = dom.startInput.value.trim();
      const my = ++seq;
      if (!q) { hide(); return; }
      const hist = (await call('history_list', { query: q, limit: 60 }, { silent: true })) || [];
      if (my !== seq) return;
      const seen = new Set();
      const past = [], pages = [];
      for (const h of hist) {
        const sq = searchOf(h.url);
        if (sq) {
          const k = sq.toLowerCase();
          if (k.includes(q.toLowerCase()) && !seen.has(k)) { seen.add(k); past.push({ kind: 'past', go: sq }); }
        } else if (/^https?:/.test(h.url) && !seen.has(h.url)) {
          seen.add(h.url); pages.push({ kind: 'page', go: h.url, title: h.title });
        }
      }
      items = [...past.slice(0, 3), ...pages.slice(0, 2)];
      sel = -1;
      draw(q);
      const online = (await call('search_suggest', { query: q }, { silent: true })) || [];
      if (my !== seq) return;
      for (const sug of online) {
        const k = sug.toLowerCase();
        if (seen.has(k)) continue;
        seen.add(k);
        items.push({ kind: 'online', go: sug });
        if (items.length >= 10) break;
      }
      draw(q);
    };
    const move = (d) => {
      if (!items.length) return;
      sel = sel + d;
      if (sel < -1) sel = items.length - 1;
      if (sel >= items.length) sel = -1;
      box.querySelectorAll('.start-suggest-row').forEach((r, k) => r.classList.toggle('active', k === sel));
    };
    const bind = () => {
      box = el('div', 'start-suggest hidden');
      box.setAttribute('role', 'listbox');
      dom.startForm.appendChild(box);
      dom.startInput.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(update, 120); });
      dom.startInput.addEventListener('keydown', (e) => {
        if (e.key === 'ArrowDown') { e.preventDefault(); move(1); }
        else if (e.key === 'ArrowUp') { e.preventDefault(); move(-1); }
        else if (e.key === 'Escape' && items.length) { e.preventDefault(); hide(); }
      });
      dom.startInput.addEventListener('blur', () => setTimeout(hide, 100));
      dom.startInput.addEventListener('focus', () => { if (dom.startInput.value.trim()) update(); });
    };
    return { bind, hide, current };
  })();



  /* ------------------------------------------------------------------
     Downloads: toolbar button with a progress ring, list in the panel.
     ------------------------------------------------------------------ */
  let downloads = [];
  /** How a download goes: "напрямую" or "через VPN · Германия". */
  const dlRoute = (d) => {
    if (!d.route) return '';
    if (d.route === 'direct') return t('напрямую');
    let land = '';
    try { if (d.country) land = new Intl.DisplayNames([document.documentElement.lang || 'ru'], { type: 'region' }).of(d.country.toUpperCase()) || ''; } catch {}
    return t('через VPN') + (land ? ' · ' + land : '');
  };
  const fmtBytes = (n) => {
    if (!(n > 0)) return '0 ' + t('Б');
    const u = [t('Б'), t('КБ'), t('МБ'), t('ГБ')];
    let i = 0; while (n >= 1024 && i < u.length - 1) { n /= 1024; i++; }
    return `${n >= 100 || i === 0 ? Math.round(n) : n.toFixed(1).replace('.', ',')} ${u[i]}`;
  };
  function drawDownloadButton() {
    const b = $('#btn-dl');
    if (!b) return;
    b.classList.toggle('hidden', !downloads.length);
    const live = downloads.filter(d => d.state === 'progress' || d.state === 'waiting');
    const total = live.reduce((s, d) => s + Math.max(0, d.total), 0);
    const got = live.reduce((s, d) => s + d.received, 0);
    b.classList.toggle('busy', live.length > 0);
    b.style.setProperty('--p', live.length ? (total > 0 ? Math.min(1, got / total) : 0.15) : 0);
    b.title = live.length ? `${t('Загрузки')}: ${live.length} · ${fmtBytes(got)}${total > 0 ? ' / ' + fmtBytes(total) : ''}` : t('Загрузки');
  }
  function onDownloads(list) {
    downloads = Array.isArray(list) ? list : [];
    drawDownloadButton();
    refreshDownloadsMenu();
    if (state.dock.open && state.dock.type === 'panel' && state.dock.panel === 'downloads') renderDownloadsDock();
  }
  function renderDownloadsDock() {
    setDockHeader(t('Загрузки'), '↓', false);
    dom.dockBody.classList.remove('web');
    const wrap = el('div', 'dock-list');
    if (!downloads.length) wrap.appendChild(el('div', 'dock-empty', t('Загрузок пока нет')));
    const STATE = { done: t('Готово'), failed: t('Ошибка загрузки'), canceled: t('Отменено'), paused: t('Пауза'), waiting: t('Нет интернета — продолжу сам') };
    for (const d of downloads) {
      const row = el('div', 'dl-item ' + d.state);
      const ic = siteIcon('dock-item-icon', d.url, faviconLetter(d.url));
      const text = el('div', 'dock-item-text');
      text.appendChild(el('span', 'dock-item-title', d.name || d.url));
      let sub = d.state === 'failed' && d.error ? d.error : (STATE[d.state] || '');
      if (d.state === 'progress' || d.state === 'paused' || d.state === 'waiting') sub = `${fmtBytes(d.received)}${d.total > 0 ? ' / ' + fmtBytes(d.total) : ''}${d.state !== 'progress' ? ' · ' + STATE[d.state] : (dlRoute(d) ? ' · ' + dlRoute(d) : ' · ' + t('Ищу самый быстрый путь…'))}`;
      else if (d.state === 'done') sub = `${fmtBytes(d.total || d.received)} · ${hostLabel(d.url)}`;
      text.appendChild(el('span', 'dock-item-sub', sub));
      if (d.state === 'progress' || d.state === 'paused' || d.state === 'waiting') {
        const bar = el('div', 'dl-bar'); const fill = el('i');
        fill.style.width = (d.total > 0 ? Math.round(d.received / d.total * 100) : 8) + '%';
        bar.appendChild(fill); text.appendChild(bar);
      }
      const acts = el('div', 'dl-acts');
      const act = (label, svg, a) => { const b = el('button', 'icon-btn dl-act'); b.type = 'button'; b.title = label; b.setAttribute('aria-label', label); b.innerHTML = svg; b.onclick = (e) => { e.stopPropagation(); call('download_action', { id: d.id, action: a }); }; acts.appendChild(b); };
      const PAUSE = SV('<path d="M9 6v12M15 6v12"/>'), PLAY = SV('<path d="M8 5.5v13l10-6.5z"/>'), X = SV('<path d="M6 6l12 12M18 6 6 18"/>'), FOLDER = SV('<path d="M3.5 7.5a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>');
      const RETRY = SV('<path d="M20 11a8 8 0 1 0-2.3 5.7"/><path d="M20 4v7h-7"/>');
      if (d.state === 'progress' || d.state === 'waiting') { act(t('Пауза'), PAUSE, 'pause'); act(t('Отменить'), X, 'cancel'); }
      else if (d.state === 'paused') { act(t('Продолжить'), PLAY, 'resume'); act(t('Отменить'), X, 'cancel'); }
      else { if (d.state === 'done') act(t('Показать в папке'), FOLDER, 'folder'); else act(t('Скачать заново'), RETRY, 'retry'); act(t('Убрать из списка'), X, 'remove'); }
      row.append(ic, text, acts);
      if (d.state === 'done') { row.classList.add('openable'); row.title = t('Открыть файл'); row.onclick = () => call('download_action', { id: d.id, action: 'open' }); }
      row.oncontextmenu = (e) => {
        e.preventDefault();
        showCtx([
          { id: 'open', label: t('Открыть файл'), disabled: d.state !== 'done' },
          { id: 'folder', label: t('Показать в папке'), disabled: d.state !== 'done' },
          { id: 'copy', label: t('Копировать ссылку на файл'), svg: IC.dup },
          { id: 'again', label: t('Скачать заново'), svg: IC.reload },
          { sep: true },
          { id: 'remove', label: t('Убрать из списка'), disabled: d.state === 'progress' || d.state === 'paused' || d.state === 'waiting' },
        ], e.clientX, e.clientY, {
          open: () => call('download_action', { id: d.id, action: 'open' }),
          folder: () => call('download_action', { id: d.id, action: 'folder' }),
          copy: () => copyText(d.url),
          again: () => call('download_action', { id: d.id, action: 'retry' }),
          remove: () => call('download_action', { id: d.id, action: 'remove' }),
        });
      };
      wrap.appendChild(row);
    }
    const body = [el('div', 'dock-section-title', t('Загрузки')), wrap];
    if (downloads.some(d => d.state !== 'progress' && d.state !== 'paused' && d.state !== 'waiting')) {
      const clear = el('button', 'btn btn-sm dl-clear', t('Очистить список'));
      clear.type = 'button';
      clear.onclick = () => call('download_action', { id: 0, action: 'clear' });
      body.push(clear);
    }
    dom.dockBody.replaceChildren(...body);
  }


  /* ------------------------------------------------------------------
     Toolbar dropdowns like Firefox: downloads and extensions.
     ------------------------------------------------------------------ */
  let dropKind = '', dropClosedAt = 0, dropClosedKind = '';
  const SV2 = (d) => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${d}</svg>`;
  const DI = {
    file: SV2('<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5"/>'),
    zip: SV2('<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5M11 6h1M11 9h1M11 12h1M10.5 15h2v2.5h-2z"/>'),
    img: SV2('<rect x="4" y="4" width="16" height="16" rx="2.5"/><circle cx="9.5" cy="9.5" r="1.6"/><path d="m20 15-4.5-4.5L6 20"/>'),
    media: SV2('<rect x="3.5" y="5" width="17" height="14" rx="2.5"/><path d="M10 9.5v5l4.5-2.5z"/>'),
    app: SV2('<rect x="4" y="4" width="16" height="16" rx="3"/><path d="M4 8.5h16M8 13h8M8 16h5"/>'),
    folder: SV2('<path d="M3.5 7.5a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>'),
    pause: SV2('<path d="M9 6v12M15 6v12"/>'),
    play: SV2('<path d="M8 5.5v13l10-6.5z"/>'),
    x: SV2('<path d="M6 6l12 12M18 6 6 18"/>'),
    retry: SV2('<path d="M20 11a8 8 0 1 0-2.3 5.7"/><path d="M20 4v7h-7"/>'),
    dots: SV2('<circle cx="5.5" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="18.5" cy="12" r="1.2"/>'),
    puzzle: SV2('<path d="M10 3.5a2 2 0 0 1 4 0V5h3a1 1 0 0 1 1 1v3h1.5a2 2 0 0 1 0 4H18v4a1 1 0 0 1-1 1h-3.5v-1.5a2 2 0 0 0-4 0V18H6a1 1 0 0 1-1-1v-3.5h1.5a2 2 0 0 0 0-4H5V6a1 1 0 0 1 1-1h4z"/>'),
    gear: SV2('<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/>'),
    trash: SV2('<path d="M4 7h16M10 11v6M14 11v6M6 7l1 12a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-12M9 7V4h6v3"/>'),
    power: SV2('<path d="M12 3v8M6.3 7a8 8 0 1 0 11.4 0"/>'),
  };
  const fileIcon = (name) => {
    const ext = (/\.([a-z0-9]+)$/i.exec(name || '') || [])[1]?.toLowerCase() || '';
    if (/^(zip|rar|7z|tar|gz|xz|bz2)$/.test(ext)) return DI.zip;
    if (/^(png|jpe?g|gif|webp|bmp|svg|ico|avif|heic)$/.test(ext)) return DI.img;
    if (/^(mp4|mkv|webm|avi|mov|mp3|wav|flac|ogg|m4a|aac)$/.test(ext)) return DI.media;
    if (/^(exe|msi|apk|dmg|appx|msix)$/.test(ext)) return DI.app;
    return DI.file;
  };
  function openDrop(kind, btn, items, handlers, opts = {}) {
    const r = btn.getBoundingClientRect();
    showCtx(items, r.right, r.bottom + 6, handlers, { ...opts, right: true });
    dropKind = kind;
    btn.classList.add('active');
  }
  // A click on the button of an open dropdown closes it instead of reopening.
  const justClosed = (kind) => dropClosedKind === kind && Date.now() - dropClosedAt < 300;

  const dlSpeed = {};
  function downloadItems() {
    const handlers = {};
    const items = [];
    const now = Date.now();
    for (const d of downloads.slice(0, 8)) {
      const it = { id: 'd' + d.id, label: d.name || d.url, svg: fileIcon(d.name), actions: [] };
      const size = fmtBytes(d.total > 0 ? d.total : d.received);
      if (d.state === 'progress' || d.state === 'paused' || d.state === 'waiting') {
        const prev = dlSpeed[d.id];
        let speed = '';
        if (prev && now > prev.t) { const v = (d.received - prev.got) / ((now - prev.t) / 1000); if (v > 0) prev.v = prev.v ? prev.v * 0.6 + v * 0.4 : v; }
        if (!prev || now - prev.t > 900) dlSpeed[d.id] = { t: now, got: d.received, v: prev?.v || 0 };
        const v = dlSpeed[d.id].v;
        if (d.state === 'progress' && v > 0) speed = ` — ${fmtBytes(v)}/${t('с')}`;
        const of = `${fmtBytes(d.received)}${d.total > 0 ? ' ' + t('из') + ' ' + fmtBytes(d.total) : ''}`;
        const way = dlRoute(d);
        it.sub = d.state === 'paused' ? `${t('Пауза')} — ${of}`
          : d.state === 'waiting' ? `${t('Нет интернета — продолжу сам')} · ${of}`
          : !d.route ? t('Ищу самый быстрый путь…')
          : `${of}${speed}${way ? ' · ' + way : ''}`;
        it.bar = d.total > 0 ? d.received / d.total : -1;
        if (d.state !== 'paused') it.actions.push({ id: 'p' + d.id, svg: DI.pause, title: t('Пауза'), keep: true });
        else it.actions.push({ id: 'r' + d.id, svg: DI.play, title: t('Продолжить'), keep: true });
        it.actions.push({ id: 'c' + d.id, svg: DI.x, title: t('Отменить'), keep: true });
        handlers['p' + d.id] = () => call('download_action', { id: d.id, action: 'pause' });
        handlers['r' + d.id] = () => call('download_action', { id: d.id, action: 'resume' });
        handlers['c' + d.id] = () => call('download_action', { id: d.id, action: 'cancel' });
      } else if (d.state === 'done') {
        it.sub = `${t('Завершена')} — ${size}`;
        it.actions.push({ id: 'f' + d.id, svg: DI.folder, title: t('Показать в папке') });
        handlers['d' + d.id] = () => call('download_action', { id: d.id, action: 'open' });
        handlers['f' + d.id] = () => call('download_action', { id: d.id, action: 'folder' });
      } else {
        it.sub = d.state === 'canceled' ? t('Отменено') : (d.error || t('Ошибка загрузки'));
        it.subWarn = true;
        it.actions.push({ id: 'g' + d.id, svg: DI.retry, title: t('Скачать заново') });
        handlers['g' + d.id] = () => call('download_action', { id: d.id, action: 'retry' });
      }
      if (!handlers['d' + d.id]) handlers['d' + d.id] = () => openPanelDock('downloads');
      items.push(it);
    }
    if (!items.length) items.push({ id: 'none', label: t('Загрузок пока нет'), disabled: true });
    items.push({ sep: true }, { id: 'all', label: t('Показать все загрузки') });
    handlers.all = () => openPanelDock('downloads');
    return { items, handlers };
  }
  function openDownloadsMenu(auto = false) {
    if (!auto && justClosed('dl')) return;
    const { items, handlers } = downloadItems();
    openDrop('dl', $('#btn-dl'), items, handlers, { width: 360 });
  }
  function refreshDownloadsMenu() {
    if (dropKind !== 'dl') return;
    const { items, handlers } = downloadItems();
    Object.assign(CTX, handlers);
    call('update_ctx', { items }, { silent: true });
  }

  async function openExtMenu() {
    if (justClosed('ext')) return;
    await loadExtBar();
    const pinned = extPinned();
    const items = [], handlers = {};
    extCache.forEach((x, i) => {
      const has = !!(x.popup || x.page);
      items.push({
        id: 'e' + i, label: x.name, img: x.icon || null, svg: x.icon ? null : DI.puzzle,
        sub: !x.enabled ? t('Отключено') : pinned.has(x.id) ? t('Закреплено на панели') : (has ? t('Нажмите, чтобы открыть') : t('У этого расширения нет своего окна')),
        actions: [{ id: 'm' + i, svg: DI.dots, title: t('Ещё') }],
      });
      handlers['e' + i] = () => { if (x.enabled) openExtPopup(x, $('#btn-ext')); else toast(t('Расширение отключено')); };
      handlers['m' + i] = () => extItemMenu(x);
    });
    if (!items.length) items.push({ id: 'none', label: t('Расширений пока нет'), disabled: true });
    items.push({ sep: true }, { id: 'manage', label: t('Управление расширениями'), svg: DI.gear });
    handlers.manage = () => openExtensions();
    openDrop('ext', $('#btn-ext'), items, handlers, { width: 340, title: t('Расширения') });
  }
  function extItemMenu(x) {
    const pinned = extPinned().has(x.id);
    const items = [
      { id: 'pin', label: pinned ? t('Открепить от панели') : t('Закрепить на панели'), svg: IC.pin, disabled: !x.enabled },
      { id: 'on', label: x.enabled ? t('Отключить') : t('Включить'), svg: DI.power },
      { id: 'opt', label: t('Настройки расширения'), svg: DI.gear, disabled: !x.page },
      { sep: true },
      { id: 'del', label: t('Удалить'), svg: DI.trash, danger: true },
    ];
    const b = $('#btn-ext').getBoundingClientRect();
    showCtx(items, b.right, b.bottom + 6, {
      pin: () => toggleExtPin(x.id),
      on: async () => { await call('ext_enable', { id: x.id, on: !x.enabled }); loadExtBar(); },
      opt: () => call('new_tab', { url: `chrome-extension://${x.id}/${x.page}` }),
      del: async () => {
        if (!(await askConfirm(t('Удалить расширение «{name}»?', { name: x.name }), t('Удалить')))) return;
        await call('ext_remove', { id: x.id, name: x.name });
        loadExtBar();
      },
    }, { right: true });
  }

  /* ------------------------------------------------------------------
     Right-click menu of pages: Otterium's items + the page's own ones.
     ------------------------------------------------------------------ */
  let pageMenuReq = 0;
  const uiLang = () => (document.documentElement.lang || 'ru').split(/[-_]/)[0];
  function onPageMenu(m) {
    if (pageMenuReq) call('page_menu_pick', { req: pageMenuReq, command: -1 }, { silent: true });
    pageMenuReq = m.req;
    const req = m.req;
    const done = (cmd) => { if (pageMenuReq === req) pageMenuReq = 0; call('page_menu_pick', { req, command: cmd }, { silent: true }); };
    const extra = [], handlers = {};
    const add = (id, label, svg, f, hint) => { extra.push({ id, label, svg, hint }); handlers[id] = () => { done(-1); f(); }; };
    const short = (s) => { s = s.replace(/\s+/g, ' ').trim(); return s.length > 28 ? s.slice(0, 27) + '…' : s; };
    if (m.selection && m.selection.trim()) {
      const q = m.selection.trim();
      add('x-search', t('Искать «{0}»').replace('{0}', short(q)), OMNI_IC.search, () => call('open_next', { url: q }));
      add('x-tr', t('Перевести выделенное'), OMNI_IC.globe, () => call('open_next', { url: `https://translate.google.com/?sl=auto&tl=${uiLang()}&text=${encodeURIComponent(q)}&op=translate` }));
    }
    if (m.link && /^https?:/.test(m.link)) {
      add('x-bg', t('Открыть в фоновой вкладке'), IC.newtab, () => call('open_next', { url: m.link, background: true }));
      add('x-clean', t('Копировать чистую ссылку'), IC.dup, () => copyText(cleanUrl(m.link), t('Ссылка без меток скопирована')));
    }
    if (m.kind === 'image' && /^https?:/.test(m.src)) {
      add('x-lens', t('Найти по картинке в Google'), OMNI_IC.search, () => call('open_next', { url: 'https://lens.google.com/uploadbyurl?url=' + encodeURIComponent(m.src) }));
      add('x-ya', t('Найти по картинке в Яндексе'), OMNI_IC.search, () => call('open_next', { url: 'https://yandex.ru/images/search?rpt=imageview&url=' + encodeURIComponent(m.src) }));
    }
    if (m.kind === 'page' && !m.link && !m.editable && /^https?:/.test(m.page)) {
      add('x-reader', t('Режим чтения'), SV('<path d="M4 5.5h6a2 2 0 0 1 2 2v12a2 2 0 0 0-2-2H4zM20 5.5h-6a2 2 0 0 0-2 2v12a2 2 0 0 1 2-2h6z"/>'), () => call('reader_mode'));
      add('x-trpage', t('Перевести страницу'), OMNI_IC.globe, () => navigate(`https://translate.google.com/translate?sl=auto&tl=${uiLang()}&u=${encodeURIComponent(m.page)}`));
      add('x-qr', t('QR-код страницы'), null, () => openQr(m.page));
    }
    const native = [];
    for (const it of m.items || []) {
      if (it.sep) { if (native.length && !native[native.length - 1].sep) native.push({ sep: true }); continue; }
      if (!it.label) continue;
      const id = 'w' + it.id;
      native.push({ id, label: it.label, hint: it.hint, disabled: it.disabled });
      handlers[id] = () => done(it.id);
    }
    while (native.length && native[native.length - 1].sep) native.pop();
    const items = extra.length && native.length ? [...extra, { sep: true }, ...native] : [...extra, ...native];
    if (!items.length) { done(-1); return; }
    showCtx(items, m.x, m.y, handlers);
  }

  /* ------------------------------------------------------------------
     Address bar: suggestions drawn above the page (ctx view, passive),
     calculator, unit converter, password generator, open tabs.
     ------------------------------------------------------------------ */
  function calcValue(src) {
    const s = src.replace(/\s+/g, '').replace(/,/g, '.').replace(/[×xх]/gi, '*').replace(/[÷:]/g, '/').toLowerCase();
    if (!/^[-+*/^%().\d a-zπ]+$/.test(s) || !/\d/.test(s) || !/[-+*/^%(]|sqrt|sin|cos|tan|log|ln|pi|π/.test(s.replace(/^-/, ''))) return null;
    let i = 0;
    const FN = { sqrt: Math.sqrt, sin: Math.sin, cos: Math.cos, tan: Math.tan, log: Math.log10, ln: Math.log, abs: Math.abs };
    const peek = () => s[i];
    function prim() {
      if (peek() === '(') { i++; const v = add(); if (s[i] !== ')') throw 0; i++; return v; }
      if (peek() === '-') { i++; return -pow(); }
      if (peek() === '+') { i++; return pow(); }
      const m = /^(\d+\.?\d*|\.\d+)/.exec(s.slice(i));
      if (m) { i += m[0].length; return parseFloat(m[0]); }
      const w = /^(sqrt|sin|cos|tan|log|ln|abs|pi|π|e)/.exec(s.slice(i));
      if (!w) throw 0;
      i += w[0].length;
      if (w[0] === 'pi' || w[0] === 'π') return Math.PI;
      if (w[0] === 'e') return Math.E;
      return FN[w[0]](prim());
    }
    function post() { let v = prim(); while (peek() === '%') { i++; v = v / 100; } return v; }
    function pow() { const b = post(); if (peek() === '^') { i++; return Math.pow(b, pow()); } return b; }
    function mul() { let v = pow(); while (peek() === '*' || peek() === '/') { const op = s[i++]; const r = pow(); v = op === '*' ? v * r : v / r; } return v; }
    function add() { let v = mul(); while (peek() === '+' || peek() === '-') { const op = s[i++]; const r = mul(); v = op === '+' ? v + r : v - r; } return v; }
    try { const v = add(); if (i !== s.length || !isFinite(v)) return null; return v; } catch { return null; }
  }
  const fmtNum = (v, p = 12) => { const r = Math.abs(v) >= 1e15 || (Math.abs(v) < 1e-6 && v) ? v.toExponential(6) : String(+v.toPrecision(p)); let dec = ','; try { dec = (1.5).toLocaleString(document.documentElement.lang || 'ru').charAt(1) || ','; } catch {} return r.replace('.', dec); };
  const UNITS = (() => {
    const g = (k, f, ...names) => names.forEach(n => (U[n] = { k, f }));
    const U = {};
    g('len', 0.001, 'мм', 'mm'); g('len', 0.01, 'см', 'cm'); g('len', 1, 'м', 'm'); g('len', 1000, 'км', 'km');
    g('len', 0.0254, 'дюйм', 'дюймов', 'дюйма', 'in', 'inch'); g('len', 0.3048, 'фут', 'футов', 'ft'); g('len', 0.9144, 'ярд', 'yd'); g('len', 1609.344, 'миля', 'миль', 'мили', 'mi', 'mile');
    g('mass', 0.001, 'г', 'g'); g('mass', 1, 'кг', 'kg'); g('mass', 1000, 'т', 't'); g('mass', 0.45359237, 'фунт', 'фунтов', 'lb', 'lbs'); g('mass', 0.0283495, 'унция', 'унций', 'oz');
    g('data', 1, 'б', 'b'); g('data', 1024, 'кб', 'kb'); g('data', 1048576, 'мб', 'mb'); g('data', 1073741824, 'гб', 'gb'); g('data', 1099511627776, 'тб', 'tb');
    g('time', 1, 'с', 'сек', 's', 'sec'); g('time', 60, 'мин', 'min'); g('time', 3600, 'ч', 'час', 'часов', 'h'); g('time', 86400, 'д', 'дн', 'дней', 'd', 'day', 'days');
    g('speed', 1 / 3.6, 'км/ч', 'kmh', 'km/h'); g('speed', 1, 'м/с', 'm/s'); g('speed', 0.44704, 'mph', 'миль/ч');
    g('vol', 0.001, 'мл', 'ml'); g('vol', 1, 'л', 'l'); g('vol', 3.785411784, 'галлон', 'gal');
    for (const n of ['c', '°c', 'с°', 'цельсий']) U[n] = { k: 'temp', t: 'c' };
    for (const n of ['f', '°f', 'фаренгейт']) U[n] = { k: 'temp', t: 'f' };
    for (const n of ['k', 'кельвин']) U[n] = { k: 'temp', t: 'k' };
    return U;
  })();
  function convertValue(q) {
    const m = /^(-?[\d.,]+)\s*([a-zа-яё°/]+)\s+(?:в|во|to|in|=|->)\s+([a-zа-яё°/]+)$/i.exec(q.trim());
    if (!m) return null;
    const v = parseFloat(m[1].replace(',', '.'));
    const a = UNITS[m[2].toLowerCase()], b = UNITS[m[3].toLowerCase()];
    if (!a || !b || a.k !== b.k || isNaN(v)) return null;
    let r;
    if (a.k === 'temp') {
      const c = a.t === 'c' ? v : a.t === 'f' ? (v - 32) * 5 / 9 : v - 273.15;
      r = b.t === 'c' ? c : b.t === 'f' ? c * 9 / 5 + 32 : c + 273.15;
    } else r = v * a.f / b.f;
    return `${fmtNum(r, 6)} ${m[3]}`;
  }
  function makePassword(n = 18) {
    const set = 'abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789!@#$%&*-_=+?';
    const buf = new Uint32Array(n); crypto.getRandomValues(buf);
    return Array.from(buf, x => set[x % set.length]).join('');
  }
  async function copyText(text, msg) {
    try { await navigator.clipboard.writeText(text); toast(msg || t('Скопировано')); } catch { toast(t('Не удалось скопировать'), true); }
  }
  const OMNI_IC = {
    calc: SV('<rect x="5" y="3" width="14" height="18" rx="2"/><path d="M8 7h8M8 12h.01M12 12h.01M16 12h.01M8 16h.01M12 16h.01M16 16h.01"/>'),
    conv: SV('<path d="M4 8h13l-3-3M20 16H7l3 3"/>'),
    key: SV('<circle cx="8" cy="15" r="4"/><path d="M11 12l8-8M16 7l2 2M14 9l2 2"/>'),
    tab: SV('<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M3 9h18M9 5v4"/>'),
    clock: SV('<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/>'),
    search: SV('<circle cx="11" cy="11" r="6.5"/><path d="M20 20l-4.2-4.2"/>'),
    globe: SV('<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/>'),
  };
  const omni = (() => {
    let items = [], sel = -1, seq = 0, timer = 0, shown = false;
    const SEARCH_PARAM = { 'google.': 'q', 'yandex.': 'text', 'duckduckgo.com': 'q', 'bing.com': 'q', 'ya.ru': 'text' };
    const searchOf = (url) => {
      try {
        const u = new URL(url);
        const key = Object.keys(SEARCH_PARAM).find(k => u.hostname.includes(k));
        if (!key || (!/search/.test(u.pathname) && key !== 'duckduckgo.com')) return '';
        return (u.searchParams.get(SEARCH_PARAM[key]) || '').trim();
      } catch { return ''; }
    };
    const hide = () => { if (shown) call('hide_ctx', {}, { silent: true }); shown = false; items = []; sel = -1; };
    const run = (it) => {
      hide();
      if (!it) return;
      if (it.copy) { copyText(it.copy); dom.omnibox.value = displayUrl(state.nav.url); dom.omnibox.blur(); return; }
      if (it.tab) { dom.omnibox.value = displayUrl(state.nav.url); call('select_tab', { id: it.tab }); return; }
      navigate(it.go);
    };
    const draw = () => {
      if (!items.length || document.activeElement !== dom.omnibox) { hide(); return; }
      const r = dom.omniboxForm.getBoundingClientRect();
      const view = items.map((it, i) => ({ id: 'o' + i, label: it.label, hint: it.hint || '', svg: it.svg, img: it.img }));
      const handlers = Object.fromEntries(items.map((it, i) => ['o' + i, () => run(it)]));
      shown = true;
      showCtx(view, r.left, r.bottom + 4, handlers, { passive: true, width: Math.round(r.width) });
      if (sel >= 0) call('ctx_highlight', { index: sel }, { silent: true });
    };
    const quick = (q) => {
      const out = [];
      const c = calcValue(q);
      if (c !== null) out.push({ label: '= ' + fmtNum(c), hint: t('Скопировать'), svg: OMNI_IC.calc, copy: fmtNum(c) });
      const cv = convertValue(q);
      if (cv) out.push({ label: '= ' + cv, hint: t('Скопировать'), svg: OMNI_IC.conv, copy: cv });
      if (/^(пароль|password|генератор пароля|сгенерировать пароль|pwd)$/i.test(q.trim())) {
        const p = makePassword();
        out.push({ label: p, hint: t('Скопировать надёжный пароль'), svg: OMNI_IC.key, copy: p });
      }
      const lq = q.toLowerCase();
      if (lq.length >= 2) {
        for (const tb of state.tabs) {
          if (tb.id === state.activeId || !tb.url) continue;
          if ((tb.title || '').toLowerCase().includes(lq) || tb.url.toLowerCase().includes(lq)) {
            out.push({ label: tb.title || tb.url, hint: t('Перейти на вкладку'), img: tb.favicon || serviceIcon(tb.url), svg: (tb.favicon || serviceIcon(tb.url)) ? null : OMNI_IC.tab, tab: tb.id });
            if (out.length >= 5) break;
          }
        }
      }
      return out;
    };
    const update = async () => {
      const q = dom.omnibox.value.trim();
      const my = ++seq;
      if (!q || q === displayUrl(state.nav.url)) { hide(); return; }
      const top = quick(q);
      items = top.slice(); sel = -1; draw();
      const hist = (await call('history_list', { query: q, limit: 60 }, { silent: true })) || [];
      if (my !== seq) return;
      const seen = new Set(top.filter(x => x.tab).map(x => state.tabs.find(tb => tb.id === x.tab)?.url));
      const past = [], pages = [];
      for (const h of hist) {
        const sq = searchOf(h.url);
        if (sq) {
          const k = sq.toLowerCase();
          if (k.includes(q.toLowerCase()) && !seen.has(k)) { seen.add(k); past.push({ label: sq, svg: OMNI_IC.clock, go: sq }); }
        } else if (/^https?:/.test(h.url) && !seen.has(h.url)) {
          seen.add(h.url); pages.push({ label: h.title || h.url, hint: hostLabel(h.url), img: serviceIcon(h.url), svg: serviceIcon(h.url) ? null : OMNI_IC.globe, go: h.url });
        }
      }
      items = [...top, ...past.slice(0, 3), ...pages.slice(0, 3)];
      draw();
      const online = (await call('search_suggest', { query: q }, { silent: true })) || [];
      if (my !== seq) return;
      for (const sug of online) {
        const k = sug.toLowerCase();
        if (seen.has(k)) continue;
        seen.add(k);
        items.push({ label: sug, svg: OMNI_IC.search, go: sug });
        if (items.length >= 10) break;
      }
      draw();
    };
    const move = (d) => {
      if (!items.length) return false;
      sel += d;
      if (sel < -1) sel = items.length - 1;
      if (sel >= items.length) sel = -1;
      call('ctx_highlight', { index: sel }, { silent: true });
      return true;
    };
    const pick = () => (sel >= 0 ? items[sel] : null);
    const bind = () => {
      dom.omnibox.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(update, 90); });
      dom.omnibox.addEventListener('keydown', (e) => {
        if (e.key === 'ArrowDown') { if (move(1)) e.preventDefault(); }
        else if (e.key === 'ArrowUp') { if (move(-1)) e.preventDefault(); }
        else if (e.key === 'Escape') { hide(); }
        else if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
          // Ctrl+Enter: "youtube" -> www.youtube.com (Ctrl+Shift+Enter: .ru).
          const v = dom.omnibox.value.trim();
          if (/^[\p{L}\d-]+$/u.test(v)) { e.preventDefault(); hide(); navigate(`https://www.${v}.${e.shiftKey ? 'ru' : 'com'}/`); }
        }
      });
      dom.omnibox.addEventListener('blur', () => setTimeout(() => { if (document.activeElement !== dom.omnibox) hide(); }, 250));
    };
    return { bind, hide, pick, run };
  })();

  /* Right click in the address bar: our own menu with "Paste and go". */
  function bindOmniboxMenu() {
    dom.omnibox.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      const inp = dom.omnibox;
      const a = inp.selectionStart ?? 0, b = inp.selectionEnd ?? 0;
      const chosen = inp.value.slice(a, b);
      const put = (text) => { inp.focus(); inp.value = inp.value.slice(0, a) + text + inp.value.slice(b); const p = a + text.length; inp.setSelectionRange(p, p); inp.dispatchEvent(new Event('input')); };
      const web = /^https?:/.test(state.nav.url || '');
      const items = [
        { id: 'cut', label: t('Вырезать'), hint: 'Ctrl+X', disabled: !chosen },
        { id: 'copy', label: t('Копировать'), hint: 'Ctrl+C', disabled: !chosen },
        { id: 'paste', label: t('Вставить'), hint: 'Ctrl+V' },
        { id: 'go', label: t('Вставить и перейти'), svg: SV('<path d="M5 12h14M13 6l6 6-6 6"/>') },
        { id: 'all', label: t('Выделить всё'), hint: 'Ctrl+A' },
        { sep: true },
        { id: 'clean', label: t('Копировать чистую ссылку'), svg: IC.dup, disabled: !web },
        { id: 'qr', label: t('QR-код страницы'), svg: SV('<rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><path d="M14 14h3v3h-3zM20 14v.01M14 20h.01M17 20h4v-3"/>'), disabled: !web },
      ];
      showCtx(items, e.clientX, e.clientY, {
        cut: () => { copyText(chosen, ' '); put(''); },
        copy: () => copyText(chosen),
        paste: async () => put((await call('clipboard_text', {}, { silent: true })) || ''),
        go: async () => { const v = ((await call('clipboard_text', {}, { silent: true })) || '').trim(); if (v) { omni.hide(); navigate(v); } },
        all: () => { inp.focus(); inp.select(); },
        clean: () => copyText(cleanUrl(state.nav.url), t('Ссылка без меток скопирована')),
        qr: () => openQr(state.nav.url),
      });
    });
  }
  /* A link without tracking tags (utm_*, fbclid, gclid, yclid...). */
  function cleanUrl(url) {
    try {
      const u = new URL(url);
      for (const k of [...u.searchParams.keys()]) {
        if (/^(utm_|ga_|mc_|pk_|hsa_)/i.test(k) || /^(fbclid|gclid|yclid|dclid|msclkid|igshid|_openstat|ysclid|si|ref_src|spm|from_source|feature)$/i.test(k)) u.searchParams.delete(k);
      }
      return u.toString().replace(/\?$/, '');
    } catch { return url; }
  }
  async function openQr(url) {
    const svg = await call('qr_svg', { text: url });
    if (!svg) return;
    const node = el('div', 'modal-backdrop');
    node.innerHTML = `<div class="modal modal-sm qr-modal" role="dialog" aria-modal="true"><div class="modal-head"><h3></h3><button class="icon-btn modal-close" type="button"><svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"><path d="M6 6l12 12M18 6 6 18"/></svg></button></div><div class="modal-body"><div class="qr-box"></div><div class="qr-url"></div><div class="qr-hint"></div></div></div>`;
    node.querySelector('h3').textContent = t('QR-код страницы');
    node.querySelector('.modal-close').setAttribute('aria-label', t('Закрыть'));
    node.querySelector('.qr-box').innerHTML = svg; // SVG made by Otterium itself (qr_svg)
    node.querySelector('.qr-url').textContent = url;
    node.querySelector('.qr-hint').textContent = t('Наведите камеру телефона, чтобы открыть страницу на нём');
    document.body.appendChild(node);
    call('set_overlay', { open: true }, { silent: true });
    const close = () => { node.remove(); document.removeEventListener('keydown', esc, true); if (!document.querySelector('.modal-backdrop')) call('set_overlay', { open: false }, { silent: true }); };
    const esc = (e) => { if (e.key === 'Escape') { e.preventDefault(); close(); } };
    document.addEventListener('keydown', esc, true);
    node.querySelector('.modal-close').onclick = close;
    node.addEventListener('mousedown', (e) => { if (e.target === node) close(); });
  }

  /* Ctrl+K: every command of the browser and the open tabs, with search. */
  function openPalette() {
    omni.hide();
    const cmds = [
      ['new-tab', t('Новая вкладка'), 'Ctrl+T', IC.newtab, () => newTab()],
      ['reopen', t('Открыть закрытую вкладку'), 'Ctrl+Shift+T', IC.undo, () => call('reopen_tab')],
      ['closed', t('Недавно закрытые'), '', IC.list, () => closedTabsMenu(innerWidth / 2 - 210, 90)],
      ['bookmarks', t('Закладки'), 'Ctrl+B', null, () => openPanelDock('bookmarks')],
      ['history', t('История'), 'Ctrl+H', OMNI_IC.clock, () => openPanelDock('history')],
      ['bookmark', t('Добавить в закладки'), 'Ctrl+D', null, () => toggleBookmark()],
      ['find', t('Найти на странице'), 'Ctrl+F', OMNI_IC.search, () => openFind()],
      ['reload', t('Обновить'), 'F5', IC.reload, () => reloadPage()],
      ['print', t('Печать'), 'Ctrl+P', null, () => call('print_page')],
      ['downloads', t('Загрузки'), 'Ctrl+J', null, () => openPanelDock('downloads')],
      ['reader', t('Режим чтения'), '', null, () => call('reader_mode')],
      ['translate', t('Перевести страницу'), '', OMNI_IC.globe, () => state.nav.url && navigate(`https://translate.google.com/translate?sl=auto&tl=${uiLang()}&u=${encodeURIComponent(state.nav.url)}`)],
      ['zoom', t('Сбросить масштаб страницы'), 'Ctrl+0', null, () => state.activeId && call('set_page_zoom', { id: state.activeId, zoom: 1 }, { silent: true })],
      ['pin', t('Закрепить вкладку'), '', IC.pin, () => { const tb = state.tabs.find(x => x.id === state.activeId); if (tb) call('pin_tab', { id: tb.id, on: !tb.pinned }); }],
      ['dup', t('Дублировать'), '', IC.dup, () => state.activeId && call('duplicate_tab', { id: state.activeId })],
      ['dupes', t('Закрыть дубликаты'), '', IC.dupes, () => { const seen = new Set(), d = []; for (const x of state.tabs) { if (!x.url) continue; if (seen.has(x.url) && !x.pinned) d.push(x.id); else seen.add(x.url); } call('close_tabs', { ids: d }); }],
      ['clean', t('Копировать чистую ссылку'), '', IC.dup, () => state.nav.url && copyText(cleanUrl(state.nav.url), t('Ссылка без меток скопирована'))],
      ['qr', t('QR-код страницы'), '', null, () => state.nav.url && openQr(state.nav.url)],
      ['password', t('Сгенерировать пароль'), '', OMNI_IC.key, () => copyText(makePassword(), t('Надёжный пароль скопирован'))],
      ['passwords', t('Пароли'), '', OMNI_IC.key, () => openPasswordManager()],
      ['extensions', t('Расширения'), '', null, () => openExtensions()],
      ['vpn', 'Otterium VPN', '', OMNI_IC.globe, () => openVpn()],
      ['mini', t('Мини-плеер'), '', null, () => call('mini_open', { target: 'player' })],
      ['settings', t('Настройки'), 'Ctrl+,', null, () => navigate('otterium://settings')],
    ];
    const items = cmds.map(([id, label, hint, svg]) => ({ id, label, hint, svg }));
    const handlers = Object.fromEntries(cmds.map(([id, , , , f]) => [id, f]));
    const tabs = state.tabs.filter(x => x.url && x.id !== state.activeId);
    if (tabs.length) items.push({ sep: true });
    tabs.forEach((x, i) => { items.push({ id: 'tab' + i, label: x.title || x.url, hint: t('Вкладка'), img: x.favicon || serviceIcon(x.url), svg: OMNI_IC.tab }); handlers['tab' + i] = () => call('select_tab', { id: x.id }); });
    showCtx(items, Math.max(8, innerWidth / 2 - 210), 70, handlers, { search: true, title: t('Команды'), placeholder: t('Что сделать? Например: закладки, пароль, VPN'), width: 420 });
  }

  function bindRail() {
    dom.railToggle.onclick = () => setRailVisible(false);
    dom.railShow.onclick = () => setRailVisible(true);
    $$('.rail-btn[data-panel]').forEach(btn => {
      btn.onclick = () => {
        if (btn.dataset.panel === 'settings') { navigate('otterium://settings'); return; }
        togglePanelDock(btn.dataset.panel);
      };
    });
    dom.railAddSite.onclick = openAddSiteModal;
    dom.dockClose.onclick = () => closeDock(true);
    dom.dockPin.onclick = () => {
      state.dock.pinned = !state.dock.pinned;
      store.set('ot.dockPinned', state.dock.pinned);
      dom.dockPin.classList.toggle('active', state.dock.pinned);
    };
  }

  function cycleTab(dir) {
    if (!state.tabs.length) return;
    const index = state.tabs.findIndex(t => t.id === state.activeId);
    const next = state.tabs[(index + dir + state.tabs.length) % state.tabs.length];
    if (next) call('select_tab', { id: next.id });
  }
  /* Ctrl+1..8 select that tab, Ctrl+9 the last one (as in Firefox). */
  function selectTabNumber(n) {
    const tab = n >= 9 ? state.tabs[state.tabs.length - 1] : state.tabs[n - 1];
    if (tab) call('select_tab', { id: tab.id });
  }
  function closeActiveTab() { if (state.activeId) call('close_tab', { id: state.activeId }); }
  function focusOmnibox() { dom.omnibox.focus(); dom.omnibox.select(); }

  /* The same shortcuts, forwarded by the core while a page has focus. */
  function handleShortcut(name) {
    if (name.startsWith('tab-')) return selectTabNumber(Number(name.slice(4)));
    switch (name) {
      case 'new-tab': return newTab();
      case 'reopen-tab': return call('reopen_tab');
      case 'close-tab': return closeActiveTab();
      case 'focus-omnibox': return focusOmnibox();
      case 'next-tab': return cycleTab(1);
      case 'prev-tab': return cycleTab(-1);
      case 'find': return openFind();
      case 'find-next': return state.findOpen ? runFind(true) : openFind();
      case 'find-prev': return state.findOpen ? runFind(false) : openFind();
      case 'history': return togglePanelDock('history');
      case 'bookmarks': return togglePanelDock('bookmarks');
      case 'bookmark': return toggleBookmark();
      case 'settings': return navigate('otterium://settings');
      case 'home': return call('go_home');
      case 'palette': return openPalette();
      case 'downloads': return togglePanelDock('downloads');
    }
  }

  function bindKeyboard() {
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') {
        if ($('#wallpaper-menu')) { e.preventDefault(); closeWallpaperMenu(); return; }
        if (state.findOpen) { e.preventDefault(); closeFind(); return; }
        if (state.dock.open && !state.dock.pinned) { e.preventDefault(); closeDock(true); return; }
        if (document.activeElement === dom.omnibox) { dom.omnibox.value = displayUrl(state.nav.url); dom.omnibox.blur(); return; }
        return;
      }
      if (e.key === 'F5') { e.preventDefault(); reloadPage(); return; }
      if (e.key === 'F6') { e.preventDefault(); focusOmnibox(); return; }
      if (e.key === 'F3') { e.preventDefault(); handleShortcut(e.shiftKey ? 'find-prev' : 'find-next'); return; }

      const ctrl = e.ctrlKey || e.metaKey;
      if (!ctrl) {
        if (e.altKey && e.key === 'ArrowLeft') { e.preventDefault(); call('go_back'); }
        if (e.altKey && e.key === 'ArrowRight') { e.preventDefault(); call('go_forward'); }
        if (e.altKey && e.key === 'Home') { e.preventDefault(); call('go_home'); }
        if (e.altKey && (e.code === 'KeyD')) { e.preventDefault(); focusOmnibox(); }
        return;
      }

      // e.code keeps shortcuts working with the Russian keyboard layout.
      const code = e.code;
      if (code === 'KeyT') { e.preventDefault(); e.shiftKey ? call('reopen_tab') : newTab(); }
      else if (code === 'KeyW' || e.key === 'F4') { e.preventDefault(); closeActiveTab(); }
      else if (code === 'KeyL') { e.preventDefault(); focusOmnibox(); }
      else if (code === 'KeyK') { e.preventDefault(); openPalette(); }
      else if (code === 'KeyJ') { e.preventDefault(); togglePanelDock('downloads'); }
      else if (code === 'KeyB') { e.preventDefault(); togglePanelDock('bookmarks'); }
      else if (code === 'KeyH') { e.preventDefault(); togglePanelDock('history'); }
      else if (code === 'KeyD') { e.preventDefault(); toggleBookmark(); }
      else if (code === 'Comma') { e.preventDefault(); navigate('otterium://settings'); }
      else if (code === 'KeyF') { e.preventDefault(); openFind(); }
      else if (code === 'KeyR') { e.preventDefault(); reloadPage(); }
      else if (code === 'KeyP') { e.preventDefault(); call('print_page'); }
      else if (e.key === 'Tab') { e.preventDefault(); cycleTab(e.shiftKey ? -1 : 1); }
      else if (e.key === 'PageDown') { e.preventDefault(); cycleTab(1); }
      else if (e.key === 'PageUp') { e.preventDefault(); cycleTab(-1); }
      else if (/^Digit[1-9]$/.test(code)) { e.preventDefault(); selectTabNumber(Number(code.slice(5))); }
    });
  }

  function applyFullscreen(on) {
    state.fullscreen = !!on;
    document.body.classList.toggle('fullscreen', state.fullscreen);
    if (state.fullscreen) { closeFind(false); }
    applyLayoutClasses();
  }

  /* ------------------------------------------------------------------
     Password manager: the vault itself lives in Rust (encrypted with
     Windows DPAPI); this is the settings list and the "save?" bar.
     ------------------------------------------------------------------ */
  const ICON_EYE = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/></svg>';
  const ICON_GO = '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M7 17 17 7M9 7h8v8"/></svg>';
  const ICON_COPY = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V5a2 2 0 0 1 2-2h10"/></svg>';
  const ICON_TRASH = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/></svg>';
  let pwItems = [];
  let pwOffer = null;

  async function renderPasswords() {
    if (!$('#pw-list')) return;
    const list = await call('passwords_list', {}, { silent: true });
    if (!$('#pw-list')) return;
    pwItems = Array.isArray(list) ? list : [];
    drawPasswords();
  }
  function drawPasswords() {
    const box = $('#pw-list');
    const q = $('#pw-search').value.trim().toLowerCase();
    const items = pwItems.filter(p => !q || p.host.toLowerCase().includes(q) || p.username.toLowerCase().includes(q));
    $('#set-pw-clear').classList.toggle('hidden', !pwItems.length);
    box.textContent = '';
    if (!items.length) {
      const empty = document.createElement('div');
      empty.className = 'pw-empty';
      empty.textContent = pwItems.length ? t('Ничего не найдено') : t('Паролей пока нет');
      box.appendChild(empty);
      return;
    }
    for (const p of items) {
      const row = document.createElement('div');
      row.className = 'pw-row';
      // The site's real icon (same source as tabs and the panel); a letter until it loads.
      const icon = siteIcon('pw-favicon', p.origin, (p.host[0] || '?').toUpperCase());
      icon.style.setProperty('--h', String(tabHue(p.origin)));
      const site = document.createElement('div');
      site.className = 'pw-site';
      site.textContent = p.host; site.title = p.origin;
      const user = document.createElement('div');
      user.className = 'pw-user';
      user.textContent = p.username || t('без логина');
      const pass = document.createElement('div');
      pass.className = 'pw-pass';
      pass.textContent = '••••••••';
      const btn = (html, title, fn, cls = '') => {
        const b = document.createElement('button');
        b.type = 'button'; b.className = 'findbar-btn ' + cls; b.innerHTML = html;
        b.title = title; b.setAttribute('aria-label', title); b.onclick = fn;
        return b;
      };
      let shown = false;
      const eye = btn(ICON_EYE, t('Показать пароль'), async () => {
        if (shown) { pass.textContent = '••••••••'; shown = false; eye.title = t('Показать пароль'); return; }
        const v = await call('password_reveal', { id: p.id });
        if (v == null) return;
        pass.textContent = v; shown = true; eye.title = t('Скрыть пароль');
        setTimeout(() => { if (shown) { pass.textContent = '••••••••'; shown = false; } }, 30000);
      });
      const copy = btn(ICON_COPY, t('Копировать пароль'), async () => {
        const v = await call('password_reveal', { id: p.id });
        if (v == null) return;
        try { await navigator.clipboard.writeText(v); toast(t('Пароль скопирован')); }
        catch (e) { toast(errText(e), true); }
      });
      const del = btn(ICON_TRASH, t('Удалить'), async () => {
        if (!(await askConfirm(t('Удалить пароль для {site}?', { site: p.host }), t('Удалить')))) return;
        await call('password_delete', { id: p.id });
        renderPasswords();
      }, 'pw-del');
      const go = btn(ICON_GO + '<span>' + esc(t('Перейти')) + '</span>', t('Перейти на {site}', { site: p.host }), () => {
        document.querySelector('.pw-modal .modal-close')?.click();
        call('new_tab', { url: p.origin + '/' });
      }, 'pw-go');
      const actions = document.createElement('div');
      actions.className = 'pw-actions';
      actions.append(go, eye, copy, del);
      row.append(icon, site, user, pass, actions);
      box.appendChild(row);
    }
  }

  function showPasswordOffer(offer) {
    pwOffer = offer;
    $('#pwbar-text').textContent = (offer.update ? t('Обновить пароль для {site}?', { site: offer.host }) : t('Сохранить пароль для {site}?', { site: offer.host }))
      + (offer.username ? ' · ' + offer.username : '');
    $('#pwbar-save').textContent = offer.update ? t('Обновить') : t('Сохранить');
    $('#pwbar').classList.remove('hidden');
    scheduleLayout();
  }
  async function answerPasswordOffer(answer) {
    const offer = pwOffer;
    pwOffer = null;
    $('#pwbar').classList.add('hidden');
    scheduleLayout();
    if (!offer) return;
    await call('password_offer_answer', { tabId: offer.tabId, answer });
    if (answer === 'save') toast(offer.update ? t('Пароль обновлён') : t('Пароль сохранён'));
  }

  /* The password manager opens as its own window (menu ☰ → Пароли, or Settings). */
  // ---------------------------------------------------------------------------
  // Hotkeys for panel sites (right click on a site in the rail)
  // ---------------------------------------------------------------------------
  let hotkeys = [];
  let hotkeyRecord = null; // { action, done(captured|null) }
  // What a site is decides which hotkeys it offers.
  const TOGGLE_ACTION = ['toggle', 'Показать / скрыть на панели'];
  const SITE_ACTIONS = {
    voice: [TOGGLE_ACTION, ['ptt', 'Рация (держать)'], ['mute', 'Микрофон вкл/выкл'], ['deafen', 'Звук вкл/выкл']],
    music: [TOGGLE_ACTION, ['play', 'Пауза / играть'], ['next', 'Следующий трек'], ['prev', 'Предыдущий трек'], ['volUp', 'Громче'], ['volDown', 'Тише']],
    video: [TOGGLE_ACTION, ['play', 'Пауза / играть'], ['volUp', 'Громче'], ['volDown', 'Тише']],
    other: [TOGGLE_ACTION],
  };
  const SITE_KINDS = [
    ['voice', /(^|\.)discord\.com$/],
    ['music', /(^|\.)(music\.yandex\.[a-z]+|music\.youtube\.com|open\.spotify\.com|spotify\.com|soundcloud\.com|music\.apple\.com|deezer\.com|zvuk\.com|tidal\.com|music\.amazon\.[a-z.]+|vk\.com|music\.vk\.com|boom\.ru|radio\.[a-z.]+)$/],
    ['video', /(^|\.)(youtube\.com|twitch\.tv|rutube\.ru|vkvideo\.ru|kinopoisk\.ru|netflix\.com|vimeo\.com|dzen\.ru)$/],
  ];
  const siteKind = (host) => (SITE_KINDS.find(([, re]) => re.test(host)) || ['other'])[0];
  const hotkeyHost = (url) => { try { return new URL(url).hostname.replace(/^www\./, '').toLowerCase(); } catch { return ''; } };
  const isDiscord = (host) => siteKind(host) === 'voice';
  function hotkeySiteHas(url) { const h = hotkeyHost(url); return hotkeys.some(b => b.site === h); }
  async function loadHotkeys() {
    const list = await call('hotkeys_list', {}, { silent: true });
    hotkeys = Array.isArray(list) ? list : [];
  }
  const VK_NAMES = {
    4: 'Средняя кнопка мыши', 5: 'Боковая кнопка мыши 1', 6: 'Боковая кнопка мыши 2',
    8: 'Backspace', 9: 'Tab', 13: 'Enter', 16: 'Shift', 17: 'Ctrl', 18: 'Alt', 19: 'Pause', 20: 'CapsLock', 27: 'Esc', 32: 'Space',
    33: 'PageUp', 34: 'PageDown', 35: 'End', 36: 'Home', 37: '←', 38: '↑', 39: '→', 40: '↓', 44: 'PrintScreen', 45: 'Insert', 46: 'Delete',
    91: 'Win', 93: 'Menu', 106: 'Num *', 107: 'Num +', 109: 'Num -', 110: 'Num .', 111: 'Num /', 144: 'NumLock', 145: 'ScrollLock',
    173: 'Mute', 174: 'Vol -', 175: 'Vol +', 176: 'Next', 177: 'Prev', 179: 'Play/Pause',
    186: ';', 187: '=', 188: ',', 189: '-', 190: '.', 191: '/', 192: '`', 219: '[', 220: '\\', 221: ']', 222: "'",
    3: 'Break', 12: 'Clear', 92: 'Win', 95: 'Sleep', 108: 'Num Enter', 166: 'Browser Back', 167: 'Browser Forward', 168: 'Browser Refresh',
    169: 'Browser Stop', 170: 'Browser Search', 171: 'Favorites', 172: 'Browser Home', 178: 'Stop', 180: 'Mail', 181: 'Media', 182: 'App 1', 183: 'App 2',
    223: '!', 226: '\\ (102)', 21: 'Kana', 25: 'Kanji', 28: 'Convert', 29: 'NonConvert',
  };
  function keyName(b) {
    const v = b.vk;
    let k = VK_NAMES[v];
    if (k && v <= 6) k = t(k);
    if (!k && ((v >= 48 && v <= 57) || (v >= 65 && v <= 90))) k = String.fromCharCode(v);
    if (!k && v >= 96 && v <= 105) k = 'Num ' + (v - 96);
    if (!k && v >= 112 && v <= 135) k = 'F' + (v - 111);
    if (!k) k = '#' + v;
    const mods = [b.ctrl && 'Ctrl', b.shift && 'Shift', b.alt && 'Alt', b.win && 'Win'].filter(Boolean).filter(m => m !== k);
    return [...mods, k].join(' + ');
  }
  const sameKey = (a, b) => a.vk === b.vk && !!a.ctrl === !!b.ctrl && !!a.shift === !!b.shift && !!a.alt === !!b.alt && !!a.win === !!b.win;
  async function saveHotkeys(list) {
    const saved = await call('hotkeys_set', { binds: list }, { rethrow: true }).catch(() => null);
    if (Array.isArray(saved)) hotkeys = saved;
    renderRailSites();
  }
  function stopHotkeyRecord() {
    if (!hotkeyRecord) return;
    hotkeyRecord = null;
    call('hotkeys_record', { start: false }, { silent: true });
  }

  function openHotkeys(site) {
    if ($('#hk-list')) return;
    const host = hotkeyHost(site.url);
    if (!host) return;
    const discord = isDiscord(host);
    const node = $('#tmpl-hotkeys').content.firstElementChild.cloneNode(true);
    if (window.OT_I18N) window.OT_I18N.translate(node);
    node.querySelector('.hk-icon').replaceWith(siteIcon('hk-icon', site.url, faviconLetter(site.url)));
    node.querySelector('.hk-site').textContent = site.name;
    node.querySelector('.hk-discord').classList.toggle('hidden', !discord);
    document.body.appendChild(node);
    call('set_overlay', { open: true }, { silent: true });
    const close = () => {
      stopHotkeyRecord();
      node.remove();
      if (!document.querySelector('.modal-backdrop')) call('set_overlay', { open: false }, { silent: true });
    };
    node.querySelector('.modal-close').onclick = close;
    node.onclick = (e) => { if (e.target === node) close(); };
    node.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && !hotkeyRecord && !document.querySelector('.modal-backdrop .confirm-ok')) { e.preventDefault(); e.stopPropagation(); close(); }
    });

    const list = node.querySelector('#hk-list');
    const draw = () => {
      list.replaceChildren();
      for (const [action, label] of SITE_ACTIONS[siteKind(host)]) {
        const bind = hotkeys.find(b => b.site === host && b.action === action);
        const row = el('div', 'hk-row');
        row.appendChild(el('span', 'hk-label', t(label)));
        const key = el('button', 'hk-key' + (bind ? ' set' : ''));
        key.type = 'button';
        const recording = hotkeyRecord && hotkeyRecord.action === action;
        key.classList.toggle('recording', !!recording);
        key.textContent = recording ? t('Нажмите клавишу, сочетание или кнопку мыши…') : bind ? keyName(bind) : t('Назначить');
        key.onclick = () => {
          if (hotkeyRecord) { stopHotkeyRecord(); draw(); return; }
          hotkeyRecord = {
            action,
            done: async (c) => {
              hotkeyRecord = null;
              if (c) {
                const next = { site: host, action, vk: c.vk, ctrl: c.ctrl, shift: c.shift, alt: c.alt, win: c.win };
                const clash = hotkeys.some(b => sameKey(b, next) && !(b.site === host && b.action === action));
                const rest = hotkeys.filter(b => !(b.site === host && b.action === action) && !sameKey(b, next));
                await saveHotkeys([...rest, next]);
                if (clash) toast(t('Клавиша перенесена с другого действия'));
              }
              if (document.body.contains(list)) draw();
            },
          };
          call('hotkeys_record', { start: true }, { silent: true });
          draw();
        };
        row.appendChild(key);
        const clear = el('button', 'icon-btn hk-clear' + (bind ? '' : ' invisible'));
        clear.type = 'button';
        clear.title = t('Убрать');
        clear.setAttribute('aria-label', t('Убрать'));
        clear.innerHTML = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M6 6l12 12M18 6 6 18"/></svg>';
        clear.onclick = async () => { await saveHotkeys(hotkeys.filter(b => !(b.site === host && b.action === action))); draw(); };
        row.appendChild(clear);
        list.appendChild(row);
      }
    };
    list.classList.add('intro');
    draw();
    setTimeout(() => list.classList.remove('intro'), 500);

    const teach = node.querySelector('#hk-teach');
    if (teach) teach.onclick = async () => {
      close();
      if (!(state.dock.open && state.dock.siteId === site.id)) await openSiteDock(site.id);
      toast(t('Сейчас нажмите в Discord «Записать сочетание клавиш»'));
      call('hotkeys_teach_discord', { site: host, delay: 4 }, { silent: true });
    };
    node.querySelector('#hk-remove').onclick = async () => {
      if (!(await askConfirm(t('Удалить «{name}» с панели?', { name: site.name }), t('Удалить')))) return;
      close();
      state.railSites = state.railSites.filter(s => s.id !== site.id);
      store.set('ot.railSites', state.railSites);
      if (state.dock.siteId === site.id) closeDock(true);
      if (!state.railSites.some(s => hotkeyHost(s.url) === host)) await saveHotkeys(hotkeys.filter(b => b.site !== host));
      renderRailSites();
    };
  }

  // ---------------------------------------------------------------------------
  // Otterium VPN (the user's own keys or subscription; only the browser uses it)
  // ---------------------------------------------------------------------------
  let vpnPings = {};
  // Country names in the interface language, and in English for search.
  const regionNames = (() => {
    const make = (l) => { try { return new Intl.DisplayNames([l], { type: 'region' }); } catch { return null; } };
    const local = make(document.documentElement.lang || 'ru'), en = make('en');
    return (code) => {
      const c = String(code || '').toUpperCase();
      let a = '', b = '';
      try { a = (local && local.of(c)) || ''; } catch {}
      try { b = (en && en.of(c)) || ''; } catch {}
      return { local: a || b || c, en: b };
    };
  })();
  const flagImg = (code) => {
    const img = document.createElement('img');
    img.className = 'vpn-flag'; img.alt = ''; img.draggable = false; img.decoding = 'async';
    img.src = `./assets/flags/${code}.png`;
    return img;
  };
  async function refreshVpnBadge() {
    const st = await call('vpn_state', {}, { silent: true });
    const pill = $('#btn-vpn');
    if (!st || !pill) return st;
    const s = st.status || {};
    pill.classList.toggle('on', s.state === 'on');
    pill.classList.toggle('error', s.state === 'error');
    pill.title = s.state === 'on' ? t('VPN включён · {name}', { name: s.server }) : s.state === 'error' ? t('VPN не подключился: {e}', { e: s.error }) : 'Otterium VPN';
    return st;
  }

  function openVpn() {
    if ($('#vpn-list')) return;
    const node = $('#tmpl-vpn').content.firstElementChild.cloneNode(true);
    if (window.OT_I18N) window.OT_I18N.translate(node);
    document.body.appendChild(node);
    call('set_overlay', { open: true }, { silent: true });
    const close = () => { node.remove(); if (!document.querySelector('.modal-backdrop')) call('set_overlay', { open: false }, { silent: true }); };
    node.querySelector('.modal-close').onclick = close;
    node.onclick = (e) => { if (e.target === node) close(); };
    node.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && !document.querySelector('.modal-backdrop .confirm-ok')) { e.preventDefault(); e.stopPropagation(); close(); }
    });
    const $n = (sel) => node.querySelector(sel);
    let st = null, busy = false, seeding = false, lookedUp = false, query = '';

    const setBusy = (text) => {
      busy = !!text;
      node.classList.toggle('vpn-busy', busy);
      if (text) { $n('#vpn-state').textContent = text; $n('#vpn-sub').textContent = st && st.live ? '' : t('Браузер перезапустится, вкладки откроются снова'); }
    };

    const draw = () => {
      const s = (st && st.status) || {};
      const on = !!(st && st.enabled && s.state === 'on');
      const hero = $n('.vpn-hero');
      hero.classList.toggle('on', on);
      hero.classList.toggle('error', s.state === 'error');
      $n('#vpn-power').setAttribute('aria-label', on ? t('Выключить VPN') : t('Включить VPN'));
      if (!busy) {
        $n('#vpn-state').textContent = on ? t('Подключён') : s.state === 'error' ? t('Не подключился') : t('Отключён');
        const sel = st && st.servers.find(x => x.id === st.selected);
        const selName = sel ? (sel.country ? regionNames(sel.country).local : sel.name) : '';
        const sub = $n('#vpn-sub');
        sub.textContent = on ? (selName || s.server)
          : s.state === 'error' ? s.error
          : sel ? t('Сервер: {name}', { name: selName }) : t('Добавьте ключ или подписку');
        if (sel && sel.country && s.state !== 'error') sub.prepend(flagImg(sel.country));
      }
      $n('#vpn-ru').classList.toggle('on', !!(st && st.directRu));
      const list = $n('#vpn-list');
      list.replaceChildren();
      const servers = (st && st.servers) || [];
      $n('#vpn-count').textContent = servers.length ? t('Серверов: {n}', { n: servers.length }) : '';
      $n('#vpn-refresh').classList.toggle('hidden', !(st && st.subs.length));
      $n('#vpn-ping').classList.toggle('hidden', !servers.length);
      $n('#vpn-best').classList.toggle('hidden', !servers.length);
      $n('#vpn-search-box').classList.toggle('hidden', servers.length < 6);
      if (!servers.length) {
        list.appendChild(el('div', 'vpn-empty', seeding ? t('Загружаю бесплатные серверы…') : t('Здесь появятся серверы из ваших ключей и подписок')));
        return;
      }
      const groups = [[null, t('Свои ключи')], ...st.subs.map(x => [x.id, x.free ? t('Бесплатные серверы {n}', { n: x.name.replace(/\D/g, '') }) : (x.name || t('Подписка'))])];
      for (const [subId, title] of groups) {
        const q = query.trim().toLowerCase();
        const items = servers
          .filter(x => (x.sub || null) === subId)
          .map(x => ({ x, r: x.country ? regionNames(x.country) : null }))
          .filter(({ x, r }) => !q || [r && r.local, r && r.en, x.country, x.name].some(v => v && String(v).toLowerCase().includes(q)))
          .sort((a, b) => (a.r ? a.r.local : '\uffff').localeCompare(b.r ? b.r.local : '\uffff') || (vpnPings[a.x.id] ?? 1e9) - (vpnPings[b.x.id] ?? 1e9))
          .map(({ x, r }) => Object.assign({}, x, { region: r }));
        if (!items.length) continue;
        const head = el('div', 'vpn-group');
        const sub = subId && st.subs.find(x => x.id === subId);
        const label = el('span', '', title);
        if (sub && sub.free) label.appendChild(el('small', 'vpn-free', t('публичные, могут быть медленными')));
        head.appendChild(label);
        if (subId) {
          const del = el('button', 'vpn-group-del', t('Удалить подписку'));
          del.type = 'button';
          del.onclick = async () => {
            if (!(await askConfirm(t('Удалить подписку «{name}» и её серверы?', { name: title }), t('Удалить')))) return;
            await call('vpn_remove', { id: subId });
            reload();
          };
          head.appendChild(del);
        }
        list.appendChild(head);
        for (const x of items) {
          const row = el('div', 'vpn-row' + (x.id === st.selected ? ' sel' : ''));
          row.tabIndex = 0;
          const radio = el('span', 'vpn-radio');
          const text = el('div', 'vpn-row-text');
          const title = el('div', 'vpn-name');
          if (x.region) { title.appendChild(flagImg(x.country)); title.appendChild(document.createTextNode(x.region.local)); }
          else { const unk = el('span', 'vpn-flag unknown'); title.append(unk, document.createTextNode(x.country === '' ? t('Страна неизвестна') : t('Определяю страну…'))); }
          row.title = x.name;
          text.append(title, el('div', 'vpn-host', `${x.proto} · ${x.host}`));
          const ping = el('span', 'vpn-ping');
          const ms = vpnPings[x.id];
          if (ms === null) { ping.textContent = t('нет ответа'); ping.classList.add('bad'); }
          else if (typeof ms === 'number') { ping.textContent = ms + ' ' + t('мс'); ping.classList.add(ms < 150 ? 'good' : ms < 350 ? 'mid' : 'bad'); }
          const del = el('button', 'icon-btn vpn-del');
          del.type = 'button'; del.title = t('Удалить'); del.setAttribute('aria-label', t('Удалить'));
          del.innerHTML = ICON_TRASH;
          del.onclick = async (e) => {
            e.stopPropagation();
            if (!(await askConfirm(t('Удалить сервер «{name}»?', { name: x.name }), t('Удалить')))) return;
            await call('vpn_remove', { id: x.id });
            reload();
          };
          const choose = async () => {
            if (busy || x.id === st.selected) return;
            if (st.enabled) setBusy(t('Переключаю сервер…'));
            await call('vpn_select', { id: x.id }, { rethrow: true }).catch(() => null);
            setBusy(''); reload();
          };
          row.onclick = choose;
          row.onkeydown = (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); choose(); } };
          row.append(radio, text, ping, del);
          list.appendChild(row);
        }
      }
    };
    const reload = async () => {
      st = await call('vpn_state', {}, { silent: true });
      draw(); refreshVpnBadge();
      // Countries of new servers are looked up once per opening, in the background.
      if (st && !lookedUp && st.servers.some(x => x.country == null)) {
        lookedUp = true;
        call('vpn_countries', {}, { silent: true }).then(() => { if (node.isConnected) reload(); });
      }
    };
    node.__vpnReload = () => { if (!busy) reload(); };
    $n('#vpn-search').addEventListener('input', (e) => { query = e.target.value; draw(); });

    $n('#vpn-power').onclick = async () => {
      if (busy || !st) return;
      const on = !st.enabled;
      if (on && !st.servers.length) { toast(t('Сначала добавьте ключ или подписку'), true); $n('#vpn-input').focus(); return; }
      setBusy(on ? (st.coreInstalled ? t('Ищу рабочий сервер…') : t('Скачиваю ядро VPN (около 17 МБ)…')) : t('Отключаю…'));
      try { await call('vpn_connect', { on }, { rethrow: true }); } catch {}
      setBusy(''); reload();
    };
    $n('#vpn-add').onsubmit = async (e) => {
      e.preventDefault();
      const input = $n('#vpn-input');
      const text = input.value.trim();
      if (!text) { input.focus(); return; }
      const btn = $n('#vpn-add button');
      btn.disabled = true;
      const n = await call('vpn_add', { text }, { rethrow: true }).catch(() => null);
      btn.disabled = false;
      if (n == null) return;
      input.value = '';
      toast(t('Добавлено серверов: {n}', { n }));
      reload();
    };
    $n('#vpn-refresh').onclick = async () => {
      const b = $n('#vpn-refresh'); b.disabled = true;
      const n = await call('vpn_refresh', {}, { rethrow: true }).catch(() => null);
      b.disabled = false;
      if (n != null) toast(t('Подписки обновлены'));
      reload();
    };
    $n('#vpn-best').onclick = async () => {
      if (busy) return;
      setBusy(t('Ищу самый быстрый сервер…'));
      if (!(st && st.enabled)) $n('#vpn-sub').textContent = '';
      const name = await call('vpn_best', {}, { rethrow: true }).catch(() => null);
      setBusy('');
      if (name) toast(t('Выбран сервер: {name}', { name }));
      reload();
    };
    $n('#vpn-ping').onclick = async () => {
      const b = $n('#vpn-ping'); b.disabled = true; b.textContent = t('Проверяю…');
      const res = await call('vpn_ping', {}, { silent: true });
      b.disabled = false; b.textContent = t('Проверить пинг');
      vpnPings = {};
      for (const [id, ms] of (res || [])) vpnPings[id] = ms;
      draw();
    };
    $n('#vpn-ru').onclick = async () => {
      if (busy) return;
      const on = !$n('#vpn-ru').classList.contains('on');
      if (st && st.enabled) setBusy(t('Применяю…'));
      await call('vpn_set_direct_ru', { on }, { rethrow: true }).catch(() => null);
      setBusy(''); reload();
    };
    reload().then(async () => {
      if (!st || st.seeded) return;
      seeding = true; draw();
      await call('vpn_seed', {}, { silent: true });
      seeding = false;
      reload();
    });
  }

  // ---------------------------------------------------------------------------
  // Extensions (Chrome Web Store)
  // ---------------------------------------------------------------------------
  const STORE_RE = /^https:\/\/(chromewebstore\.google\.com\/detail\/|chrome\.google\.com\/webstore\/detail\/)/;
  async function installExtension(link, btn) {
    if (btn) btn.disabled = true;
    toast(t('Устанавливаю расширение…'));
    const name = await call('ext_install', { input: link }, { rethrow: true }).catch(() => null);
    if (btn) btn.disabled = false;
    if (name) {
      toast(t('Установлено: {name}', { name }));
      // A new extension gets its button on the toolbar at once.
      await loadExtBar();
      const x = extCache.find(e => e.name === name);
      if (x && !extPinned().has(x.id)) toggleExtPin(x.id);
    }
    return name;
  }
  function syncStorePill(url) {
    const pill = $('#btn-store-install');
    if (pill) pill.classList.toggle('hidden', !STORE_RE.test(url || ''));
  }

  /* Toolbar of extensions: pinned ones get a button next to the address
     bar; the puzzle button opens the list. Their popup opens right under
     the button, like in other browsers. */
  let extCache = [];
  const extPinned = () => new Set(store.get('ot.extPinned', []) || []);
  const extClosedAt = {};
  function openExtPopup(x, btn) {
    if (Date.now() - (extClosedAt[x.id] || 0) < 350) return; // that click closed it
    // No popup of its own (it opens a side panel in Chrome): its page is
    // shown in the same small window under the button, not in a tab.
    const page = x.popup || x.page;
    if (!page) { toast(t('У этого расширения нет своего окна')); return; }
    const r = btn.getBoundingClientRect();
    btn.classList.add('active');
    call('ext_popup_open', { id: x.id, page, right: r.right, top: r.bottom });
  }
  function drawExtBar() {
    const bar = $('#ext-bar');
    if (!bar) return;
    const pinned = extPinned();
    bar.replaceChildren();
    for (const x of extCache) {
      if (!x.enabled || !pinned.has(x.id)) continue;
      const b = el('button', 'icon-btn ext-btn');
      b.type = 'button'; b.title = x.name; b.setAttribute('aria-label', x.name);
      b.dataset.id = x.id;
      if (x.icon) { const img = document.createElement('img'); img.src = x.icon; img.alt = ''; img.draggable = false; b.appendChild(img); }
      else b.textContent = (x.name || '?').slice(0, 1).toUpperCase();
      b.onclick = () => openExtPopup(x, b);
      bar.appendChild(b);
    }
    $('#btn-ext').classList.toggle('hidden', !extCache.length);
  }
  async function loadExtBar() {
    extCache = (await call('ext_list', {}, { silent: true })) || [];
    drawExtBar();
  }
  function toggleExtPin(id) {
    const p = extPinned();
    if (p.has(id)) p.delete(id); else p.add(id);
    store.set('ot.extPinned', [...p]);
    drawExtBar();
  }

  function openExtensions() {
    if ($('#ext-list')) return;
    const node = $('#tmpl-ext').content.firstElementChild.cloneNode(true);
    if (window.OT_I18N) window.OT_I18N.translate(node);
    document.body.appendChild(node);
    call('set_overlay', { open: true }, { silent: true });
    const close = () => { node.remove(); if (!document.querySelector('.modal-backdrop')) call('set_overlay', { open: false }, { silent: true }); };
    node.querySelector('.modal-close').onclick = close;
    node.onclick = (e) => { if (e.target === node) close(); };
    node.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && !document.querySelector('.modal-backdrop .confirm-ok')) { e.preventDefault(); e.stopPropagation(); close(); }
    });
    const $n = (sel) => node.querySelector(sel);
    const draw = (list) => {
      const box = $n('#ext-list');
      box.replaceChildren();
      if (!list || !list.length) { box.appendChild(el('div', 'vpn-empty', t('Расширений пока нет'))); return; }
      for (const x of list) {
        const row = el('div', 'vpn-row ext-row' + (x.enabled ? '' : ' off'));
        const ic = el('span', 'ext-icon');
        if (x.icon) { const img = document.createElement('img'); img.src = x.icon; img.alt = ''; ic.appendChild(img); }
        else ic.innerHTML = $n('.pw-title-icon').innerHTML;
        const text = el('div', 'vpn-row-text');
        text.append(el('div', 'vpn-name', x.name), el('div', 'vpn-host', x.version ? t('Версия {v}', { v: x.version }) : ''));
        row.append(ic, text);
        if (x.page) {
          const open = el('button', 'btn btn-sm', t('Открыть'));
          open.type = 'button';
          open.onclick = () => { close(); call('new_tab', { url: `chrome-extension://${x.id}/${x.page}` }); };
          row.appendChild(open);
        }
        const pinned = extPinned().has(x.id);
        const pin = el('button', 'icon-btn ext-pin' + (pinned ? ' on' : ''));
        pin.type = 'button';
        pin.title = pinned ? t('Открепить от панели') : t('Закрепить на панели');
        pin.setAttribute('aria-label', pin.title);
        pin.innerHTML = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M14.5 3.5 20.5 9.5"/><path d="M16.5 5.5 11 11l-4-1-2 2 7 7 2-2-1-4 5.5-5.5"/><path d="M8.5 15.5 4 20"/></svg>';
        pin.onclick = () => { toggleExtPin(x.id); draw(extCache); };
        row.appendChild(pin);
        const tg = el('button', 'toggle' + (x.enabled ? ' on' : ''));
        tg.type = 'button'; tg.setAttribute('role', 'switch'); tg.setAttribute('aria-label', x.name);
        tg.onclick = async () => { await call('ext_enable', { id: x.id, on: !x.enabled }); reload(); };
        const del = el('button', 'icon-btn vpn-del');
        del.type = 'button'; del.title = t('Удалить'); del.setAttribute('aria-label', t('Удалить'));
        del.innerHTML = ICON_TRASH;
        del.onclick = async () => {
          if (!(await askConfirm(t('Удалить расширение «{name}»?', { name: x.name }), t('Удалить')))) return;
          await call('ext_remove', { id: x.id, name: x.name });
          reload();
        };
        row.append(tg, del);
        box.appendChild(row);
      }
    };
    const reload = async () => {
      const list = await call('ext_list', {}, { silent: true });
      extCache = list || []; drawExtBar();
      draw(list);
    };
    $n('#ext-add').onsubmit = async (e) => {
      e.preventDefault();
      const input = $n('#ext-input');
      if (!input.value.trim()) { input.focus(); return; }
      if (await installExtension(input.value.trim(), $n('#ext-add button'))) { input.value = ''; reload(); }
    };
    $n('#ext-store').onclick = () => { close(); call('new_tab', { url: 'https://chromewebstore.google.com/' }); };
    $n('#ext-list').appendChild(el('div', 'vpn-empty', t('Загружаю…')));
    reload();
  }

  function openPasswordManager() {
    if ($('#pw-list')) return;
    const node = $('#tmpl-passwords').content.firstElementChild.cloneNode(true);
    if (window.OT_I18N) window.OT_I18N.translate(node);
    document.body.appendChild(node);
    call('set_overlay', { open: true }, { silent: true });
    const close = () => {
      node.remove();
      pwItems = [];
      call('set_overlay', { open: false }, { silent: true });
    };
    node.querySelector('.modal-close').onclick = close;
    node.onclick = (e) => { if (e.target === node) close(); };
    node.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && !document.querySelector('.modal-backdrop .confirm-ok')) { e.preventDefault(); e.stopPropagation(); close(); }
    });
    $('#pw-search').oninput = drawPasswords;
    $('#set-pw-add').onclick = () => {
      const f = $('#pw-form');
      f.classList.toggle('hidden');
      if (!f.classList.contains('hidden')) $('#pw-new-site').focus();
    };
    $('#pw-form').onsubmit = async (e) => {
      e.preventDefault();
      const site = $('#pw-new-site').value.trim();
      if (!site) { $('#pw-new-site').focus(); return; }
      const ok = await call('password_add', { site, username: $('#pw-new-user').value, password: $('#pw-new-pass').value }, { rethrow: true }).then(() => true, () => false);
      if (!ok) return;
      $('#pw-form').reset();
      $('#pw-form').classList.add('hidden');
      toast(t('Пароль сохранён'));
      renderPasswords();
    };
    $('#set-pw-clear').onclick = async () => {
      if (!(await askConfirm(t('Удалить все пароли?'), t('Удалить все'), t('Все сохранённые пароли будут удалены с этого компьютера.')))) return;
      await call('passwords_clear');
      renderPasswords();
    };
    const file = $('#set-pw-file');
    $('#set-pw-import').onclick = () => file.click();
    file.onchange = async () => {
      const f = file.files && file.files[0];
      file.value = '';
      if (!f) return;
      if (f.size > 20 * 1024 * 1024) { toast(t('Файл слишком большой'), true); return; }
      const text = await f.text();
      const r = await call('passwords_import_csv', { text });
      if (!r) return;
      toast(t('Импортировано: {added}, обновлено: {updated}, пропущено: {skipped}', r));
      renderPasswords();
    };
    renderPasswords();
    $('#pw-search').focus();
  }

  function bindPasswords() {
    $('#pwbar-save').onclick = () => answerPasswordOffer('save');
    $('#pwbar-later').onclick = () => answerPasswordOffer('dismiss');
    $('#pwbar-never').onclick = () => answerPasswordOffer('never');
    $('#set-pw-offer').onclick = async () => {
      const b = $('#set-pw-offer');
      const on = !b.classList.contains('on');
      b.classList.toggle('on', on);
      const cfg = await call('update_settings', { update: { offerPasswords: on } });
      if (cfg) state.config = cfg;
    };
    $('#set-pw-open').onclick = openPasswordManager;
  }

  async function wireEvents() {
    await listen('tabs', e => applyTabs(e.payload));
    await listen('nav', e => applyNav(e.payload));
    await listen('config-changed', e => {
      state.config = e.payload;
      updateStartPlaceholder();
      if (!dom.settingsView.classList.contains('hidden')) renderSettingsView();
    });
    await listen('fullscreen-changed', e => applyFullscreen(!!e.payload));
    await listen('focus-omnibox', () => {
      if (state.nav.url) { dom.omnibox.focus(); dom.omnibox.select(); }
      else { clearStartInput(); dom.startInput.focus(); }
    });
    await listen('menu-action', e => handleMenuAction(e.payload));
    await listen('menu-closed', () => { menuClosedAt = Date.now(); dom.menuBtn.classList.remove('active'); });
    await listen('shortcut', e => handleShortcut(String(e.payload || '')));
    await listen('password-offer', e => showPasswordOffer(e.payload));
    await listen('vpn-error', e => toast(String(e.payload || ''), true));
    await listen('media-state', (e) => {
      const p = e.payload || {};
      if (!p.label || !p.state) return;
      media[p.label] = Object.assign(p.state, { at: Date.now() });
      // Volume changed in the mini player: remember it for the site.
      const vUrl = p.label === dockLabel ? nativeDockUrl : (player && p.label === player.label ? player.url : null);
      if (vUrl && typeof p.state.volume === 'number' && Math.abs(dockVolume(vUrl) - p.state.volume) > 0.004) {
        const m = store.get('ot.dockVol', {}) || {};
        m[vUrl] = p.state.volume; store.set('ot.dockVol', m);
        if (p.label === dockLabel && $('#dock-vol-range')) { $('#dock-vol-range').value = Math.round(p.state.volume * 100); $('#dock-vol-val').textContent = Math.round(p.state.volume * 100) + '%'; }
      }
      if (player && p.label === player.label) drawPlayer();
    });
    await listen('player-changed', () => refreshPlayer());
    await listen('page-zoom', (e) => onPageZoom(e.payload));
    await listen('ctx-action', (e) => { const f = CTX[e.payload]; if (f) f(); });
    // A page menu closed without a choice gives the page its menu back.
    await listen('ctx-closed', () => { if (dropKind) { dropClosedKind = dropKind; dropClosedAt = Date.now(); dropKind = ''; $$('#btn-dl, #btn-ext').forEach(b => b.classList.remove('active')); } });
    await listen('ctx-closed', () => { const r = pageMenuReq; if (r) setTimeout(() => { if (pageMenuReq === r) { pageMenuReq = 0; call('page_menu_pick', { req: r, command: -1 }, { silent: true }); } }, 250); });
    await listen('page-menu', (e) => onPageMenu(e.payload));
    await listen('downloads', (e) => onDownloads(e.payload));
    await listen('download-started', () => { const b = $('#btn-dl'); if (b) { b.classList.remove('pop'); void b.offsetWidth; b.classList.add('pop'); } if ((state.config || {}).downloadPopup !== false) setTimeout(() => openDownloadsMenu(true), 60); });
    onDownloads(await call('downloads_list', {}, { silent: true }));
    await listen('ext-popup-closed', (e) => {
      extClosedAt[e.payload] = Date.now();
      document.querySelectorAll('.ext-btn.active').forEach(b => b.classList.remove('active'));
    });
    await listen('vpn-changed', () => {
      refreshVpnBadge();
      const back = [...document.querySelectorAll('.modal-backdrop')].find(b => b.__vpnReload);
      if (back) back.__vpnReload();
    });
    await listen('hotkey-captured', e => { if (hotkeyRecord) hotkeyRecord.done(e.payload || null); });
    await listen('hotkey-toggle-site', e => {
      const { site: host, open } = e.payload || {};
      const site = state.railSites.find(s => hotkeyHost(s.url) === host);
      if (!site) return;
      if (open) { if (!(state.dock.open && state.dock.siteId === site.id)) openSiteDock(site.id); }
      else toggleSiteDock(site.id);
    });
    await listen('hotkey-no-site', e => {
      const host = String(e.payload || '');
      const site = state.railSites.find(s => hotkeyHost(s.url) === host);
      toast(t('«{name}» не открыт — откройте его на боковой панели', { name: site ? site.name : host }), true);
    });
  }

  /* Selected text in the address bar or a search box is let go when you
     click anywhere else, like in other browsers. A click on a page goes to
     another view, so the window losing focus counts as that click. */
  function dropSelection(keep) {
    const a = document.activeElement;
    if (a && a !== keep && (a.tagName === 'INPUT' || a.tagName === 'TEXTAREA')) {
      try { const end = a.selectionEnd; a.setSelectionRange(end, end); } catch {}
      a.blur();
    }
    const sel = window.getSelection && window.getSelection();
    if (sel && !sel.isCollapsed && !(keep && keep.contains && sel.anchorNode && keep.contains(sel.anchorNode))) sel.removeAllRanges();
  }
  function bindSelectionDrop() {
    window.addEventListener('blur', () => dropSelection(null));
  }

  async function main() {
    bindSelectionDrop();
    bindSupport();
    bindPlayer();
    $('#btn-ext').onclick = () => openExtMenu();
    $('#btn-dl').onclick = () => openDownloadsMenu();
    // Widths of tabs come back to normal when the mouse leaves the strip.
    dom.tabs.addEventListener('pointerleave', () => { if (lockedTabW) { lockedTabW = 0; renderTabs(); } });
    // The mouse can leave the window without passing over the strip's edge.
    const unlockTabs = () => { if (lockedTabW) { lockedTabW = 0; renderTabs(); } };
    document.documentElement.addEventListener('mouseleave', unlockTabs);
    window.addEventListener('blur', unlockTabs);
    // Right click on the empty strip or "+": recently closed tabs.
    dom.tabs.addEventListener('contextmenu', (e) => { if (!e.target.closest('.tab')) { e.preventDefault(); closedTabsMenu(e.clientX, e.clientY); } });
    $('#btn-new-tab') && ($('#btn-new-tab').oncontextmenu = (e) => { e.preventDefault(); closedTabsMenu(e.clientX, e.clientY); });
    loadExtBar();
    $('#btn-zoom').onclick = () => { if (state.activeId) call('set_page_zoom', { id: state.activeId, zoom: 1 }, { silent: true }); };
    bindWindow(); bindMenu(); bindNav(); bindRail(); bindSettings(); bindPasswords(); bindFind(); bindKeyboard(); bindDockResizer(); bindWallpaper();
    applyWallpaper(); renderSpeedDial(); renderRailSites(); applyLayoutClasses(); updateStartPlaceholder();
    new ResizeObserver(scheduleLayout).observe(dom.chrome);
    new ResizeObserver(scheduleLayout).observe(dom.rail);
    new ResizeObserver(scheduleLayout).observe(dom.dock);
    new ResizeObserver(scheduleLayout).observe(dom.dockBody);
    window.addEventListener('resize', scheduleLayout);
    const savedZoom = Number(store.get('ot.uiZoom', 100)) || 100;
    if (savedZoom !== 100) await applyUiZoom(savedZoom);
    reportLayout();

    await wireEvents();
    loadHotkeys().then(renderRailSites);
    refreshVpnBadge();
    $('#btn-vpn').onclick = openVpn;
    $('#btn-store-install').onclick = (e) => installExtension(state.nav.url || '', e.currentTarget);
    const data = await call('init');
    if (!data) { toast(t('Не удалось запустить Otterium'), true); return; }
    state.config = data.config;
    state.version = data.version;
    applyTabs({ tabs: data.tabs, activeId: data.activeId });
    applyNav(data.nav);
    updateStartPlaceholder();
    if (!data.nav?.url) { clearStartInput(); dom.startInput.focus(); }
    if (!store.get('ot.tourDone', false)) setTimeout(() => startTour(), 600);
    else if (tourNews().length) setTimeout(() => startTour(true), 1200);
    else setTimeout(maybeAskDefaultBrowser, 1500);
    setTimeout(checkForUpdate, 5000);
  }

  document.addEventListener('DOMContentLoaded', main);
})();
