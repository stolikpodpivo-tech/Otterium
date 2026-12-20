// Otterium password manager: runs in the main frame of every web page.
// It asks the browser for saved logins when the page shows a password field,
// fills them in, and reports a login the user submits so the browser can offer
// to save it. The browser decides which site a message belongs to.
(() => {
  'use strict';
  const wv = window.chrome && window.chrome.webview;
  if (!wv || window.top !== window || window.__otpw) return;
  window.__otpw = true;
  const PREFIX = 'otpw:';
  const send = (o) => { try { wv.postMessage(PREFIX + JSON.stringify(o)); } catch (e) { /* page closing */ } };

  const visible = (el) => !!(el.offsetWidth || el.offsetHeight || el.getClientRects().length);
  const pwFields = () => [...document.querySelectorAll('input[type="password"]')].filter((el) => visible(el) && !el.disabled);

  // The login field is the last visible text/email field before the password.
  function userFieldFor(pw) {
    const scope = pw.form || document;
    let best = null;
    for (const el of scope.querySelectorAll('input')) {
      if (el === pw) break;
      const type = (el.getAttribute('type') || 'text').toLowerCase();
      if (['text', 'email', 'tel', ''].includes(type) && visible(el) && !el.disabled) best = el;
    }
    return best;
  }

  // Frameworks (React, Vue) watch the native value setter and input events.
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
  function setValue(el, value) {
    setter.call(el, value);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  }

  let logins = null;
  let asked = false;
  const filled = new WeakSet();

  function fill() {
    if (!logins || !logins.length) return;
    for (const pw of pwFields()) {
      if (filled.has(pw) || pw.value) continue;
      // Sign-up and "change password" forms must not get the old password.
      if ((pw.getAttribute('autocomplete') || '').includes('new-password')) continue;
      const user = userFieldFor(pw);
      const login = (user && user.value && logins.find((l) => l.u === user.value)) || logins[0];
      if (user && !user.value && login.u) setValue(user, login.u);
      setValue(pw, login.p);
      filled.add(pw);
    }
  }

  function check() {
    if (!pwFields().length) return;
    if (!asked) { asked = true; send({ t: 'ask' }); } else fill();
  }

  wv.addEventListener('message', (e) => {
    const d = e.data;
    if (typeof d !== 'string' || !d.startsWith(PREFIX)) return;
    try {
      const m = JSON.parse(d.slice(PREFIX.length));
      if (m.t === 'fill' && Array.isArray(m.items)) { logins = m.items; fill(); }
    } catch (err) { /* not ours */ }
  });

  // Report the login the user is submitting.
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
    if (e.key === 'Enter' && el && el.type === 'password' && el.value) capture(el.form || null);
  }, true);

  // Login forms often appear later (single-page sites, popups).
  let timer = 0;
  const schedule = () => { clearTimeout(timer); timer = setTimeout(check, 250); };
  const start = () => {
    check();
    new MutationObserver(schedule).observe(document.documentElement, { childList: true, subtree: true });
  };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start, { once: true });
  else start();
})();
