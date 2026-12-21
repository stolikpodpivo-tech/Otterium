    (() => {
      const T = window.__TAURI__;
      const invoke = T.core.invoke;
      const $ = (s) => document.querySelector(s);
      const PLAY = '<svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor"><path d="M8 5.5v13l11-6.5z"/></svg>';
      const PAUSE = '<svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor"><path d="M7 5h3.5v14H7zM13.5 5H17v14h-3.5z"/></svg>';
      let src = null, st = null, at = 0, tick = 0;
      const host = (u) => { try { return new URL(u).hostname.replace(/^www\./, ''); } catch { return ''; } };

      function draw() {
        if (!src) return;
        if (st && typeof st.volume === 'number' && Date.now() > volUntil && Math.abs(st.volume - volume) > 0.004) { volume = st.volume; showVol(); }
        const h = host(src.url);
        $('#title').textContent = (st && st.title) || h;
        $('#artist').textContent = (st && st.artist) || '';
        const cover = $('#cover');
        const art = (st && st.art) || '';
        if (cover.dataset.art !== art) {
          cover.dataset.art = art;
          cover.replaceChildren();
          if (art) { const img = new Image(); img.referrerPolicy = 'no-referrer'; img.src = art; img.onerror = () => cover.replaceChildren(); cover.appendChild(img); }
        }
        $('#play').innerHTML = st && st.playing ? PAUSE : PLAY;
        $('#prev').disabled = !(st && st.prev);
        $('#next').disabled = !(st && st.next);
        const site = $('#site');
        if (site.dataset.host !== h) {
          site.dataset.host = h;
          site.replaceChildren();
          const img = new Image();
          img.referrerPolicy = 'no-referrer';
          img.src = `https://www.google.com/s2/favicons?domain=${encodeURIComponent(h)}&sz=64`;
          img.onerror = () => img.remove();
          const name = document.createElement('span');
          name.textContent = h;
          site.append(img, name);
        }
        const dur = (st && st.duration) || 0;
        let pos = st ? st.position + (st.playing ? (Date.now() - at) / 1000 : 0) : 0;
        if (dur) pos = Math.min(dur, pos);
        if (drag != null) pos = drag * dur;
        const pct = dur ? (pos / dur * 100) + '%' : '0';
        $('#bar').style.width = pct;
        $('#knob').style.left = pct;
        $('#seek').classList.toggle('off', !(dur && st && st.seek));
        $('#t-pos').textContent = dur ? clock(pos) : '';
        $('#t-dur').textContent = dur ? clock(dur) : '';
        clearTimeout(tick);
        if (st && st.playing) tick = setTimeout(draw, 500);
      }

      async function load() {
        src = await invoke('mini_source').catch(() => null);
        if (!src) return;
        if (src.state && src.state.state) { st = src.state.state; at = Date.now(); }
        draw();
      }

      // Volume of the site: the speaker button opens a slider in place of
      // the site name; the mouse wheel over the window works too.
      const SPK = (v) => `<svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 9.5h3.5L12 5.5v13l-4.5-4H4z" fill="currentColor"/>${v === 0 ? '<path d="M16 9.5l5 5M21 9.5l-5 5"/>' : (v < 0.5 ? '<path d="M15.5 9.5a3.5 3.5 0 0 1 0 5"/>' : '<path d="M15.5 9.5a3.5 3.5 0 0 1 0 5"/><path d="M18 7a7 7 0 0 1 0 10"/>')}</svg>`;
      let volume = 1, volUntil = 0, lastLoud = 1;
      function showVol() {
        const r = $('#vol-range');
        r.value = Math.round(volume * 100);
        r.style.setProperty('--v', Math.round(volume * 100) + '%');
        $('#vol-val').textContent = Math.round(volume * 100) + '%';
        $('#vol').innerHTML = SPK(volume);
      }
      function setVol(v) {
        volume = Math.max(0, Math.min(1, v));
        if (volume > 0) lastLoud = volume;
        volUntil = Date.now() + 1500;
        showVol();
        if (src) invoke('set_media_volume', { target: 'label:' + src.label, volume }).catch(() => {});
      }
      $('#vol').onclick = () => document.querySelector('.wrap').classList.toggle('vol-open');
      $('#vol-range').oninput = (e) => setVol(Number(e.target.value) / 100);
      document.addEventListener('wheel', (e) => { e.preventDefault(); setVol(Math.round((volume - Math.sign(e.deltaY) * 0.05) * 100) / 100); }, { passive: false });
      showVol();

      const act = (action, time = null) => src && invoke('media_action', { target: 'label:' + src.label, action, time }).catch(() => {});
      function clock(s) {
        s = Math.max(0, Math.floor(s));
        const h = Math.floor(s / 3600), m = Math.floor(s % 3600 / 60), x = String(s % 60).padStart(2, '0');
        return h ? `${h}:${String(m).padStart(2, '0')}:${x}` : `${m}:${x}`;
      }
      // Seek: click or drag along the bar at the bottom.
      let drag = null;
      const seek = $('#seek');
      const frac = (e) => { const r = seek.getBoundingClientRect(); return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)); };
      seek.addEventListener('pointerdown', (e) => {
        if (seek.classList.contains('off')) return;
        e.preventDefault(); e.stopPropagation();
        seek.setPointerCapture(e.pointerId);
        seek.classList.add('drag');
        drag = frac(e); draw();
      });
      seek.addEventListener('pointermove', (e) => { if (drag != null) { drag = frac(e); draw(); } });
      const finish = (e) => {
        if (drag == null) return;
        const dur = (st && st.duration) || 0;
        const time = frac(e) * dur;
        drag = null;
        seek.classList.remove('drag');
        if (st && dur) { st.position = time; at = Date.now(); }
        draw();
        act('seek', time);
      };
      seek.addEventListener('pointerup', finish);
      seek.addEventListener('pointercancel', () => { drag = null; seek.classList.remove('drag'); draw(); });
      $('#play').onclick = () => {
        if (st) { st.position = st.position + (st.playing ? (Date.now() - at) / 1000 : 0); at = Date.now(); st.playing = !st.playing; draw(); }
        act('toggle');
      };
      $('#next').onclick = () => act('nexttrack');
      $('#prev').onclick = () => act('previoustrack');
      $('#close').onclick = () => invoke('mini_close').catch(() => {});

      T.event.listen('media-state', (e) => {
        const p = e.payload || {};
        if (!src || p.label !== src.label) return;
        st = p.state; at = Date.now();
        draw();
      });
      T.event.listen('mini-source', load);
      load();
    })();
