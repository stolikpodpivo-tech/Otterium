/* Otterium reader mode: finds the article on the page and shows only it,
   in a calm layout. Running it again (or reloading) brings the page back. */
(() => {
  'use strict';
  if (window.__otReader) { location.reload(); return; }
  const score = (n) => {
    const text = (n.innerText || '').trim();
    if (text.length < 200) return 0;
    const ps = n.querySelectorAll('p').length;
    const links = [...n.querySelectorAll('a')].reduce((s, a) => s + (a.innerText || '').length, 0);
    const bad = /comment|sidebar|footer|nav|menu|related|promo|advert|share|social|cookie|banner/i.test((n.className || '') + ' ' + (n.id || ''));
    return (text.length * (1 - Math.min(0.9, links / Math.max(1, text.length))) + ps * 120) * (bad ? 0.2 : 1);
  };
  let best = document.querySelector('article') || document.querySelector('[itemprop="articleBody"]') || document.querySelector('main');
  let bestScore = best ? score(best) : 0;
  for (const n of document.querySelectorAll('div, section, article, main')) {
    const s = score(n);
    // Prefer the smallest block that holds most of the text.
    if (s > bestScore * 1.25) { best = n; bestScore = s; }
  }
  if (!best || bestScore < 400) { alert('Otterium: на этой странице не нашлось статьи для режима чтения'); return; }
  const clone = best.cloneNode(true);
  clone.querySelectorAll('script, style, noscript, iframe, form, button, input, select, textarea, nav, aside, footer, header, svg, [aria-hidden="true"], [role="complementary"], [class*="share"], [class*="social"], [class*="advert"], [class*="promo"], [class*="related"], [class*="comment"]').forEach(n => n.remove());
  clone.querySelectorAll('*').forEach(n => { n.removeAttribute('style'); n.removeAttribute('class'); n.removeAttribute('id'); n.removeAttribute('width'); n.removeAttribute('height'); });
  clone.querySelectorAll('img').forEach(img => { const s = img.getAttribute('data-src') || img.getAttribute('data-lazy-src'); if (s) img.src = s; img.removeAttribute('srcset'); img.loading = 'lazy'; });
  const h1 = (document.querySelector('h1') || {}).innerText || document.title;
  const words = (clone.innerText || '').trim().split(/\s+/).length;
  const minutes = Math.max(1, Math.round(words / 200));
  window.__otReader = true;
  const host = location.hostname.replace(/^www\./, '');
  document.documentElement.innerHTML = '<head><meta charset="utf-8"><meta name="viewport" content="width=device-width"></head><body></body>';
  document.title = h1;
  const st = document.createElement('style');
  st.textContent = `
    :root { color-scheme: dark; --bg: #16101f; --fg: #ece6f5; --dim: #9a8fb0; --acc: #c084fc; }
    :root.light { color-scheme: light; --bg: #f7f3ec; --fg: #2a2430; --dim: #776d80; --acc: #7c3aed; }
    html { background: var(--bg); }
    body { margin: 0; color: var(--fg); font: 19px/1.75 Georgia, "Times New Roman", serif; }
    .ot-bar { position: sticky; top: 0; display: flex; gap: 8px; justify-content: flex-end; padding: 10px 16px; background: color-mix(in srgb, var(--bg) 88%, transparent); backdrop-filter: blur(8px); font: 13px "Segoe UI", sans-serif; z-index: 2; }
    .ot-bar button { border: 1px solid color-mix(in srgb, var(--fg) 18%, transparent); background: transparent; color: var(--fg); border-radius: 8px; padding: 5px 10px; font: inherit; cursor: pointer; }
    .ot-bar button:hover { border-color: var(--acc); color: var(--acc); }
    main { max-width: var(--w, 700px); margin: 0 auto; padding: 8px 24px 120px; }
    .ot-meta { color: var(--dim); font: 14px "Segoe UI", sans-serif; margin-bottom: 6px; }
    h1.ot-title { font-size: 2em; line-height: 1.2; margin: .2em 0 .8em; }
    img, video, figure { max-width: 100%; height: auto; border-radius: 10px; }
    figure { margin: 1.4em 0; } figcaption { color: var(--dim); font-size: .8em; }
    a { color: var(--acc); }
    pre, code { font: 15px Consolas, monospace; background: color-mix(in srgb, var(--fg) 8%, transparent); border-radius: 6px; }
    pre { padding: 12px; overflow-x: auto; }
    blockquote { margin: 1.2em 0; padding-left: 1em; border-left: 3px solid var(--acc); color: var(--dim); }
    table { border-collapse: collapse; } td, th { border: 1px solid color-mix(in srgb, var(--fg) 18%, transparent); padding: 4px 8px; }
  `;
  document.head.appendChild(st);
  const bar = document.createElement('div'); bar.className = 'ot-bar';
  const btn = (label, f) => { const b = document.createElement('button'); b.textContent = label; b.onclick = f; bar.appendChild(b); };
  let size = 19, width = 700;
  btn('A−', () => { size = Math.max(14, size - 1); document.body.style.fontSize = size + 'px'; });
  btn('A+', () => { size = Math.min(28, size + 1); document.body.style.fontSize = size + 'px'; });
  btn('↔', () => { width = width === 700 ? 900 : 700; document.documentElement.style.setProperty('--w', width + 'px'); });
  btn('☀ / ☾', () => document.documentElement.classList.toggle('light'));
  btn('✕', () => location.reload());
  const main = document.createElement('main');
  const meta = document.createElement('div'); meta.className = 'ot-meta'; meta.textContent = `${host} · ~${minutes} мин`;
  const title = document.createElement('h1'); title.className = 'ot-title'; title.textContent = h1;
  clone.querySelectorAll('h1').forEach(h => { if (h.innerText.trim() === h1.trim()) h.remove(); });
  main.append(meta, title, clone);
  document.body.append(bar, main);
  scrollTo(0, 0);
})();
