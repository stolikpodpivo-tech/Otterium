(() => {
  'use strict';

  // Where the "Download" buttons point (GitHub Release).
  const DOWNLOAD_URL = 'https://github.com/stolikpodpivo-tech/Otterium/releases/download/v0.1.0/Otterium_0.1.0_x64-setup.exe';

  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const root = document.documentElement;

  // ---- Reveal on scroll (declared before preloader/finish) ----
  const io = typeof IntersectionObserver !== 'undefined'
    ? new IntersectionObserver((entries) => {
        entries.forEach((e) => {
          if (!e.isIntersecting) return;
          const el = e.target;
          el.classList.add('in');
          io.unobserve(el);
          // The stagger delay must not linger, or hover effects would feel laggy.
          setTimeout(() => { el.style.transitionDelay = ''; }, 1400);
        });
      }, { threshold: 0.12, rootMargin: '0px 0px -40px 0px' })
    : null;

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
  $$('.download-text').forEach((e) => e.classList.add('from-left'));
  $$('.os-cards').forEach((e) => e.classList.add('from-right'));
  $$('.stats, .gallery, .support, .download').forEach((e) => e.classList.add('zoom'));

  function revealVisible() {
    // Hero elements enter in sequence; grid items stagger by their column/row.
    $$('.hero .reveal').forEach((el, i) => { el.style.transitionDelay = i * 110 + 'ms'; });
    $$('.features .card').forEach((el, i) => { el.style.transitionDelay = (i % 3) * 110 + Math.floor(i / 3) * 60 + 'ms'; });
    $$('.stat').forEach((el, i) => { el.style.transitionDelay = i * 90 + 'ms'; });
    $$('.reveal').forEach((el) => {
      if (io) io.observe(el);
      else el.classList.add('in');
    });
  }

  // ---- Gallery (declared before theme toggle so syncGalleryTheme is initialized) ----
  const img = $('#gallery-img');
  const title = $('#gallery-title');
  const tabs = $$('.tab');
  let userPicked = false;
  let galleryReqId = 0;

  function show(tab) {
    if (!tab) return;
    tabs.forEach((t) => t.classList.toggle('active', t === tab));
    if (title) title.textContent = tab.textContent;
    if (!img || !tab.dataset.shot) return;
    const reqId = ++galleryReqId;
    img.classList.add('swap');
    const src = `assets/${tab.dataset.shot}.webp`;
    const pre = new Image();
    pre.onload = () => {
      if (reqId !== galleryReqId) return;
      img.src = src;
      img.alt = tab.textContent;
      requestAnimationFrame(() => img.classList.remove('swap'));
    };
    pre.onerror = () => {
      if (reqId !== galleryReqId) return;
      requestAnimationFrame(() => img.classList.remove('swap'));
    };
    pre.src = src;
  }

  tabs.forEach((t) => t.addEventListener('click', () => {
    userPicked = true;
    show(t);
  }));

  function syncGalleryTheme() {
    if (userPicked || !tabs.length) return;
    const idx = root.dataset.theme === 'light' ? 1 : 0;
    show(tabs[idx] || tabs[0]);
  }

  // ---- Preloader: short, never blocks longer than ~1.2 s ----
  const loader = $('#loader');
  const bar = $('#loader-bar');
  if (document.body) document.body.classList.add('loading');
  let progress = 0;
  let finished = false;
  const tick = setInterval(() => {
    progress = Math.min(progress + 12 + Math.random() * 18, 90);
    if (bar) bar.style.width = progress + '%';
  }, 90);
  const finish = () => {
    if (finished) return;
    finished = true;
    clearInterval(tick);
    if (bar) bar.style.width = '100%';
    setTimeout(() => {
      if (loader) loader.classList.add('done');
      if (document.body) document.body.classList.remove('loading');
      revealVisible();
    }, 250);
  };
  if (document.readyState === 'complete') setTimeout(finish, 400);
  else window.addEventListener('load', () => setTimeout(finish, 300), { once: true });
  setTimeout(finish, 1200);

  // ---- Download links ----
  $$('a[href^="download/"]').forEach((a) => { a.href = DOWNLOAD_URL; });

  // ---- Theme ----
  const toggle = $('#theme-toggle');
  if (toggle) {
    toggle.addEventListener('click', () => {
      const next = root.dataset.theme === 'light' ? 'dark' : 'light';
      root.dataset.theme = next;
      try { localStorage.setItem('site-theme', next); } catch (e) {}
      toggle.classList.add('spin');
      setTimeout(() => toggle.classList.remove('spin'), 400);
      syncGalleryTheme();
    });
  }

  // ---- Header, progress bar, parallax, active link (one rAF-throttled scroll handler) ----
  const header = $('#header');
  const progressBar = $('#progress');
  const burger = $('#burger');
  const nav = $('#nav');
  const links = $$('#nav a');
  const sections = links
    .map((a) => a.getAttribute('href'))
    .filter((href) => typeof href === 'string' && href.startsWith('#') && href.length > 1)
    .map((href) => {
      try { return $(href); } catch (e) { return null; }
    })
    .filter(Boolean);
  const blobs = $$('.blob');
  const floaters = [
    { el: $('.chip-1'), k: -0.05 },
    { el: $('.chip-2'), k: 0.07 },
    { el: $('.otter-float'), k: -0.09 },
  ].filter((f) => f.el);
  const reduce = matchMedia('(prefers-reduced-motion: reduce)').matches;
  let lastY = 0;
  let ticking = false;

  function frame() {
    ticking = false;
    const y = window.scrollY;
    const max = document.documentElement.scrollHeight - innerHeight;
    if (progressBar) progressBar.style.transform = `scaleX(${max > 0 ? Math.min(y / max, 1) : 0})`;
    if (header) {
      header.classList.toggle('scrolled', y > 10);
      header.classList.toggle('hide', y > lastY + 4 && y > 400 && (!nav || !nav.classList.contains('open')));
      if (y < lastY - 4 || y < 400) header.classList.remove('hide');
    }
    lastY = y;
    if (!reduce) {
      blobs.forEach((b, i) => { b.style.translate = `0 ${y * (0.06 + i * 0.04)}px`; });
      floaters.forEach((f) => { f.el.style.translate = `0 ${y * f.k}px`; });
    }
    let current = null;
    sections.forEach((s) => { if (s.getBoundingClientRect().top < innerHeight * 0.4) current = s.id; });
    links.forEach((a) => a.classList.toggle('active', current !== null && a.getAttribute('href') === '#' + current));
  }

  const onScroll = () => {
    if (!ticking) {
      ticking = true;
      requestAnimationFrame(frame);
    }
  };
  window.addEventListener('scroll', onScroll, { passive: true });
  window.addEventListener('resize', onScroll);
  setTimeout(frame, 0);

  if (burger && nav) {
    burger.addEventListener('click', () => {
      burger.classList.toggle('open');
      nav.classList.toggle('open');
    });
    links.forEach((a) => a.addEventListener('click', () => {
      burger.classList.remove('open');
      nav.classList.remove('open');
    }));
  }

  // ---- Hero tilt ----
  const tilt = $('#tilt');
  const hero = $('.hero');
  if (tilt && hero && matchMedia('(min-width: 981px) and (hover: hover)').matches) {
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
    let tx = -999, ty = -999, cx = -999, cy = -999;
    window.addEventListener('mousemove', (e) => { tx = e.clientX - 260; ty = e.clientY - 260; }, { passive: true });
    const loop = () => {
      cx += (tx - cx) * 0.12;
      cy += (ty - cy) * 0.12;
      glow.style.transform = `translate3d(${cx}px, ${cy}px, 0)`;
      requestAnimationFrame(loop);
    };
    loop();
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
  const animatedCounters = new WeakSet();
  const animateCounter = (el) => {
    if (animatedCounters.has(el)) return;
    animatedCounters.add(el);
    const target = Number(el.dataset.count) || 0;
    if (reduce) { el.textContent = String(target); return; }
    const start = performance.now();
    const dur = 1400;
    const step = (now) => {
      const t = Math.min((now - start) / dur, 1);
      el.textContent = String(Math.round(target * (1 - Math.pow(1 - t, 3))));
      if (t < 1) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  };

  const counterIO = typeof IntersectionObserver !== 'undefined'
    ? new IntersectionObserver((entries) => {
        entries.forEach((e) => {
          if (!e.isIntersecting) return;
          animateCounter(e.target);
          counterIO.unobserve(e.target);
        });
      }, { threshold: 0.2 })
    : null;

  const counterEls = $$('[data-count]');
  counterEls.forEach((el) => {
    if (counterIO) counterIO.observe(el);
    else animateCounter(el);
  });

  // Fallback for elements already in/above viewport on load or fast scroll
  const checkCountersInView = () => {
    counterEls.forEach((el) => {
      if (animatedCounters.has(el)) return;
      const r = el.getBoundingClientRect();
      if (r.top < innerHeight * 0.95 && r.bottom > 0) {
        animateCounter(el);
        if (counterIO) counterIO.unobserve(el);
      }
    });
  };
  window.addEventListener('scroll', checkCountersInView, { passive: true });
  setTimeout(checkCountersInView, 300);

  syncGalleryTheme();
})();
