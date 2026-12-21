// Otterium: sound of a page. Runs in every page before its own scripts.
// * Volume of the page (0..1), on top of the site's own volume: audio and
//   video elements, and Web Audio.
// * What plays (title, artist, cover, time) for the bottom player, and its
//   buttons (play, pause, next, previous, seek), through the page's own
//   media session handlers when it has them.
(() => {
  if (window.__otMedia) return;
  const isTop = window === window.top;
  let factor = 1;

  // --- Volume of audio and video elements -------------------------------
  const P = HTMLMediaElement.prototype;
  const vol = Object.getOwnPropertyDescriptor(P, 'volume');
  const wanted = new WeakMap();
  const els = new Set();
  const clamp = (v) => Math.max(0, Math.min(1, v));
  const apply = (m) => {
    try {
      if (!wanted.has(m)) wanted.set(m, vol.get.call(m));
      vol.set.call(m, clamp(wanted.get(m) * factor));
    } catch {}
  };
  if (vol && vol.set) {
    Object.defineProperty(P, 'volume', {
      configurable: true,
      enumerable: true,
      get() { return wanted.has(this) ? wanted.get(this) : vol.get.call(this); },
      set(v) {
        v = Number(v);
        if (!(v >= 0 && v <= 1)) return vol.set.call(this, v); // the browser's own error
        wanted.set(this, v);
        vol.set.call(this, clamp(v * factor));
      },
    });
  }
  const track = (m) => {
    if (els.has(m)) return;
    els.add(m);
    apply(m);
    for (const ev of ['play', 'pause', 'ended', 'loadedmetadata', 'durationchange', 'seeked', 'emptied']) {
      m.addEventListener(ev, soon);
    }
  };
  const play = P.play;
  P.play = function () { track(this); return play.apply(this, arguments); };
  document.addEventListener('play', (e) => { if (e.target instanceof HTMLMediaElement) track(e.target); }, true);
  document.addEventListener('loadedmetadata', (e) => { if (e.target instanceof HTMLMediaElement) track(e.target); }, true);

  // --- Volume of Web Audio ------------------------------------------------
  const gains = new Set();
  if (window.AudioNode && window.AudioDestinationNode) {
    const connect = AudioNode.prototype.connect;
    const disconnect = AudioNode.prototype.disconnect;
    const gainOf = (ctx) => {
      let g = ctx.__otGain;
      if (!g) {
        g = ctx.createGain();
        g.__ot = true;
        g.gain.value = factor;
        connect.call(g, ctx.destination);
        ctx.__otGain = g;
        gains.add(g);
      }
      return g;
    };
    AudioNode.prototype.connect = function (dest, ...rest) {
      if (dest instanceof AudioDestinationNode && !this.__ot) {
        connect.call(this, gainOf(dest.context), ...rest);
        return dest;
      }
      return connect.call(this, dest, ...rest);
    };
    AudioNode.prototype.disconnect = function (dest, ...rest) {
      if (dest instanceof AudioDestinationNode && !this.__ot && dest.context.__otGain) {
        return disconnect.call(this, dest.context.__otGain, ...rest);
      }
      return disconnect.apply(this, arguments);
    };
  }

  // --- Media session: buttons and track position --------------------------
  const handlers = {};
  let pos = null;
  const ms = navigator.mediaSession;
  if (ms) {
    const setHandler = ms.setActionHandler.bind(ms);
    ms.setActionHandler = (action, h) => {
      handlers[action] = h || null;
      soon();
      return setHandler(action, h);
    };
    // A new track (title, cover) is sent at once too.
    const mdDesc = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(ms), 'metadata');
    if (mdDesc && mdDesc.set) {
      Object.defineProperty(ms, 'metadata', {
        configurable: true,
        get() { return mdDesc.get.call(ms); },
        set(v) { mdDesc.set.call(ms, v); soon(); },
      });
    }
    const pbDesc = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(ms), 'playbackState');
    if (pbDesc && pbDesc.set) {
      Object.defineProperty(ms, 'playbackState', {
        configurable: true,
        get() { return pbDesc.get.call(ms); },
        set(v) { pbDesc.set.call(ms, v); soon(); },
      });
    }
    if (ms.setPositionState) {
      const setPos = ms.setPositionState.bind(ms);
      ms.setPositionState = (st) => {
        pos = st && st.duration ? { duration: st.duration, position: st.position || 0, rate: st.playbackRate || 1, at: Date.now() } : null;
        return setPos(st);
      };
    }
  }

  const current = () => {
    let best = null;
    for (const m of els) {
      if (!m.paused && !m.ended) return m;
      if (m.currentSrc && (m.isConnected || !best)) best = m;
    }
    return best;
  };
  const artOf = (md) => {
    const list = (md && md.artwork) || [];
    let best = null, size = -1;
    for (const a of list) {
      const s = parseInt(String(a.sizes || '').split('x')[0], 10) || 0;
      if (s > size) { size = s; best = a.src; }
    }
    try { return best ? new URL(best, location.href).href : ''; } catch { return ''; }
  };
  const state = () => {
    const m = current();
    const md = ms && ms.metadata;
    const playing = m ? !m.paused && !m.ended : !!(ms && ms.playbackState === 'playing');
    let duration = 0, position = 0;
    if (m && isFinite(m.duration) && m.duration > 0) { duration = m.duration; position = m.currentTime; }
    else if (pos) { duration = pos.duration; position = Math.min(duration, pos.position + (playing ? (Date.now() - pos.at) / 1000 * pos.rate : 0)); }
    return {
      active: !!(m || (md && md.title)),
      playing,
      title: (md && md.title) || '',
      artist: (md && md.artist) || '',
      art: artOf(md),
      duration,
      position,
      next: !!handlers.nexttrack,
      prev: !!handlers.previoustrack,
      seek: !!handlers.seekto || !!m,
      volume: factor,
    };
  };

  // A link opened with the wheel or Ctrl+click goes to a background tab
  // next to this one (the browser is told just before it asks for it).
  const bgClick = (e) => {
    if (!(e.button === 1 || (e.button === 0 && (e.ctrlKey || e.metaKey)))) return;
    const a = e.target && e.target.closest && e.target.closest('a[href]');
    if (!a) return;
    try { window.chrome.webview.postMessage('otbg:'); } catch {}
  };
  window.addEventListener('mousedown', bgClick, true);
  window.addEventListener('keydown', (e) => { if (e.key === 'Enter' && (e.ctrlKey || e.metaKey) && document.activeElement && document.activeElement.closest && document.activeElement.closest('a[href]')) { try { window.chrome.webview.postMessage('otbg:'); } catch {} } }, true);

  let last = '', timer = 0;
  const post = () => {
    timer = 0;
    if (!isTop || !window.chrome || !window.chrome.webview) return;
    const s = state();
    if (!s.active && !last) return;
    const text = JSON.stringify(s);
    if (text === last) return;
    last = text;
    try { window.chrome.webview.postMessage('otmedia:' + text); } catch {}
  };
  // Hidden pages (a panel site playing in the bottom player) get their
  // timers slowed down to once a minute, so changes are sent right away.
  let queued = false;
  function soon() {
    if (queued) return;
    queued = true;
    Promise.resolve().then(() => { queued = false; post(); });
  }
  if (isTop) setInterval(() => { const m = current(); if ((m && !m.paused) || (ms && ms.playbackState === 'playing')) post(); }, 1000);

  window.__otMedia = {
    setVolume(v) {
      factor = clamp(Number(v));
      els.forEach(apply);
      document.querySelectorAll('audio,video').forEach((m) => { track(m); apply(m); });
      gains.forEach((g) => { try { g.gain.value = factor; } catch {} });
      soon();
    },
    act(action, time) {
      const m = current();
      if (action === 'toggle') action = state().playing ? 'pause' : 'play';
      const h = handlers[action === 'seek' ? 'seekto' : action];
      try {
        if (action === 'seek') {
          if (h) h({ action: 'seekto', seekTime: time, fastSeek: false });
          else if (m) m.currentTime = time;
        } else if (h) {
          h({ action });
        } else if (m && action === 'play') {
          m.play();
        } else if (m && action === 'pause') {
          m.pause();
        }
      } catch {}
      soon();
      setTimeout(post, 300);
    },
    report() { last = ''; post(); },
  };
})();
