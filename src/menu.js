/* Otterium main menu, shown in its own small view above the page. */
(() => {
  'use strict';
  const T = window.__TAURI__;
  if (!T) return;
  const invoke = (cmd, args) => T.core.invoke(cmd, args).catch(() => {});
  if (window.OT_I18N) window.OT_I18N.translate(document.body);
  T.event.listen('lang-changed', () => location.reload());
  const items = Array.from(document.querySelectorAll('.item'));
  let sel = -1;

  function select(i) {
    sel = (i + items.length) % items.length;
    items.forEach((b, n) => b.classList.toggle('sel', n === sel));
    items[sel].focus({ preventScroll: true });
  }
  function choose(button) { if (button) invoke('menu_action', { id: button.dataset.id }); }
  function close() { invoke('hide_menu'); }

  items.forEach((b, i) => {
    b.addEventListener('click', () => choose(b));
    b.addEventListener('mouseenter', () => { sel = i; items.forEach((x, n) => x.classList.toggle('sel', n === i)); });
  });

  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') { e.preventDefault(); close(); }
    else if (e.key === 'ArrowDown') { e.preventDefault(); select(sel + 1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); select(sel - 1); }
    else if (e.key === 'Home') { e.preventDefault(); select(0); }
    else if (e.key === 'End') { e.preventDefault(); select(items.length - 1); }
    else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); choose(items[sel]); }
  });

  // Clicking anywhere else (page, tabs, other app) closes the menu.
  // (Focus may bounce for a moment while the view is being shown: ignore that.)
  let openedAt = 0;
  window.addEventListener('blur', () => { if (Date.now() - openedAt > 400) close(); });

  T.event.listen('menu-open', () => {
    openedAt = Date.now();
    try { document.documentElement.dataset.theme = JSON.parse(localStorage.getItem('ot.theme')) === 'light' ? 'light' : 'dark'; } catch {}
    try { document.documentElement.dataset.motion = JSON.parse(localStorage.getItem('ot.motion')) === false ? 'off' : 'on'; } catch {}
    sel = -1;
    items.forEach(b => b.classList.remove('sel'));
    document.body.focus();
    // Replay the opening animation each time the menu is shown.
    document.body.classList.remove('anim');
    void document.body.offsetWidth;
    document.body.classList.add('anim');
  });

  // Width follows the longest item (translations differ a lot in length).
  const report = () => {
    document.body.style.width = 'max-content';
    const w = Math.min(440, Math.max(260, Math.ceil(document.body.getBoundingClientRect().width)));
    document.body.style.width = w + 'px';
    const r = document.body.getBoundingClientRect();
    invoke('set_menu_size', { width: w, height: Math.ceil(r.height) });
  };
  if (document.readyState === 'complete') report(); else window.addEventListener('load', report);
})();
