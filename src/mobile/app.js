// Otterium for Android/iOS: one screen, pages open in a frame.
// Desktop-only features (multiple WebView2 windows, sidebar, themes) are not here.
(() => {
  'use strict';

  const KEY = 'ot.mobile.v1';
  const QUICK = [
    { name: 'Википедия', hint: 'ru.wikipedia.org', url: 'https://ru.wikipedia.org/' },
    { name: 'Wikipedia', hint: 'en.wikipedia.org', url: 'https://en.wikipedia.org/' },
    { name: 'Хабр', hint: 'habr.com', url: 'https://habr.com/ru/' },
    { name: 'DuckDuckGo', hint: 'поиск', url: 'https://duckduckgo.com/' },
  ];

  const $ = (id) => document.getElementById(id);
  const addr = $('addr');
  const addrForm = $('addr-form');
  const frame = $('frame');
  const home = $('home');
  const load = $('load');
  const sheet = $('sheet');
  const tabList = $('tab-list');
  const tabCount = $('tab-count');
  const backBtn = $('back');
  const fwdBtn = $('forward');

  let tabs = [];
  let active = 0;
  let nextId = 1;

  // ---------- helpers ----------

  function newTabObj(url) {
    return { id: nextId++, url: url || null, hist: url ? [url] : [], pos: url ? 0 : -1 };
  }

  function cur() {
    return tabs[active];
  }

  // Turns what the user typed into a URL: an address, or a search query.
  function toUrl(input) {
    const text = input.trim();
    if (!text) return null;
    if (/^https?:\/\//i.test(text)) return text;
    if (/^[^\s]+\.[^\s]{2,}$/.test(text) && !/\s/.test(text)) return 'https://' + text;
    return 'https://duckduckgo.com/?q=' + encodeURIComponent(text);
  }

  function hostOf(url) {
    try {
      return new URL(url).hostname.replace(/^www\./, '');
    } catch {
      return url || '';
    }
  }

  function save() {
    try {
      const data = {
        active,
        tabs: tabs.map((t) => ({ url: t.url, hist: t.hist, pos: t.pos })),
      };
      localStorage.setItem(KEY, JSON.stringify(data));
    } catch { /* storage full or disabled: browsing still works */ }
  }

  function restore() {
    try {
      const data = JSON.parse(localStorage.getItem(KEY) || 'null');
      if (data && Array.isArray(data.tabs) && data.tabs.length) {
        tabs = data.tabs.map((t) => ({ ...newTabObj(null), url: t.url, hist: t.hist || [], pos: t.pos ?? -1 }));
        active = Math.min(Math.max(0, data.active || 0), tabs.length - 1);
        return;
      }
    } catch { /* ignore broken data */ }
    tabs = [newTabObj(null)];
    active = 0;
  }

  // ---------- rendering ----------

  function showPage(url) {
    if (url) {
      home.hidden = true;
      frame.hidden = false;
      load.hidden = false;
      if (frame.getAttribute('src') !== url) frame.src = url;
    } else {
      frame.hidden = true;
      frame.removeAttribute('src');
      load.hidden = true;
      home.hidden = false;
    }
  }

  function render() {
    const t = cur();
    showPage(t.url);
    addr.value = t.url ? t.url : '';
    backBtn.disabled = t.pos <= 0;
    fwdBtn.disabled = t.pos >= t.hist.length - 1;
    tabCount.textContent = String(tabs.length);
    renderSheet();
    save();
  }

  function renderSheet() {
    tabList.innerHTML = '';
    tabs.forEach((t, i) => {
      const li = document.createElement('li');
      if (i === active) li.classList.add('active');

      const open = document.createElement('button');
      open.type = 'button';
      open.className = 'open';
      open.textContent = t.url ? hostOf(t.url) : 'Новая вкладка';
      open.onclick = () => { active = i; hideSheet(); render(); };

      const close = document.createElement('button');
      close.type = 'button';
      close.className = 'close';
      close.setAttribute('aria-label', 'Закрыть вкладку');
      close.textContent = '×';
      close.onclick = (e) => { e.stopPropagation(); closeTab(i); };

      li.append(open, close);
      tabList.appendChild(li);
    });
  }

  function quickButtons() {
    const box = $('quick');
    QUICK.forEach((q) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.innerHTML = '<b></b><span></span>';
      b.querySelector('b').textContent = q.name;
      b.querySelector('span').textContent = q.hint;
      b.onclick = () => navigate(q.url);
      box.appendChild(b);
    });
  }

  // ---------- navigation ----------

  function navigate(input) {
    const url = toUrl(input);
    if (!url) return;
    const t = cur();
    t.hist = t.hist.slice(0, t.pos + 1);
    t.hist.push(url);
    t.pos = t.hist.length - 1;
    t.url = url;
    load.hidden = false;
    render();
    addr.blur();
  }

  function goBack() {
    const t = cur();
    if (t.pos <= 0) return;
    t.pos -= 1;
    t.url = t.hist[t.pos];
    render();
  }

  function goForward() {
    const t = cur();
    if (t.pos >= t.hist.length - 1) return;
    t.pos += 1;
    t.url = t.hist[t.pos];
    render();
  }

  function goHome() {
    cur().url = null;
    render();
  }

  function reload() {
    const t = cur();
    if (!t.url) return;
    load.hidden = false;
    frame.removeAttribute('src');
    frame.src = t.url;
  }

  function newTab(url) {
    tabs.push(newTabObj(null));
    active = tabs.length - 1;
    if (url) navigate(url);
    else render();
  }

  function closeTab(i) {
    tabs.splice(i, 1);
    if (!tabs.length) tabs = [newTabObj(null)];
    if (active >= tabs.length) active = tabs.length - 1;
    else if (i < active) active -= 1;
    render();
  }

  function showSheet() {
    renderSheet();
    sheet.hidden = false;
  }

  function hideSheet() {
    sheet.hidden = true;
  }

  // ---------- events ----------

  addrForm.addEventListener('submit', (e) => {
    e.preventDefault();
    navigate(addr.value);
  });

  addr.addEventListener('focus', () => addr.select());

  frame.addEventListener('load', () => { load.hidden = true; });

  backBtn.onclick = goBack;
  fwdBtn.onclick = goForward;
  $('home-btn').onclick = goHome;
  $('stop').onclick = reload;
  $('new-btn').onclick = () => newTab();
  $('tabs-btn').onclick = showSheet;
  $('sheet-close').onclick = hideSheet;
  $('tab-new').onclick = () => { hideSheet(); newTab(); };
  sheet.addEventListener('click', (e) => { if (e.target === sheet) hideSheet(); });

  // Keep the state when the app goes to the background.
  document.addEventListener('visibilitychange', () => { if (document.hidden) save(); });
  window.addEventListener('pagehide', save);

  // ---------- start ----------

  quickButtons();
  restore();
  render();
})();
