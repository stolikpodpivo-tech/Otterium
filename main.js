(() => {
  'use strict';

  // Where the "Download" buttons point (GitHub Release).
  const DOWNLOAD_URL = 'https://github.com/stolikpodpivo-tech/Otterium/releases/download/v0.1.1/Otterium_0.1.1_x64-setup.exe';

  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const root = document.documentElement;

  // ---- Preloader: short, never blocks longer than ~1.2 s ----
  const loader = $('#loader');
  const bar = $('#loader-bar');
  document.body.classList.add('loading');
  let progress = 0;
  const tick = setInterval(() => {
    progress = Math.min(progress + 12 + Math.random() * 18, 90);
    bar.style.width = progress + '%';
  }, 90);
  const finish = () => {
    clearInterval(tick);
    bar.style.width = '100%';
    setTimeout(() => {
      loader.classList.add('done');
      document.body.classList.remove('loading');
      revealVisible();
    }, 250);
  };
  if (document.readyState === 'complete') setTimeout(finish, 400);
  else window.addEventListener('load', () => setTimeout(finish, 300));
  setTimeout(finish, 1200);

  // ---- Download links: always the latest GitHub release ----
  // DOWNLOAD_URL is the fallback; the newest installer and its version are
  // read from the GitHub API, so a new release needs no change to the site.
  const setDownload = (url, version) => {
    $$('a[href^="download/"], a[href*="/releases/download/"]').forEach((a) => { a.href = url; });
    if (version) $$('[data-ver]').forEach((n) => { n.textContent = version; });
  };
  setDownload(DOWNLOAD_URL);
  fetch('https://api.github.com/repos/stolikpodpivo-tech/Otterium/releases/latest', { headers: { Accept: 'application/vnd.github+json' } })
    .then((r) => (r.ok ? r.json() : null))
    .then((rel) => {
      const asset = rel && (rel.assets || []).find((a) => /-setup\.exe$/i.test(a.name));
      if (asset) setDownload(asset.browser_download_url, String(rel.tag_name || '').replace(/^v/i, ''));
    })
    .catch(() => {});

  // ---- Theme ----
  const toggle = $('#theme-toggle');
  toggle.addEventListener('click', () => {
    const next = root.dataset.theme === 'light' ? 'dark' : 'light';
    root.dataset.theme = next;
    try { localStorage.setItem('site-theme', next); } catch (e) {}
    toggle.classList.add('spin');
    setTimeout(() => toggle.classList.remove('spin'), 400);
    syncGalleryTheme();
  });

  // ---- Header, progress bar, parallax, active link (one rAF-throttled scroll handler) ----
  const header = $('#header');
  const progressBar = $('#progress');
  const links = $$('#nav a');
  const sections = links.map((a) => $(a.getAttribute('href'))).filter(Boolean);
  const blobs = $$('.blob');
  const floaters = [
    { el: $('.chip-1'), k: -0.05 }, { el: $('.chip-2'), k: 0.07 }, { el: $('.otter-float'), k: -0.09 },
  ].filter((f) => f.el);
  const reduce = matchMedia('(prefers-reduced-motion: reduce)').matches;
  let lastY = 0, ticking = false;
  function frame() {
    ticking = false;
    const y = window.scrollY;
    const max = document.documentElement.scrollHeight - innerHeight;
    progressBar.style.transform = `scaleX(${max > 0 ? Math.min(y / max, 1) : 0})`;
    header.classList.toggle('scrolled', y > 10);
    header.classList.toggle('hide', y > lastY + 4 && y > 400 && !nav.classList.contains('open'));
    if (y < lastY - 4 || y < 400) header.classList.remove('hide');
    lastY = y;
    if (!reduce) {
      blobs.forEach((b, i) => { b.style.translate = `0 ${y * (0.06 + i * 0.04)}px`; });
      floaters.forEach((f) => { f.el.style.translate = `0 ${y * f.k}px`; });
    }
    let current = null;
    sections.forEach((s) => { if (s.getBoundingClientRect().top < innerHeight * 0.4) current = s.id; });
    links.forEach((a) => a.classList.toggle('active', a.getAttribute('href') === '#' + current));
  }
  const onScroll = () => { if (!ticking) { ticking = true; requestAnimationFrame(frame); } };
  window.addEventListener('scroll', onScroll, { passive: true });
  window.addEventListener('resize', onScroll);
  setTimeout(frame, 0);
  const burger = $('#burger');
  const nav = $('#nav');
  burger.addEventListener('click', () => {
    burger.classList.toggle('open');
    nav.classList.toggle('open');
  });
  $$('#nav a').forEach((a) => a.addEventListener('click', () => {
    burger.classList.remove('open');
    nav.classList.remove('open');
  }));

  // ---- Reveal on scroll ----
  const io = new IntersectionObserver((entries) => {
    entries.forEach((e) => {
      if (!e.isIntersecting) return;
      const el = e.target;
      el.classList.add('in');
      io.unobserve(el);
      // The stagger delay must not linger, or hover effects would feel laggy.
      setTimeout(() => { el.style.transitionDelay = ''; }, 1400);
    });
  }, { threshold: 0.12, rootMargin: '0px 0px -40px 0px' });
  // Split a headline into words that slide up one after another.
  $$('h1, h2').forEach((h) => {
    let n = 0;
    const walk = (node) => {
      [...node.childNodes].forEach((c) => {
        if (c.nodeType === 3) {
          const frag = document.createDocumentFragment();
          c.textContent.split(/(\s+)/).forEach((part) => {
            if (!part.trim()) { frag.append(part); return; }
            const w = document.createElement('span');
            w.className = 'word';
            const inner = document.createElement('span');
            inner.textContent = part;
            inner.style.setProperty('--i', n++);
            w.append(inner);
            frag.append(w);
          });
          c.replaceWith(frag);
        } else if (c.nodeType === 1) walk(c);
      });
    };
    walk(h);
    h.classList.add('reveal');
  });
  // These blocks need .reveal too, or their direction class does nothing.
  $$('.download-text').forEach((e) => e.classList.add('reveal', 'from-left'));
  $$('.os-cards').forEach((e) => e.classList.add('reveal', 'from-right'));
  $$('.stats, .gallery, .support, .download').forEach((e) => e.classList.add('zoom'));

  function revealVisible() {
    // Hero elements enter in sequence; grid items stagger by their column/row.
    $$('.hero .reveal').forEach((el, i) => { el.style.transitionDelay = i * 110 + 'ms'; });
    $$('.features .card').forEach((el, i) => { el.style.transitionDelay = (i % 3) * 110 + Math.floor(i / 3) * 60 + 'ms'; });
    $$('.stat').forEach((el, i) => { el.style.transitionDelay = i * 90 + 'ms'; });
    $$('.reveal').forEach((el) => io.observe(el));
  }

  // ---- Hero tilt ----
  const tilt = $('#tilt');
  const hero = $('.hero');
  if (tilt && matchMedia('(min-width: 981px) and (hover: hover)').matches) {
    hero.addEventListener('mousemove', (e) => {
      const r = hero.getBoundingClientRect();
      const x = (e.clientX - r.left) / r.width - 0.5;
      const y = (e.clientY - r.top) / r.height - 0.5;
      tilt.style.transform = `rotateY(${-8 + x * 10}deg) rotateX(${4 - y * 8}deg)`;
    });
    hero.addEventListener('mouseleave', () => { tilt.style.transform = ''; });
  }

  // ---- Cursor glow that follows the mouse with easing ----
  const glow = $('#cursor-glow');
  if (glow && matchMedia('(hover: hover)').matches && !reduce) {
    let tx = -999, ty = -999, cx = -999, cy = -999, running = false;
    // The loop only runs while the glow is still moving toward the cursor.
    const loop = () => {
      cx += (tx - cx) * 0.12; cy += (ty - cy) * 0.12;
      glow.style.transform = `translate3d(${cx}px, ${cy}px, 0)`;
      if (Math.abs(tx - cx) > 0.5 || Math.abs(ty - cy) > 0.5) requestAnimationFrame(loop);
      else running = false;
    };
    window.addEventListener('mousemove', (e) => {
      tx = e.clientX - 260; ty = e.clientY - 260;
      if (!running) { running = true; requestAnimationFrame(loop); }
    }, { passive: true });
  }

  // ---- Magnetic buttons + click ripple ----
  $$('.btn').forEach((b) => {
    if (matchMedia('(hover: hover)').matches && !reduce) {
      b.addEventListener('mousemove', (e) => {
        const r = b.getBoundingClientRect();
        const x = (e.clientX - r.left - r.width / 2) * 0.22;
        const y = (e.clientY - r.top - r.height / 2) * 0.35;
        b.style.transform = `translate(${x}px, ${y - 2}px)`;
      });
      b.addEventListener('mouseleave', () => { b.style.transform = ''; });
    }
    b.addEventListener('click', (e) => {
      const r = b.getBoundingClientRect();
      const size = Math.max(r.width, r.height) * 2;
      const s = document.createElement('span');
      s.className = 'ripple';
      s.style.cssText = `width:${size}px;height:${size}px;left:${e.clientX - r.left - size / 2}px;top:${e.clientY - r.top - size / 2}px`;
      b.style.position = b.style.position || 'relative';
      b.style.overflow = 'hidden';
      b.append(s);
      setTimeout(() => s.remove(), 700);
    });
  });

  // ---- Card 3D tilt + spotlight ----
  $$('.card, .os-card.active').forEach((card) => {
    if (!matchMedia('(hover: hover)').matches || reduce) return;
    card.addEventListener('mousemove', (e) => {
      const r = card.getBoundingClientRect();
      const x = (e.clientX - r.left) / r.width - 0.5;
      const y = (e.clientY - r.top) / r.height - 0.5;
      card.style.transform = `perspective(900px) rotateY(${x * 7}deg) rotateX(${-y * 7}deg) translateY(-6px)`;
    });
    card.addEventListener('mouseleave', () => { card.style.transform = ''; });
  });

  // ---- Card spotlight ----
  $$('.card').forEach((card) => card.addEventListener('mousemove', (e) => {
    const r = card.getBoundingClientRect();
    card.style.setProperty('--mx', e.clientX - r.left + 'px');
    card.style.setProperty('--my', e.clientY - r.top + 'px');
  }));

  // ---- Counters ----
  const counterIO = new IntersectionObserver((entries) => {
    entries.forEach((e) => {
      if (!e.isIntersecting) return;
      const el = e.target;
      const target = Number(el.dataset.count);
      const start = performance.now();
      const dur = 1400;
      const step = (now) => {
        const t = Math.min((now - start) / dur, 1);
        el.textContent = Math.round(target * (1 - Math.pow(1 - t, 3)));
        if (t < 1) requestAnimationFrame(step);
      };
      requestAnimationFrame(step);
      counterIO.unobserve(el);
    });
  }, { threshold: 0.5 });
  $$('[data-count]').forEach((el) => counterIO.observe(el));

  // ---- Gallery ----
  const img = $('#gallery-img');
  const title = $('#gallery-title');
  const tabs = $$('.tab');
  let userPicked = false;
  function show(tab) {
    tabs.forEach((t) => t.classList.toggle('active', t === tab));
    title.textContent = tab.textContent;
    img.classList.add('swap');
    const src = `assets/${tab.dataset.shot}.webp`;
    const pre = new Image();
    pre.onload = () => { img.src = src; img.alt = tab.textContent; requestAnimationFrame(() => img.classList.remove('swap')); };
    pre.src = src;
  }
  tabs.forEach((t) => t.addEventListener('click', () => { userPicked = true; show(t); }));
  function syncGalleryTheme() {
    if (userPicked) return;
    show(tabs[root.dataset.theme === 'light' ? 1 : 0]);
  }
  // ---- Changelog modal ----
  const changes = $('#changes');
  const openChanges = (e) => { if (e) e.preventDefault(); changes.hidden = false; $('#changes-close').focus(); document.body.style.overflow = 'hidden'; };
  const closeChanges = () => { changes.hidden = true; document.body.style.overflow = ''; };
  $('#changes-btn').addEventListener('click', openChanges);
  $$('.changes-link').forEach((a) => a.addEventListener('click', (e) => { burger.classList.remove('open'); nav.classList.remove('open'); openChanges(e); }));
  $('#changes-close').addEventListener('click', closeChanges);
  changes.addEventListener('click', (e) => { if (e.target === changes) closeChanges(); });
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !changes.hidden) closeChanges(); });

  syncGalleryTheme();
})();
