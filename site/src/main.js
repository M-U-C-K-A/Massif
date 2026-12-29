// The few things the site does in the browser: the theme, the menu, the
// download page for the visitor's system, and the
// guide's "On this page".
(() => {
  const root = document.documentElement;
  const base = (document.querySelector('link[rel=stylesheet]')?.getAttribute('href') || '/assets/style.css').replace(/\/assets\/style\.css$/, '');

  // Theme: the system's until the visitor picks one.
  const dark = () => (root.dataset.theme ? root.dataset.theme === 'dark' : matchMedia('(prefers-color-scheme: dark)').matches);
  document.querySelector('.theme-btn')?.addEventListener('click', () => {
    const t = dark() ? 'light' : 'dark';
    root.dataset.theme = t;
    try { localStorage.setItem('massif-theme', t); } catch (e) {}
  });

  // The home page's three sides, one at a time under their tabs. Without this
  // they follow each other, and the tiles lead to them.
  const sides = document.querySelector('.sides');
  if (sides) {
    const tabs = [...sides.querySelectorAll('.side-tile')];
    const show = (tab, focus) => {
      tabs.forEach((t) => {
        const on = t === tab;
        t.setAttribute('aria-selected', String(on));
        t.tabIndex = on ? 0 : -1;
        document.querySelector(t.hash).hidden = !on;
      });
      if (focus) tab.focus();
    };
    const asked = () => tabs.find((t) => t.hash === location.hash);
    sides.classList.add('picked');
    sides.setAttribute('role', 'tablist');
    tabs.forEach((t, k) => {
      const side = document.querySelector(t.hash);
      t.id = `tab-${side.id}`;
      t.setAttribute('role', 'tab');
      t.setAttribute('aria-controls', side.id);
      side.setAttribute('role', 'tabpanel');
      side.setAttribute('aria-labelledby', t.id);
      t.addEventListener('click', (e) => { e.preventDefault(); show(t); history.replaceState(null, '', t.hash); });
      t.addEventListener('keydown', (e) => {
        const to = { ArrowRight: k + 1, ArrowLeft: k - 1, Home: 0, End: tabs.length - 1 }[e.key];
        if (e.key === ' ') { e.preventDefault(); t.click(); }
        if (to === undefined) return;
        e.preventDefault();
        show(tabs[(to + tabs.length) % tabs.length], true);
      });
    });
    show(asked() || tabs[0]);
    const follow = () => { const t = asked(); if (t) { show(t); sides.scrollIntoView(); } };
    addEventListener('hashchange', follow);
    if (asked()) follow();
  }

  // The carousels: a button for each picture, and arrows over them.
  document.querySelectorAll('.carousel').forEach((box) => {
    const strip = box.querySelector('.strip');
    const slides = [...strip.children];
    let at = 0;
    const go = (k) => strip.scrollTo({ left: slides[k].offsetLeft - slides[0].offsetLeft });
    const button = (cls, label, act) => {
      const b = document.createElement('button');
      b.type = 'button';
      if (cls) { b.className = cls; b.setAttribute('aria-label', label); } else b.textContent = label;
      b.addEventListener('click', act);
      return b;
    };
    const steps = document.createElement('div');
    steps.className = 'picks';
    const marks = slides.map((s, k) => button('', s.dataset.label, () => go(k)));
    steps.append(...marks);
    const back = button('arrow back', 'Previous picture', () => go(Math.max(at - 1, 0)));
    const next = button('arrow next', 'Next picture', () => go(Math.min(at + 1, slides.length - 1)));
    box.append(back, next, steps);
    const mark = (k) => {
      at = k;
      marks.forEach((m, i) => m.setAttribute('aria-current', String(i === k)));
      back.hidden = k === 0;
      next.hidden = k === slides.length - 1;
    };
    mark(0);
    // A section that is not shown has no width: it keeps its mark.
    strip.addEventListener('scroll', () => {
      if (strip.clientWidth) mark(Math.min(Math.round(strip.scrollLeft / strip.clientWidth), slides.length - 1));
    }, { passive: true });
    new ResizeObserver(() => {
      const h = slides[0].querySelector('img').offsetHeight;
      if (!h) return;
      box.style.setProperty('--shown', `${h}px`);
      strip.scrollTo({ left: at * strip.clientWidth, behavior: 'instant' });
    }).observe(strip);
  });

  // On narrow screens, the menu and the guide's drawer: one open at a time,
  // the page under it still, closed by Escape, a link or the backdrop.
  const panels = [];
  const panel = (el, buttons, focus) => {
    if (!el) return;
    const set = (open) => {
      if (open) panels.forEach((p) => p !== self && p.set(false));
      el.hidden = !open;
      buttons.forEach((b) => b.setAttribute('aria-expanded', String(open)));
      root.classList.toggle('locked', panels.some((p) => !p.el.hidden));
    };
    const self = { el, set };
    panels.push(self);
    buttons.forEach((b) => b.addEventListener('click', () => { set(el.hidden); if (!el.hidden && focus) focus(b); }));
    el.addEventListener('click', (e) => { if (e.target === el || e.target.closest('a[href]')) set(false); });
    return self;
  };
  panel(document.getElementById('sheet'), [...document.querySelectorAll('.menu-btn')]);
  const drawer = document.getElementById('guide-drawer');
  panel(drawer, [...document.querySelectorAll('.guide-open, .guide-find')], (b) => {
    if (b.classList.contains('guide-find')) drawer.querySelector('[data-search]')?.focus();
    else drawer.querySelector('.side [aria-current]')?.scrollIntoView({ block: 'center' });
  });
  drawer?.querySelector('.drawer-close')?.addEventListener('click', () => panels.find((p) => p.el === drawer).set(false));
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape') panels.forEach((p) => !p.el.hidden && p.set(false)); });
  // Back to a wide window: nothing stays open behind the layout.
  matchMedia('(min-width: 901px)').addEventListener?.('change', (m) => m.matches && panels.forEach((p) => p.set(false)));

  // The visitor's system, when it is one Massif runs on.
  const ua = navigator.userAgent;
  const platform = (navigator.userAgentData?.platform || navigator.platform || '').toLowerCase();
  const mobile = /android|iphone|ipad|ipod/i.test(ua) || (navigator.maxTouchPoints > 1 && /mac/.test(platform));
  const os = mobile ? '' : /win/.test(platform) || /windows/i.test(ua) ? 'windows' : /mac/.test(platform) || /mac os/i.test(ua) ? 'macos' : /linux|x11/.test(platform) || /linux/i.test(ua) ? 'linux' : '';

  // The home page's button names the system and links its file.
  const names = { windows: 'Windows', macos: 'macOS', linux: 'Linux' };
  const direct = os && document.querySelector('[data-download]');
  if (direct?.dataset[os]) { direct.href = direct.dataset[os]; direct.textContent = `Download for ${names[os]}`; }

  const card = os && document.querySelector(`.os-card[data-os="${os}"]`);
  if (card) {
    card.classList.add('mine');
    card.parentElement.prepend(card);
    const label = document.createElement('span');
    label.className = 'platform-label';
    label.textContent = 'Your platform';
    card.querySelector('.os-head').append(label);
  }

  const showStartupHelp = () => {
    if (location.hash === '#if-massif-does-not-start') {
      const help = document.querySelector('.download-help');
      if (help) help.open = true;
    }
  };
  showStartupHelp();
  addEventListener('hashchange', showStartupHelp);

  // The guide's "On this page" follows the reading.
  const toc = document.querySelectorAll('.toc a');
  if (toc.length && 'IntersectionObserver' in window) {
    const heads = [...toc].map((a) => document.getElementById(decodeURIComponent(a.hash.slice(1)))).filter(Boolean);
    const seen = new Set();
    const io = new IntersectionObserver((es) => {
      es.forEach((e) => (e.isIntersecting ? seen.add(e.target) : seen.delete(e.target)));
      const first = heads.find((h) => seen.has(h));
      if (first) toc.forEach((a) => a.classList.toggle('on', a.hash === '#' + first.id));
    }, { rootMargin: '-70px 0px -60% 0px' });
    heads.forEach((h) => io.observe(h));
  }
  // The guide's search: titles first, then headings, then the text.
  const boxes = document.querySelectorAll('[data-search]');
  if (boxes.length) {
    let index = null;
    const load = () => index || (index = fetch(`${base}/assets/search.json`).then((r) => r.json()).catch(() => []));
    const escH = (s) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
    const mark = (s, q) => escH(s).replace(new RegExp(`(${q.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')})`, 'ig'), '<mark>$1</mark>');
    const find = (pages, q) => {
      const lq = q.toLowerCase(), out = [];
      for (const p of pages) {
        if (p.t.toLowerCase().includes(lq)) out.push({ score: 100 - p.t.length / 10, u: p.u, g: p.g, t: p.t, s: p.s });
        for (const [h, id] of p.h) if (h.toLowerCase().includes(lq)) out.push({ score: 50, u: `${p.u}#${id}`, g: `${p.g} · ${p.t}`, t: h, s: '' });
        const i = p.x.toLowerCase().indexOf(lq);
        if (i >= 0 && !p.t.toLowerCase().includes(lq)) out.push({ score: 10, u: p.u, g: p.g, t: p.t, s: (i > 40 ? '…' : '') + p.x.slice(Math.max(0, i - 40), i + 80) + '…' });
      }
      const seen = new Set();
      return out.sort((a, b) => b.score - a.score).filter((r) => !seen.has(r.u) && seen.add(r.u)).slice(0, 8);
    };
    boxes.forEach((input) => {
      const list = input.parentElement.querySelector('.results');
      let on = -1;
      const show = async () => {
        const q = input.value.trim();
        if (q.length < 2) { list.hidden = true; return; }
        const hits = find(await load(), q);
        on = -1;
        list.innerHTML = hits.length ? hits.map((r) => `<a href="${r.u}"><small>${escH(r.g)}</small>${mark(r.t, q)}${r.s ? `<span>${mark(r.s, q)}</span>` : ''}</a>`).join('') : `<div class="none">${input.parentElement.querySelector('template')?.innerHTML || ''}<p>Nothing found for “${escH(q)}”.</p></div>`;
        list.hidden = false;
      };
      input.addEventListener('input', show);
      input.addEventListener('focus', () => { load(); if (input.value.trim().length > 1) show(); });
      // In the phone's drawer the results stay while the keyboard goes away.
      if (!input.closest('.drawer')) input.addEventListener('blur', () => setTimeout(() => { list.hidden = true; }, 150));
      input.addEventListener('keydown', (e) => {
        const links = [...list.querySelectorAll('a')];
        if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
          e.preventDefault();
          on = (on + (e.key === 'ArrowDown' ? 1 : -1) + links.length) % links.length;
          links.forEach((a, k) => a.classList.toggle('on', k === on));
        } else if (e.key === 'Enter' && links.length) {
          location.href = (links[on] || links[0]).href;
        } else if (e.key === 'Escape') { input.value = ''; list.hidden = true; input.blur(); }
      });
    });
    document.addEventListener('keydown', (e) => {
      if (e.key !== '/' || /input|textarea/i.test(document.activeElement?.tagName)) return;
      const visible = [...boxes].find((b) => b.offsetParent);
      if (visible) { e.preventDefault(); visible.focus(); }
    });
  }

  // The mascots blink now and then and look towards the pointer, drawn by the
  // Avatar Lab's own code; still when the visitor asked for less motion.
  const mascots = [...document.querySelectorAll('[data-mascot]')];
  if (mascots.length && !matchMedia('(prefers-reduced-motion: reduce)').matches) {
    const start = async () => {
      const [{ BUILT_IN }, { avatarMarkup }] = await Promise.all([import(`${base}/avatars/lib/characters.js`), import(`${base}/avatars/lib/render.js`)]);
      let pointer = null, running = false;
      const all = mascots.map((el) => ({ el, c: BUILT_IN.find((b) => b.id === el.dataset.mascot), x: 0, y: 0, seen: false, blinkAt: performance.now() + 800 + Math.random() * 4000, drawn: '' }));
      const frame = (now) => {
        running = false;
        let next = Infinity;
        for (const m of all) {
          if (!m.seen) continue;
          let tx = 0, ty = 0;
          if (pointer) {
            const r = m.el.getBoundingClientRect();
            const dx = pointer[0] - r.left - r.width / 2, dy = pointer[1] - r.top - r.height / 2, d = Math.hypot(dx, dy) || 1, k = Math.min(1, d / 260);
            tx = (dx / d) * 9 * k; ty = (dy / d) * 7 * k;
          }
          m.x += (tx - m.x) * 0.16; m.y += (ty - m.y) * 0.16;
          const moving = Math.abs(tx - m.x) + Math.abs(ty - m.y) > 0.15;
          const b = now - m.blinkAt;
          const blink = b < 0 ? 0 : Math.max(0, 1 - Math.abs(b - 80) / 80);
          if (b > 160) m.blinkAt = now + 2600 + Math.random() * 4200;
          const key = `${m.x.toFixed(1)},${m.y.toFixed(1)},${blink.toFixed(2)}`;
          if (key !== m.drawn) { m.drawn = key; m.el.innerHTML = avatarMarkup(m.c, { lookX: m.x, lookY: m.y, blink }, { face: m.el.dataset.face, uid: m.el.dataset.uid }); }
          next = Math.min(next, moving || (b >= 0 && b <= 160) ? 0 : m.blinkAt - now);
        }
        if (next === 0) wake(); else if (next < Infinity) { clearTimeout(timer); timer = setTimeout(wake, Math.max(0, next)); }
      };
      let timer = 0;
      const wake = () => { if (!running && !document.hidden) { running = true; requestAnimationFrame(frame); } };
      const io = new IntersectionObserver((es) => { es.forEach((e) => { all.find((m) => m.el === e.target).seen = e.isIntersecting; }); wake(); });
      all.forEach((m) => io.observe(m.el));
      addEventListener('pointermove', (e) => { if (e.pointerType === 'mouse') { pointer = [e.clientX, e.clientY]; wake(); } }, { passive: true });
      document.addEventListener('visibilitychange', wake);
    };
    (window.requestIdleCallback || setTimeout)(() => start().catch(() => {}));
  }
})();
