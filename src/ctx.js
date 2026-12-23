/* Context menus of Otterium's own interface (see ctx_menu.rs). */
(() => {
  'use strict';
  const T = window.__TAURI__;
  if (!T) return;
  const invoke = (cmd, args) => T.core.invoke(cmd, args).catch(() => {});
  const list = document.getElementById('list');
  const search = document.getElementById('search');
  const title = document.getElementById('title');
  let items = [], buttons = [], sel = -1, openedAt = 0, passive = false;

  const close = () => invoke('hide_ctx');
  const choose = (b) => { if (b && !b.disabled) invoke('ctx_choose', { id: b.dataset.id }); };
  function select(i) {
    if (!buttons.length) return;
    sel = (i + buttons.length) % buttons.length;
    buttons.forEach((b, n) => b.classList.toggle('sel', n === sel));
    buttons[sel].scrollIntoView({ block: 'nearest' });
  }
  function draw() {
    const q = search.hidden ? '' : search.value.trim().toLowerCase();
    list.replaceChildren();
    buttons = []; sel = -1;
    for (const it of items) {
      if (it.sep) { if (!q) list.appendChild(Object.assign(document.createElement('div'), { className: 'sep' })); continue; }
      if (q && !String(it.label || '').toLowerCase().includes(q) && !String(it.hint || '').toLowerCase().includes(q)) continue;
      const b = document.createElement('button');
      b.className = 'item' + (it.danger ? ' danger' : '');
      b.type = 'button'; b.dataset.id = it.id; b.disabled = !!it.disabled;
      b.setAttribute('role', 'menuitem');
      const ic = document.createElement('span'); ic.className = 'ic';
      if (it.svg) ic.innerHTML = it.svg; // markup from Otterium's own code
      else if (it.img && /^(https:|data:image\/)/.test(it.img)) {
        const img = new Image(); img.alt = ''; img.referrerPolicy = 'no-referrer'; img.src = it.img; img.onerror = () => img.remove(); ic.appendChild(img);
      }
      const label = document.createElement('span'); label.className = 'label'; label.textContent = it.label || '';
      if (it.sub !== undefined || it.bar !== undefined) {
        // Two lines: name, then status (and a progress bar).
        b.classList.add('two');
        const col = document.createElement('span'); col.className = 'txt';
        col.appendChild(label);
        const sub = document.createElement('span'); sub.className = 'sub' + (it.subWarn ? ' warn' : ''); sub.textContent = it.sub || '';
        col.appendChild(sub);
        if (typeof it.bar === 'number') {
          const bar = document.createElement('span'); bar.className = 'bar' + (it.bar < 0 ? ' wait' : '');
          const fill = document.createElement('i'); fill.style.width = (it.bar < 0 ? 30 : Math.round(it.bar * 100)) + '%';
          bar.appendChild(fill); col.appendChild(bar);
        }
        b.append(ic, col);
      } else b.append(ic, label);
      if (it.hint) { const h = document.createElement('span'); h.className = 'hint'; h.textContent = it.hint; b.appendChild(h); }
      for (const a of it.actions || []) {
        const x = document.createElement('span'); x.className = 'act'; x.title = a.title || ''; x.setAttribute('role', 'button');
        x.innerHTML = a.svg || ''; // markup from Otterium's own code
        x.onclick = (e) => { e.stopPropagation(); invoke(a.keep ? 'ctx_act' : 'ctx_choose', { id: a.id }); };
        b.appendChild(x);
      }
      b.onclick = () => choose(b);
      b.onmouseenter = () => { sel = buttons.indexOf(b); buttons.forEach((x, n) => x.classList.toggle('sel', n === sel)); };
      list.appendChild(b); buttons.push(b);
    }
    if (!buttons.length && passive) { report(); return; }
    if (!buttons.length) list.appendChild(Object.assign(document.createElement('div'), { className: 'empty', textContent: search.dataset.empty || '—' }));
    report();
  }
  function report() {
    requestAnimationFrame(() => {
      const r = document.body.getBoundingClientRect();
      invoke('set_ctx_size', { width: Math.ceil(r.width), height: Math.ceil(r.height) });
    });
  }
  function open(p) {
    if (!p) return;
    openedAt = Date.now();
    items = Array.isArray(p.items) ? p.items : [];
    const again = passive && p.passive;
    passive = !!p.passive;
    document.body.classList.toggle('passive', passive);
    document.body.style.width = p.width ? p.width + 'px' : '';
    document.body.style.maxWidth = p.width ? 'none' : '';
    title.hidden = !p.title; title.textContent = p.title || '';
    search.hidden = !p.search; search.value = '';
    search.placeholder = p.searchPlaceholder || '';
    draw();
    if (again) return; // the list is updated while typing: no animation
    document.body.classList.remove('anim'); void document.body.offsetWidth; document.body.classList.add('anim');
    if (passive) return;
    if (p.search) search.focus(); else document.body.focus();
  }
  search.addEventListener('input', draw);
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') { e.preventDefault(); close(); }
    else if (e.key === 'ArrowDown') { e.preventDefault(); select(sel + 1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); select(sel - 1); }
    else if (e.key === 'Enter') { e.preventDefault(); choose(buttons[sel >= 0 ? sel : 0]); }
  });
  // A click anywhere else closes it (ignore the focus bounce while showing).
  window.addEventListener('blur', () => { if (!passive && Date.now() - openedAt > 300) close(); });
  T.event.listen('ctx-update', (e) => {
    items = Array.isArray(e.payload) ? e.payload : items;
    const keep = list.scrollTop;
    draw();
    list.scrollTop = keep;
  });
  T.event.listen('ctx-select', (e) => {
    const i = Number(e.payload);
    sel = i;
    buttons.forEach((b, n) => b.classList.toggle('sel', n === i));
    if (buttons[i]) buttons[i].scrollIntoView({ block: 'nearest' });
  });
  T.event.listen('ctx-open', (e) => open(e.payload));
  invoke('ctx_payload').then(open);
})();
