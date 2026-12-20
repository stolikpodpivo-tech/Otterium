// Otterium for Android and iOS: a compact version of the desktop browser.
// Pages open in one frame. Multi-window tabs and WebView2 tuning stay desktop-only.
(() => {
  'use strict';

  const KEY = 'ot.mobile.v2';
  const T = {
    ru: {
      tagline: 'Быстрый и приватный браузер',
      search: 'Поиск или адрес',
      tabs: 'Вкладки', newTab: '+ Новая вкладка', close: 'Закрыть вкладку', menu: 'Меню',
      theme: 'Тема', dark: 'Тёмная', light: 'Светлая', lang: 'Язык',
      furry: 'Furry-режим', support: 'Поддержать Otterium', version: 'Версия',
      dev: 'Разработчик', sponsor: 'Спонсор', reload: 'Обновить', back: 'Назад', forward: 'Вперёд', home: 'Главная',
      tabNew: 'Новая вкладка',
    },
    en: {
      tagline: 'Fast and private browser',
      search: 'Search or address', tabs: 'Tabs', newTab: '+ New tab', close: 'Close tab', menu: 'Menu',
      theme: 'Theme', dark: 'Dark', light: 'Light', lang: 'Language',
      furry: 'Furry mode', support: 'Support Otterium', version: 'Version',
      dev: 'Developer', sponsor: 'Sponsor', reload: 'Reload', back: 'Back', forward: 'Forward', home: 'Home',
      tabNew: 'New tab',
    },
  };
  const QUICK = [
    { name: 'Википедия', hint: 'ru.wikipedia.org', url: 'https://ru.wikipedia.org/', color: '#6b7280' },
    { name: 'Wikipedia', hint: 'en.wikipedia.org', url: 'https://en.wikipedia.org/', color: '#4b5563' },
    { name: 'Хабр', hint: 'habr.com', url: 'https://habr.com/ru/', color: '#2563eb' },
    { name: 'DuckDuckGo', hint: 'duckduckgo.com', url: 'https://duckduckgo.com/', color: '#ea580c' },
  ];
  const SUPPORT_URL = 'https://www.donationalerts.com/';

  const $ = (id) => document.getElementById(id);
  const el = {
    top: $('top'), addrText: $('addr-text'), home: $('home'), frame: $('frame'), load: $('load'),
    addr: $('addr'), search: $('search'), tiles: $('tiles'), tabCount: $('tab-count'),
    back: $('back'), forward: $('forward'), sheet: $('sheet'), tabList: $('tab-list'),
    menu: $('menu'),
  };

  let tabs = [];
  let active = 0;
  let nextId = 1;
  let prefs = { theme: 'dark', lang: 'ru', furry: false };

  // ---------- helpers ----------

  const L = () => T[prefs.lang] || T.ru;

  function newTab(url = null) {
    return { id: nextId++, url, hist: url ? [url] : [], pos: url ? 0 : -1 };
  }

  // Turns typed text into a URL, or into a search query.
  function toUrl(input) {
    const text = input.trim();
    if (!text) return null;
    if (/^https?:\/\//i.test(text)) return text;
    if (!/\s/.test(text) && /\.[a-z]{2,}$/i.test(text)) return 'https://' + text;
    return 'https://duckduckgo.com/?q=' + encodeURIComponent(text);
  }

  function hostOf(url) {
    try { return new URL(url).hostname.replace(/^www\./, ''); } catch { return url || ''; }
  }

  function save() {
    try {
      localStorage.setItem(KEY, JSON.stringify({ active, prefs, tabs: tabs.map((t) => ({ url: t.url, hist: t.hist, pos: t.pos })) }));
    } catch { /* storage unavailable: still works */ }
  }

  function restore() {
    try {
      const d = JSON.parse(localStorage.getItem(KEY) || 'null');
      if (d) {
        prefs = { ...prefs, ...(d.prefs || {}) };
        if (Array.isArray(d.tabs) && d.tabs.length) {
          tabs = d.tabs.map((t) => ({ ...newTab(null), url: t.url, hist: t.hist || [], pos: t.pos ?? -1 }));
          active = Math.min(Math.max(0, d.active || 0), tabs.length - 1);
        }
      }
    } catch { /* ignore broken data */ }
    if (!tabs.length) tabs = [newTab()];
  }

  // ---------- rendering ----------

  function applyPrefs() {
    document.body.classList.toggle('light', prefs.theme === 'light');
    document.body.classList.toggle('furry', !!prefs.furry);
    document.documentElement.lang = prefs.lang;
    const s = L();
    $('tagline').textContent = s.tagline;
    el.addr.placeholder = s.search;
    $('tab-new').textContent = s.newTab;
    $('sheet-title').textContent = s.tabs;
    $('menu-title').textContent = s.menu;
    $('l-theme').textContent = s.theme;
    $('l-lang').textContent = s.lang;
    $('l-furry').textContent = s.furry;
    $('support').textContent = s.support;
    $('a-version').textContent = s.version + ' 0.1.1';
    $('a-dev').textContent = s.dev;
    $('a-sponsor').textContent = s.sponsor;
    $('reload').setAttribute('aria-label', s.reload);
    el.back.setAttribute('aria-label', s.back);
    el.forward.setAttribute('aria-label', s.forward);
    $('home-btn').setAttribute('aria-label', s.home);
    document.querySelectorAll('[data-theme]').forEach((b) => b.classList.toggle('on', b.dataset.theme === prefs.theme));
    document.querySelectorAll('[data-lang]').forEach((b) => b.classList.toggle('on', b.dataset.lang === prefs.lang));
    const f = $('furry');
    f.setAttribute('aria-pressed', String(!!prefs.furry));
  }

  function renderTiles() {
    el.tiles.innerHTML = '';
    QUICK.forEach((q) => {
      const b = document.createElement('button');
      b.type = 'button';
      const dot = document.createElement('div');
      dot.className = 'dot';
      dot.style.background = q.color;
      dot.textContent = q.name.charAt(0);
      const label = document.createElement('span');
      label.textContent = q.name;
      b.append(dot, label);
      b.onclick = () => navigate(q.url);
      el.tiles.appendChild(b);
    });
  }

  function render() {
    const t = tabs[active];
    if (t.url) {
      el.home.hidden = true;
      el.frame.hidden = false;
      el.top.hidden = false;
      el.addrText.textContent = hostOf(t.url);
      el.load.hidden = false;
      if (el.frame.getAttribute('src') !== t.url) el.frame.src = t.url;
    } else {
      el.frame.hidden = true;
      el.frame.removeAttribute('src');
      el.load.hidden = true;
      el.top.hidden = true;
      el.home.hidden = false;
    }
    el.addr.value = '';
    el.back.disabled = t.pos <= 0;
    el.forward.disabled = t.pos >= t.hist.length - 1;
    el.tabCount.textContent = String(tabs.length);
    renderSheet();
    save();
  }

  function renderSheet() {
    el.tabList.innerHTML = '';
    tabs.forEach((t, i) => {
      const li = document.createElement('li');
      if (i === active) li.classList.add('active');
      const open = document.createElement('button');
      open.type = 'button';
      open.className = 'open';
      open.textContent = t.url ? hostOf(t.url) : L().tabNew;
      open.onclick = () => { active = i; hideSheets(); render(); };
      const close = document.createElement('button');
      close.type = 'button';
      close.className = 'close';
      close.setAttribute('aria-label', L().close);
      close.textContent = '×';
      close.onclick = (e) => { e.stopPropagation(); closeTab(i); };
      li.append(open, close);
      el.tabList.appendChild(li);
    });
  }

  // ---------- navigation ----------

  function navigate(input) {
    const url = toUrl(input);
    if (!url) return;
    const t = tabs[active];
    t.hist = t.hist.slice(0, t.pos + 1);
    t.hist.push(url);
    t.pos = t.hist.length - 1;
    t.url = url;
    el.addr.blur();
    render();
  }

  function step(delta) {
    const t = tabs[active];
    const next = t.pos + delta;
    if (next < 0 || next >= t.hist.length) return;
    t.pos = next;
    t.url = t.hist[next];
    render();
  }

  function goHome() {
    tabs[active].url = null;
    render();
  }

  function reload() {
    const t = tabs[active];
    if (!t.url) return;
    el.load.hidden = false;
    el.frame.removeAttribute('src');
    el.frame.src = t.url;
  }

  function addTab(url) {
    tabs.push(newTab());
    active = tabs.length - 1;
    if (url) navigate(url); else render();
  }

  function closeTab(i) {
    tabs.splice(i, 1);
    if (!tabs.length) tabs = [newTab()];
    if (active >= tabs.length) active = tabs.length - 1;
    else if (i < active) active -= 1;
    render();
  }

  function hideSheets() {
    el.sheet.hidden = true;
    el.menu.hidden = true;
  }

  // ---------- events ----------

  el.search.addEventListener('submit', (e) => { e.preventDefault(); navigate(el.addr.value); });
  el.frame.addEventListener('load', () => { el.load.hidden = true; });

  el.back.onclick = () => step(-1);
  el.forward.onclick = () => step(1);
  $('home-btn').onclick = goHome;
  $('reload').onclick = reload;
  $('tabs-btn').onclick = () => { renderSheet(); el.sheet.hidden = false; };
  $('sheet-close').onclick = hideSheets;
  $('tab-new').onclick = () => { hideSheets(); addTab(); };
  $('menu-btn').onclick = () => { applyPrefs(); el.menu.hidden = false; };
  $('menu-close').onclick = hideSheets;
  el.sheet.addEventListener('click', (e) => { if (e.target === el.sheet) hideSheets(); });
  el.menu.addEventListener('click', (e) => { if (e.target === el.menu) hideSheets(); });

  document.querySelectorAll('[data-theme]').forEach((b) => {
    b.onclick = () => { prefs.theme = b.dataset.theme; applyPrefs(); save(); };
  });
  document.querySelectorAll('[data-lang]').forEach((b) => {
    b.onclick = () => { prefs.lang = b.dataset.lang; applyPrefs(); renderTiles(); render(); };
  });
  $('furry').onclick = () => { prefs.furry = !prefs.furry; applyPrefs(); save(); };
  $('support').onclick = () => { window.open(SUPPORT_URL, '_blank'); };

  document.addEventListener('visibilitychange', () => { if (document.hidden) save(); });
  window.addEventListener('pagehide', save);

  // ---------- start ----------

  restore();
  applyPrefs();
  renderTiles();
  render();
})();
