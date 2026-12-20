// Pawchive Downloader's website: menu, language suggestion, look switcher,
// site search, the live version, live demo, film chapters, the guide's
// filter, code copying and the motion. No libraries.
/* global __BANNERS__, __LOOKS__ -- filled in by site/build.mjs */
(() => {
  const BANNERS = __BANNERS__;
  const LOOKS = __LOOKS__;
  const root = document.documentElement;
  const reduced = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
  const store = {
    get: (k) => {
      try {
        return localStorage.getItem(k);
      } catch {
        return null;
      }
    },
    set: (k, v) => {
      try {
        localStorage.setItem(k, v);
      } catch {
        /* private mode */
      }
    },
  };
  const siteRoot = new URL(
    document.querySelector('link[rel="stylesheet"]').getAttribute('href'),
    location.href,
  ).href.replace(/assets\/site\.css.*$/, '');

  // ---------------------------------------------------------------- menu

  const menuBtn = document.querySelector('.menu-btn');
  const nav = document.getElementById('nav');
  if (menuBtn && nav) {
    const label = menuBtn.querySelector('.label');
    const setOpen = (open) => {
      nav.classList.toggle('open', open);
      menuBtn.setAttribute('aria-expanded', String(open));
      label.textContent = open ? menuBtn.dataset.close : menuBtn.dataset.open;
    };
    menuBtn.addEventListener('click', () => setOpen(!nav.classList.contains('open')));
    nav.addEventListener('click', (e) => {
      if (e.target.closest('ul a')) setOpen(false);
    });
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && nav.classList.contains('open')) {
        setOpen(false);
        menuBtn.focus();
      }
    });
  }
  // Pop-up menus (language, look) close on a click elsewhere or Escape, and
  // only one is open at a time.
  const pops = [...document.querySelectorAll('details.langs, details.pop')];
  document.addEventListener('click', (e) => {
    for (const d of pops) if (d.open && !d.contains(e.target)) d.open = false;
  });
  for (const d of pops) {
    d.addEventListener('toggle', () => {
      if (d.open) for (const o of pops) if (o !== d) o.open = false;
    });
    d.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && d.open) {
        d.open = false;
        d.querySelector('summary').focus();
      }
    });
  }

  // The header gets a little smaller once the page scrolls, and a button to
  // jump back up appears further down.
  const top = document.querySelector('.top');
  const toTop = document.querySelector('.to-top');
  let ticking = false;
  const onScroll = () => {
    ticking = false;
    const y = scrollY;
    top?.classList.toggle('scrolled', y > 12);
    if (toTop) toTop.hidden = y < innerHeight * 1.2;
  };
  addEventListener(
    'scroll',
    () => {
      if (!ticking) {
        ticking = true;
        requestAnimationFrame(onScroll);
      }
    },
    { passive: true },
  );
  onScroll();
  toTop?.addEventListener('click', (e) => {
    e.preventDefault();
    scrollTo({ top: 0, behavior: reduced() ? 'auto' : 'smooth' });
    document.getElementById('main')?.focus({ preventScroll: true });
  });

  // ---------------------------------------------------------------- language

  // Suggest the visitor's own language once, never redirect.
  const banner = document.querySelector('.lang-banner');
  const pageTag = root.lang.toLowerCase();
  if (banner && !store.get('pd-lang-choice')) {
    let pick = null;
    for (const raw of navigator.languages || [navigator.language]) {
      const tag = String(raw).toLowerCase();
      const base = tag.split('-')[0];
      if (tag === pageTag || base === pageTag) break;
      if (BANNERS[tag]) pick = BANNERS[tag];
      else if (base === 'zh' && !/tw|hk|mo|hant/.test(tag)) pick = BANNERS['zh-cn'];
      else if (base === 'pt') pick = BANNERS['pt-br'];
      else if (BANNERS[base]) pick = BANNERS[base];
      if (pick) break;
    }
    if (pick) {
      const here = location.pathname;
      const local = Object.values(BANNERS)
        .map((b) => b.dir)
        .filter(Boolean);
      const rel = here
        .slice(new URL(siteRoot).pathname.length)
        .replace(new RegExp(`^(${local.join('|')})/`), '');
      const target = `${siteRoot}${pick.dir ? `${pick.dir}/` : ''}${rel}`;
      banner.lang = pick.tag;
      const text = document.createElement('span');
      text.textContent = pick.text.replace('{lang}', pick.name);
      const go = document.createElement('a');
      go.href = target;
      go.hreflang = pick.tag;
      go.textContent = pick.switch;
      const no = document.createElement('button');
      no.type = 'button';
      no.textContent = pick.dismiss;
      go.addEventListener('click', () => store.set('pd-lang-choice', pick.tag));
      no.addEventListener('click', () => {
        store.set('pd-lang-choice', pageTag);
        banner.hidden = true;
      });
      banner.append(text, go, no);
      banner.hidden = false;
    }
  }
  for (const a of document.querySelectorAll('a[hreflang]')) {
    a.addEventListener('click', () => store.set('pd-lang-choice', a.hreflang.toLowerCase()));
  }

  // ---------------------------------------------------------------- looks

  const iconSets = {};
  async function loadIcons(look) {
    if (!iconSets[look]) {
      const res = await fetch(`${siteRoot}assets/icons/${look}.json`);
      iconSets[look] = await res.json();
    }
    return iconSets[look];
  }
  function redraw(look) {
    const set = iconSets[look];
    if (!set) return;
    for (const el of document.querySelectorAll('[data-icon]')) {
      const svg = set[el.dataset.icon];
      if (svg) el.innerHTML = svg;
    }
  }
  function apply(look) {
    root.dataset.look = look;
    for (const b of document.querySelectorAll('[data-wear]')) {
      if (b.hasAttribute('data-reset')) b.hidden = look === 'sticker';
      else if (!b.classList.contains('linklike'))
        b.setAttribute('aria-pressed', String(b.dataset.wear === look));
    }
    for (const card of document.querySelectorAll('[data-look-card]')) {
      card.toggleAttribute('data-current', card.dataset.lookCard === look);
    }
    for (const cat of document.querySelectorAll('[data-mascot]')) {
      const src = document.querySelector(`[data-look-card="${look}"] .mascot`);
      // Standard has no cat in the app either; it shows the app's icon.
      if (src) cat.innerHTML = src.outerHTML;
      else
        cat.innerHTML = `<img class="mascot logo" src="${siteRoot}assets/icon-180.png" width="180" height="180" alt="">`;
    }
    const frame = document.querySelector('.demo-frame iframe');
    if (frame) {
      const u = new URL(frame.src);
      if (u.searchParams.get('look') !== look) {
        u.searchParams.set('look', look);
        frame.src = u.href;
      }
    }
  }
  // The app picture at the top of the home page, in the look being worn.
  const hero = document.querySelector('img[data-hero]');
  const heroSrc = (look) => `${hero.dataset.hero}${look === 'sticker' ? '' : `-${look}`}.webp`;
  const heroPicture = (look) => {
    if (!hero) return Promise.resolve();
    const img = new Image();
    img.src = heroSrc(look);
    // A slow picture doesn't hold the switch up for long.
    return Promise.race([img.decode().catch(() => {}), new Promise((r) => setTimeout(r, 900))]);
  };
  // Looks differ in border widths and spacing, so everything above the reader
  // gets a few pixels taller or shorter on a switch. Browsers don't make up
  // for it here (the cards' tilt changes too, which turns that off), so the
  // page is moved back by hand: the pressed button stays under the pointer,
  // or, from the header, whatever is at the top of the screen stays put.
  // Positions are read without transforms, so a card's tilt or a hover lift
  // doesn't count as the page moving.
  const pageTop = (el) => {
    let y = 0;
    for (let e = el; e; e = e.offsetParent) y += e.offsetTop;
    return y;
  };
  function holdPlace(from) {
    if (scrollY < 2) return () => {};
    let el = from && !from.closest('.top') ? from : null;
    if (!el) {
      const below = (document.querySelector('.top')?.getBoundingClientRect().bottom ?? 0) + 12;
      for (const x of [0.5, 0.3, 0.7]) {
        let hit = document.elementFromPoint(innerWidth * x, below);
        while (hit && !(hit instanceof HTMLElement)) hit = hit.parentElement;
        if (hit && hit !== document.body && hit !== root && !hit.closest('.top')) {
          el = hit;
          break;
        }
      }
    }
    if (!el) return () => {};
    const before = pageTop(el);
    return () => {
      const moved = pageTop(el) - before;
      if (moved) scrollTo({ top: scrollY + moved, behavior: 'instant' });
    };
  }
  async function wear(look, save, from) {
    if (!LOOKS.includes(look)) look = 'sticker';
    if (save) store.set('pd-look', look);
    if (!from && look === 'sticker' && root.dataset.look === 'sticker') return apply(look);
    // Load the new icons and app picture first, so everything changes in one go.
    await Promise.all([loadIcons(look).catch(() => {}), heroPicture(look)]);
    const swap = () => {
      const restore = holdPlace(from);
      apply(look);
      redraw(look);
      if (hero) hero.src = heroSrc(look);
      restore();
    };
    if (!from || look === root.dataset.look || reduced() || !document.startViewTransition)
      return swap();
    // The new look spreads out from the button that was pressed.
    const r = from.getBoundingClientRect();
    const x = r.left + r.width / 2;
    const y = r.top + r.height / 2;
    const end = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
    root.style.setProperty('--vt-x', `${x}px`);
    root.style.setProperty('--vt-y', `${y}px`);
    root.style.setProperty('--vt-r', `${end}px`);
    document.startViewTransition(swap);
  }
  // Icons have to be fetched before the switch, so load them on intent.
  for (const b of document.querySelectorAll('[data-wear]')) {
    const prefetch = () => {
      loadIcons(b.dataset.wear).catch(() => {});
      heroPicture(b.dataset.wear);
    };
    b.addEventListener('pointerenter', prefetch, { once: true });
    b.addEventListener('focus', prefetch, { once: true });
    b.addEventListener('click', () => {
      wear(b.dataset.wear, true, b);
      b.closest('details')?.removeAttribute('open');
    });
  }
  const saved = store.get('pd-look');
  wear(saved && LOOKS.includes(saved) ? saved : 'sticker', false);

  // ---------------------------------------------------------------- version

  // The pages carry the version they were built with. The newest published
  // release on GitHub replaces it, checked at most every six hours.
  const versionEls = document.querySelectorAll('[data-version]');
  if (versionEls.length) {
    const show = (rel) => {
      if (!rel || !/^\d+\.\d+\.\d+$/.test(rel.v)) return;
      for (const el of versionEls) el.textContent = rel.v;
      const when = document.querySelector('[data-release-date]');
      if (when && /^\d{4}-\d{2}-\d{2}/.test(rel.d)) {
        when.dateTime = rel.d.slice(0, 10);
        when.textContent = new Intl.DateTimeFormat(root.lang, {
          dateStyle: 'long',
          timeZone: 'UTC',
        }).format(new Date(rel.d));
      }
      const link = document.querySelector('[data-release-link]');
      if (link) link.href = `https://github.com/VoxDroid/PawchiveDownloader/releases/tag/v${rel.v}`;
    };
    let cached;
    try {
      cached = JSON.parse(store.get('pd-release') || 'null');
    } catch {
      cached = null;
    }
    if (cached) show(cached);
    if (!cached || Date.now() - cached.at > 6 * 3600 * 1000) {
      fetch('https://api.github.com/repos/VoxDroid/PawchiveDownloader/releases/latest', {
        headers: { Accept: 'application/vnd.github+json' },
      })
        .then((r) => (r.ok ? r.json() : null))
        .then((r) => {
          if (!r || r.draft || r.prerelease) return;
          const rel = {
            v: String(r.tag_name || '').replace(/^v/, ''),
            d: String(r.published_at || ''),
            at: Date.now(),
          };
          if (!/^\d+\.\d+\.\d+$/.test(rel.v)) return;
          store.set('pd-release', JSON.stringify(rel));
          show(rel);
        })
        .catch(() => {
          /* offline or rate-limited: the built-in version stays */
        });
    }
  }

  // ---------------------------------------------------------------- demo

  const frameBox = document.querySelector('.demo-frame');
  if (frameBox) {
    frameBox.querySelector('[data-start]').addEventListener('click', () => {
      const phone = matchMedia('(max-width: 620px)').matches;
      const url = new URL(phone ? frameBox.dataset.phone : frameBox.dataset.demo, location.href);
      url.searchParams.set('look', root.dataset.look || 'sticker');
      const iframe = document.createElement('iframe');
      iframe.title = frameBox.dataset.title;
      iframe.src = url.href;
      iframe.setAttribute('allow', 'fullscreen');
      const loading = frameBox.querySelector('.loading');
      loading.hidden = false;
      iframe.addEventListener('load', () => {
        loading.hidden = true;
        frameBox.querySelector('img')?.remove();
      });
      frameBox.querySelector('[data-start]').remove();
      frameBox.classList.add('started');
      frameBox.append(iframe);
      iframe.focus();
    });
  }

  // ---------------------------------------------------------------- film

  const video = document.querySelector('video[data-film]');
  if (video) {
    const buttons = [...document.querySelectorAll('.chapters button')];
    for (const b of buttons) {
      b.addEventListener('click', () => {
        video.currentTime = Number(b.dataset.t);
        video.play().catch(() => {});
        video.scrollIntoView({ block: 'center', behavior: 'smooth' });
      });
    }
    video.addEventListener('timeupdate', () => {
      let current = null;
      for (const b of buttons) if (video.currentTime >= Number(b.dataset.t) - 0.25) current = b;
      for (const b of buttons) b.setAttribute('aria-current', String(b === current));
    });
    // Captions follow the page's language.
    for (const tr of video.textTracks)
      tr.mode = tr.language.toLowerCase() === root.lang.toLowerCase() ? 'showing' : 'disabled';
  }

  // ---------------------------------------------------------------- guide

  // The guide's own filter, over its topics.
  const filter = document.querySelector('[data-guide-search]');
  if (filter) {
    const topics = [...document.querySelectorAll('.topic[data-search]')];
    const empty = document.querySelector('[data-guide-empty]');
    const groups = [...document.querySelectorAll('.tgroup')];
    filter.addEventListener('input', () => {
      const q = filter.value.trim().toLowerCase();
      let shown = 0;
      for (const t of topics) {
        const hit = !q || t.dataset.search.includes(q);
        t.hidden = !hit;
        if (hit) shown++;
      }
      for (const g of groups) g.hidden = ![...g.querySelectorAll('.topic')].some((t) => !t.hidden);
      empty.hidden = shown > 0;
    });
  }

  // The side list marks the part of the page being read.
  const tocLinks = new Map(
    [...document.querySelectorAll('.toc a[href^="#"]')].map((a) => [a.hash.slice(1), a]),
  );
  if (tocLinks.size) {
    const spy = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          if (!e.isIntersecting) continue;
          for (const a of tocLinks.values()) a.classList.remove('here');
          tocLinks.get(e.target.id)?.classList.add('here');
        }
      },
      { rootMargin: '-30% 0px -60% 0px' },
    );
    for (const id of tocLinks.keys()) {
      const el = document.getElementById(id);
      if (el) spy.observe(el);
    }
  }

  // ---------------------------------------------------------------- develop

  // Tabs for each system, opened on the visitor's own.
  for (const box of document.querySelectorAll('[data-tabs]')) {
    const tabs = [...box.querySelectorAll('[role="tab"]')];
    const select = (tab, focus) => {
      for (const t of tabs) {
        const on = t === tab;
        t.setAttribute('aria-selected', String(on));
        t.tabIndex = on ? 0 : -1;
        document.getElementById(t.getAttribute('aria-controls')).hidden = !on;
      }
      if (focus) tab.focus();
    };
    const ua = `${navigator.userAgentData?.platform ?? ''} ${navigator.userAgent}`;
    const mine =
      /Mac/i.test(ua) && !/iPhone|iPad/i.test(ua)
        ? 'mac'
        : /Win/i.test(ua)
          ? 'windows'
          : /Linux|X11/i.test(ua) && !/Android/i.test(ua)
            ? 'linux'
            : null;
    select(tabs.find((t) => t.dataset.os === mine) ?? tabs[0], false);
    for (const t of tabs) {
      t.addEventListener('click', () => select(t, false));
      t.addEventListener('keydown', (e) => {
        const i = tabs.indexOf(t);
        if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
          e.preventDefault();
          select(tabs[(i + (e.key === 'ArrowRight' ? 1 : tabs.length - 1)) % tabs.length], true);
        }
      });
    }
  }

  // Copy buttons on commands: they copy the commands, not the notes.
  for (const b of document.querySelectorAll('[data-copy]')) {
    b.addEventListener('click', async () => {
      try {
        await navigator.clipboard.writeText(b.dataset.copy);
        const label = b.textContent;
        b.textContent = b.dataset.done;
        b.classList.add('done');
        setTimeout(() => {
          b.textContent = label;
          b.classList.remove('done');
        }, 1600);
      } catch {
        /* no clipboard: the text can still be selected */
      }
    });
  }

  // ---------------------------------------------------------------- search

  const box = document.querySelector('dialog.search-box');
  if (box) {
    const input = box.querySelector('[data-search-input]');
    const list = box.querySelector('.results');
    const pages = JSON.parse(box.dataset.pages);
    let index = null;
    let active = -1;
    let shown = [];
    // Accents and case don't matter: "resume" finds "résumé".
    const norm = (s) => s.normalize('NFKD').replace(/[̀-ͯ]/g, '').toLowerCase();
    const load = async () => {
      if (index) return index;
      const res = await fetch(`${siteRoot}assets/search/${root.dataset.loc}.json`);
      index = (await res.json()).map((e) => ({ ...e, nt: norm(e.t), nx: norm(e.x) }));
      return index;
    };
    const mark = (text, terms) => {
      // The title with the matched words marked, built as text nodes.
      const frag = document.createDocumentFragment();
      const n = norm(text);
      const hits = [];
      for (const term of terms) {
        let at = n.indexOf(term);
        while (at >= 0 && term) {
          hits.push([at, at + term.length]);
          at = n.indexOf(term, at + term.length);
        }
      }
      hits.sort((a, b) => a[0] - b[0]);
      let pos = 0;
      for (const [a, b] of hits) {
        if (a < pos) continue;
        frag.append(text.slice(pos, a));
        const m = document.createElement('mark');
        m.textContent = text.slice(a, b);
        frag.append(m);
        pos = b;
      }
      frag.append(text.slice(pos));
      return frag;
    };
    const setActive = (i) => {
      const items = list.querySelectorAll('a');
      if (!items.length) return;
      active = (i + items.length) % items.length;
      items.forEach((a, j) => a.setAttribute('aria-selected', String(j === active)));
      items[active].scrollIntoView({ block: 'nearest' });
    };
    const run = async () => {
      const q = norm(input.value.trim());
      list.replaceChildren();
      active = -1;
      if (!q) return;
      if (!index) {
        const li = document.createElement('li');
        li.className = 'msg';
        li.textContent = box.dataset.loading;
        list.append(li);
      }
      const all = await load();
      if (norm(input.value.trim()) !== q) return;
      list.replaceChildren();
      const terms = q.split(/\s+/).filter(Boolean);
      shown = all
        .map((e) => {
          let score = 0;
          for (const t of terms) {
            if (e.nt.includes(t)) score += e.nt.startsWith(t) ? 6 : 4;
            else if (e.nx.includes(t)) score += 1;
            else return null;
          }
          return { e, score: score - e.t.length / 200 };
        })
        .filter(Boolean)
        .sort((a, b) => b.score - a.score)
        .slice(0, 40)
        .map((r) => r.e);
      if (!shown.length) {
        const li = document.createElement('li');
        li.className = 'msg';
        li.textContent = box.dataset.empty;
        list.append(li);
        return;
      }
      for (const e of shown) {
        const li = document.createElement('li');
        const a = document.createElement('a');
        a.href = siteRoot + e.u;
        a.setAttribute('role', 'option');
        const t = document.createElement('b');
        t.append(mark(e.t, terms));
        const where = document.createElement('span');
        where.className = 'where';
        where.textContent = pages[e.p] ?? e.p;
        a.append(where, t);
        if (e.x) {
          const x = document.createElement('span');
          x.className = 'snip';
          x.textContent = e.x;
          a.append(x);
        }
        a.addEventListener('click', () => box.close());
        li.append(a);
        list.append(li);
      }
      setActive(0);
    };
    let timer;
    input.addEventListener('input', () => {
      clearTimeout(timer);
      timer = setTimeout(run, 60);
    });
    input.addEventListener('keydown', (e) => {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        setActive(active + (e.key === 'ArrowDown' ? 1 : -1));
      } else if (e.key === 'Escape') {
        e.preventDefault();
        box.close();
      } else if (e.key === 'Enter') {
        const a = list.querySelectorAll('a')[active];
        if (a) {
          e.preventDefault();
          box.close();
          location.href = a.href;
        }
      }
    });
    const open = () => {
      if (box.open) return;
      box.showModal();
      input.select();
      load().catch(() => {});
    };
    for (const b of document.querySelectorAll('[data-search-open]'))
      b.addEventListener('click', open);
    document.addEventListener('keydown', (e) => {
      const typing = /^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement?.tagName ?? '');
      if ((e.key === 'k' || e.key === 'K') && (e.ctrlKey || e.metaKey)) {
        e.preventDefault();
        open();
      } else if (e.key === '/' && !typing && !box.open) {
        e.preventDefault();
        open();
      }
    });
    // A click on the dimmed page around the box closes it.
    box.addEventListener('click', (e) => {
      if (e.target === box) box.close();
    });
    // Macs show the shortcut with their own key.
    if (/Mac|iPhone|iPad/.test(navigator.platform))
      for (const k of document.querySelectorAll('.hotkey')) k.textContent = '⌘ K';
  }

  // ---------------------------------------------------------------- reveal

  // Panels drop in as they come into view, a few at a time, like stickers
  // being put down.
  if (!reduced() && 'IntersectionObserver' in window) {
    const targets = document.querySelectorAll(
      '.sheet > li, .path > li, .fgroup, .tags > li, .look-grid > li, .phones > li, .three > *, .tool-cards > li, .cmp-sec > .table-wrap, .dev-sec, .tgroup > .topic, .qa, .firstrun > li, .get-grid > *',
    );
    let batch = 0;
    let batchTimer = 0;
    const io = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          if (!e.isIntersecting) continue;
          e.target.style.setProperty('--d', `${Math.min(batch++, 6) * 70}ms`);
          e.target.classList.add('in');
          io.unobserve(e.target);
        }
        clearTimeout(batchTimer);
        batchTimer = setTimeout(() => (batch = 0), 120);
      },
      { rootMargin: '0px 0px -8% 0px' },
    );
    for (const t of targets) {
      const r = t.getBoundingClientRect();
      if (r.top > innerHeight) {
        t.classList.add('reveal');
        io.observe(t);
      }
    }
  }
})();
