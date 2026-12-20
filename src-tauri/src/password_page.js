// Otterium password manager: runs in the main frame of every web page.
// When the page shows a login form it asks the browser which accounts are
// saved for this site (user names only) and shows them in a small list under
// the login or password field. Picking one asks the browser for that one
// password and fills the form. A login the user submits is reported so the
// browser can offer to save it. The browser decides which site a message
// belongs to.
(() => {
  'use strict';
  const wv = window.chrome && window.chrome.webview;
  if (!wv || window.top !== window || window.__otpw) return;
  window.__otpw = true;
  const PREFIX = 'otpw:';
  const send = (o) => { try { wv.postMessage(PREFIX + JSON.stringify(o)); } catch (e) { /* page closing */ } };

  const visible = (el) => !!(el.offsetWidth || el.offsetHeight || el.getClientRects().length);
  const typeOf = (el) => (el.getAttribute('type') || 'text').toLowerCase();
  const isPw = (el) => el && el.tagName === 'INPUT' && typeOf(el) === 'password';
  const isNewPw = (el) => (el.getAttribute('autocomplete') || '').includes('new-password');
  const pwFields = () => [...document.querySelectorAll('input[type="password"]')].filter((el) => visible(el) && !el.disabled);
  const USER_RE = /user|login|email|e-mail|mail|phone|account|identifier|логин|почт|телефон/i;

  function isUserField(el) {
    if (!el || el.tagName !== 'INPUT' || el.disabled || el.readOnly) return false;
    const type = typeOf(el);
    if (!['text', 'email', 'tel', ''].includes(type)) return false;
    const ac = (el.getAttribute('autocomplete') || '').toLowerCase();
    if (ac.includes('username') || ac === 'email' || type === 'email') return true;
    return USER_RE.test([el.name, el.id, el.getAttribute('placeholder'), el.getAttribute('aria-label')].join(' '));
  }

  // The login field is the last visible text/email field before the password.
  function userFieldFor(pw) {
    const scope = pw.form || document;
    let best = null;
    for (const el of scope.querySelectorAll('input')) {
      if (el === pw) break;
      if (['text', 'email', 'tel', ''].includes(typeOf(el)) && visible(el) && !el.disabled) best = el;
    }
    return best;
  }
  const userFields = () => [...document.querySelectorAll('input')].filter((el) => isUserField(el) && visible(el));
  const loginForm = () => pwFields().some((p) => !isNewPw(p)) || userFields().length > 0;

  // Frameworks (React, Vue) watch the native value setter and input events.
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
  function setValue(el, value) {
    el.focus();
    setter.call(el, value);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  }

  let accounts = null; // [{u, h}]
  let asked = false;
  let pending = null; // { u, p, until } waiting for the password step
  let anchor = null;

  // ----- suggestion list ---------------------------------------------------
  let host = null, list = null;
  function ensureBox() {
    if (host) return;
    host = document.createElement('otterium-logins');
    host.style.cssText = 'all:initial;position:fixed;z-index:2147483647;display:none;';
    const root = host.attachShadow({ mode: 'closed' });
    root.innerHTML = `<style>
      .box{font:13px/1.3 "Segoe UI",system-ui,sans-serif;color:#f4f0ff;background:#17111f;border:1px solid rgba(167,139,250,.35);
        border-radius:12px;box-shadow:0 12px 32px rgba(0,0,0,.45);padding:5px;min-width:230px;max-width:360px;max-height:260px;overflow:auto;
        animation:in .16s ease-out}
      @keyframes in{from{opacity:0;transform:translateY(-4px)}}
      .head{display:flex;align-items:center;gap:6px;padding:5px 8px 6px;color:#a78bfa;font-size:11px;font-weight:600}
      .row{display:flex;align-items:center;gap:9px;width:100%;padding:7px 8px;border:0;border-radius:8px;background:none;color:inherit;
        font:inherit;text-align:left;cursor:pointer}
      .row:hover,.row.sel{background:rgba(139,92,246,.22)}
      .av{width:26px;height:26px;border-radius:50%;flex:none;display:grid;place-items:center;font-weight:700;font-size:12px;
        background:linear-gradient(135deg,#8b5cf6,#d946ef);color:#fff}
      .t{min-width:0}.u{font-weight:600;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
      .h{font-size:11px;color:#a59bb8;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
    </style><div class="box"><div class="head"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor"
      stroke-width="2.2" stroke-linecap="round"><circle cx="8" cy="15" r="4"/><path d="m10.8 12.2 8.7-8.7M16 7l3 3M14 9l2 2"/></svg>Otterium</div>
      <div class="list"></div></div>`;
    list = root.querySelector('.list');
    // Keep the focus in the field while clicking the list.
    root.querySelector('.box').addEventListener('mousedown', (e) => e.preventDefault());
    document.documentElement.appendChild(host);
  }

  let sel = -1;
  function rows() { return list ? [...list.children] : []; }
  function mark() { rows().forEach((r, i) => r.classList.toggle('sel', i === sel)); }

  function show(field) {
    if (!accounts || !accounts.length || !field || !visible(field)) return hide();
    ensureBox();
    anchor = field;
    sel = -1;
    list.replaceChildren(...accounts.map((a) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'row';
      const name = a.u || '•••';
      b.innerHTML = '<span class="av"></span><span class="t"><div class="u"></div><div class="h"></div></span>';
      b.querySelector('.av').textContent = name.trim().charAt(0).toUpperCase() || '•';
      b.querySelector('.u').textContent = name;
      b.querySelector('.h').textContent = a.h;
      b.addEventListener('click', () => pick(a));
      return b;
    }));
    place();
    host.style.display = 'block';
  }
  function hide() { if (host) host.style.display = 'none'; anchor = null; }
  function place() {
    if (!anchor || !host) return;
    const r = anchor.getBoundingClientRect();
    if (!r.width && !r.height) return hide();
    const below = window.innerHeight - r.bottom > 200 || r.top < 200;
    host.style.left = Math.max(4, Math.min(r.left, window.innerWidth - 240)) + 'px';
    host.style.top = below ? (r.bottom + 4) + 'px' : '';
    host.style.bottom = below ? '' : (window.innerHeight - r.top + 4) + 'px';
  }
  const visibleBox = () => host && host.style.display !== 'none';

  function pick(a) {
    const field = anchor;
    hide();
    pending = { u: a.u, p: null, until: Date.now() + 60000, field };
    send({ t: 'pick', u: a.u });
  }

  // Fills the form around `field` (or any login form) with one account.
  function fillNow() {
    if (!pending || pending.p == null || Date.now() > pending.until) return;
    const pws = pwFields().filter((p) => !isNewPw(p));
    const pw = (isPw(pending.field) && visible(pending.field) ? pending.field : null) || pws[0];
    const user = (pw && userFieldFor(pw)) || (isUserField(pending.field) ? pending.field : null) || userFields()[0];
    if (user && pending.u && user.value !== pending.u) setValue(user, pending.u);
    if (pw) {
      setValue(pw, pending.p);
      pending = null;
    }
    // Without a password field yet (two-step sign-in, e.g. Google) the
    // password waits for the next step.
  }

  function wanted(el) {
    if (isPw(el)) return !isNewPw(el);
    return isUserField(el);
  }

  document.addEventListener('focusin', (e) => { if (wanted(e.target)) show(e.target); }, true);
  document.addEventListener('mousedown', (e) => {
    if (wanted(e.target) && !visibleBox()) setTimeout(() => show(e.target), 0);
  }, true);
  document.addEventListener('focusout', () => setTimeout(() => {
    if (!wanted(document.activeElement)) hide();
  }, 120), true);
  document.addEventListener('input', (e) => { if (e.target === anchor && e.isTrusted) hide(); }, true);
  window.addEventListener('scroll', place, true);
  window.addEventListener('resize', place);

  wv.addEventListener('message', (e) => {
    const d = e.data;
    if (typeof d !== 'string' || !d.startsWith(PREFIX)) return;
    let m;
    try { m = JSON.parse(d.slice(PREFIX.length)); } catch (err) { return; }
    if (m.t === 'list' && Array.isArray(m.items)) {
      accounts = m.items;
      const f = document.activeElement;
      if (wanted(f)) show(f);
    } else if (m.t === 'fill' && pending && m.u === pending.u && typeof m.p === 'string') {
      pending.p = m.p;
      fillNow();
    }
  });

  // Keyboard in the list: arrows, Enter, Escape.
  document.addEventListener('keydown', (e) => {
    if (!visibleBox() || e.target !== anchor) return;
    const n = rows().length;
    if (e.key === 'ArrowDown') { sel = (sel + 1) % n; mark(); e.preventDefault(); }
    else if (e.key === 'ArrowUp') { sel = (sel - 1 + n) % n; mark(); e.preventDefault(); }
    else if (e.key === 'Enter' && sel >= 0) { e.preventDefault(); e.stopPropagation(); pick(accounts[sel]); }
    else if (e.key === 'Escape') hide();
  }, true);

  // ----- saving ------------------------------------------------------------
  let lastSent = '';
  function capture(scope) {
    const fields = [...(scope || document).querySelectorAll('input[type="password"]')].filter((p) => p.value);
    if (!fields.length) return;
    // On sign-up / change forms the new password is the last field.
    const pw = fields[fields.length - 1];
    const user = userFieldFor(fields[0]);
    const key = (user ? user.value : '') + '\n' + pw.value;
    if (key === lastSent) return;
    lastSent = key;
    send({ t: 'save', u: user ? user.value : '', p: pw.value });
  }

  document.addEventListener('submit', (e) => capture(e.target), true);
  document.addEventListener('click', (e) => {
    const b = e.target && e.target.closest && e.target.closest('button, input[type="submit"], [role="button"]');
    if (b && pwFields().some((p) => p.value)) capture(b.form || null);
  }, true);
  document.addEventListener('keydown', (e) => {
    const el = e.target;
    if (e.key === 'Enter' && isPw(el) && el.value) capture(el.form || null);
  }, true);

  // Login forms often appear later (single-page sites, popups, two-step).
  function check() {
    if (pending && pending.p != null) fillNow();
    if (!asked && loginForm()) { asked = true; send({ t: 'ask' }); }
  }
  let timer = 0;
  const schedule = () => { clearTimeout(timer); timer = setTimeout(check, 250); };
  const start = () => {
    check();
    new MutationObserver(schedule).observe(document.documentElement, { childList: true, subtree: true });
  };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start, { once: true });
  else start();
})();
