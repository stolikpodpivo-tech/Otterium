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
        $('#bar').style.width = dur ? (pos / dur * 100) + '%' : '0';
        clearTimeout(tick);
        if (st && st.playing) tick = setTimeout(draw, 500);
      }

      async function load() {
        src = await invoke('mini_source').catch(() => null);
        if (!src) return;
        if (src.state && src.state.state) { st = src.state.state; at = Date.now(); }
        draw();
      }

      const act = (action) => src && invoke('media_action', { target: 'label:' + src.label, action, time: null }).catch(() => {});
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
