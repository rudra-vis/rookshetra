// Four small jobs: the name and logo from brand.js, the look, the sheet being read, and the notes of the numbered marks.
(function () {
  const $ = (s) => [...document.querySelectorAll(s)];

  // the name and the logo, in one place: brand.js
  const brand = window.BRAND || {};
  if (brand.name) {
    $('[data-brand="name"]').forEach((el) => (el.textContent = brand.name));
    document.title = document.title.replace('Rookshetra', brand.name);
  }
  if (brand.logo) {
    $('img[data-brand="logo"]').forEach((el) => el.setAttribute('src', brand.logo));
    $('image[data-brand="logo"], link[rel="icon"]').forEach((el) => el.setAttribute('href', brand.logo));
  }

  // the look: kept on this computer only
  const looks = $('.looks button');
  const show = (name) => {
    document.documentElement.dataset.theme = name;
    looks.forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.look === name)));
  };
  looks.forEach((b) =>
    b.addEventListener('click', () => {
      show(b.dataset.look);
      try {
        localStorage.setItem('look', b.dataset.look);
      } catch {
        // a browser that keeps nothing still changes the look
      }
    }),
  );
  show(document.documentElement.dataset.theme || 'dark');

  // the sheet being read is marked in the row of numbers
  const links = new Map($('.ruler a').map((a) => [a.getAttribute('href').slice(1), a]));
  const seen = new IntersectionObserver(
    (entries) =>
      entries.forEach((e) => {
        if (!e.isIntersecting) return;
        links.forEach((a) => a.removeAttribute('aria-current'));
        const here = links.get(e.target.id);
        if (!here) return;
        here.setAttribute('aria-current', 'true');
        here.parentElement.scrollTo({ left: here.offsetLeft - here.parentElement.clientWidth / 2 });
      }),
    { rootMargin: '-20% 0px -70% 0px' },
  );
  $('.sheet').forEach((s) => seen.observe(s));

  // a numbered mark shows its note: point at it, click or tap it to keep it open, or reach it with Tab
  const tip = document.createElement('div');
  tip.className = 'tip';
  tip.hidden = true;
  tip.setAttribute('aria-hidden', 'true'); // the mark's own label has the same words
  document.body.append(tip);
  const noteOf = (mark) => mark.closest('.sheet').querySelector(`.notes li:nth-child(${mark.dataset.n}) span`);
  let on = null;
  let kept = false;
  let leaving = 0;

  // under the mark, above it, right or left of it: the first place inside the window that hides no other mark
  const place = () => {
    const m = on.getBoundingClientRect();
    const { width, height } = tip.getBoundingClientRect();
    const wide = document.documentElement.clientWidth - 8;
    const high = innerHeight - 8;
    const bar = document.querySelector('.top').getBoundingClientRect().bottom + 4;
    const x = Math.max(8, Math.min(m.left + (m.width - width) / 2, wide - width));
    const y = Math.max(bar, Math.min(m.top + (m.height - height) / 2, high - height));
    const spots = [[x, m.bottom + 2], [x, m.top - height - 2], [m.right + 2, y], [m.left - width - 2, y]];
    const others = [...on.closest('svg').querySelectorAll('.flag')].filter((f) => f !== on).map((f) => f.getBoundingClientRect());
    const fits = ([l, t]) => l >= 8 && l + width <= wide && t >= bar && t + height <= high;
    const free = ([l, t]) => !others.some((o) => o.right > l && o.left < l + width && o.bottom > t && o.top < t + height);
    const [left, top] = spots.find((s) => fits(s) && free(s)) ?? spots.find(fits) ?? spots[0];
    tip.style.left = `${left + scrollX}px`;
    tip.style.top = `${top + scrollY}px`;
  };
  const close = () => {
    clearTimeout(leaving);
    on?.classList.remove('on');
    on = null;
    kept = false;
    tip.hidden = true;
  };
  const open = (mark) => {
    clearTimeout(leaving);
    if (on === mark) return;
    close();
    on = mark;
    mark.classList.add('on');
    tip.replaceChildren(...noteOf(mark).cloneNode(true).childNodes);
    tip.hidden = false;
    place();
  };
  // a moment to move the mouse from the mark into the note
  const leave = () => {
    clearTimeout(leaving);
    if (!kept) leaving = setTimeout(close, 150);
  };
  const press = (mark) => {
    if (on === mark && kept) return close();
    open(mark);
    kept = true;
  };

  $('.flag').forEach((mark) => {
    mark.closest('svg').setAttribute('role', 'group');
    mark.setAttribute('role', 'button');
    mark.setAttribute('tabindex', '0');
    mark.setAttribute('aria-label', `Note ${mark.dataset.n}: ${noteOf(mark).textContent}`);
    mark.addEventListener('pointerenter', (e) => e.pointerType === 'mouse' && open(mark));
    mark.addEventListener('pointerleave', (e) => e.pointerType === 'mouse' && on === mark && leave());
    mark.addEventListener('focus', () => open(mark));
    mark.addEventListener('blur', () => on === mark && leave());
    mark.addEventListener('click', () => press(mark));
    mark.addEventListener('keydown', (e) => {
      if (e.key !== 'Enter' && e.key !== ' ') return;
      e.preventDefault();
      press(mark);
    });
  });
  tip.addEventListener('pointerenter', () => clearTimeout(leaving));
  tip.addEventListener('pointerleave', leave);
  // on a touch screen a tap goes through the open note, because a mark may lie beneath it
  document.addEventListener('pointerdown', (e) => tip.classList.toggle('through', e.pointerType === 'touch'), true);
  document.addEventListener('click', (e) => on && !e.target.closest('.flag, .tip') && close());
  document.addEventListener('keydown', (e) => e.key === 'Escape' && close());
  addEventListener('resize', close);
  // a drawing wider than the window scrolls sideways: the note goes with its mark, or closes when the mark is out of sight
  $('.paper').forEach((paper) =>
    paper.addEventListener('scroll', () => {
      if (!on || !paper.contains(on)) return;
      const m = on.getBoundingClientRect();
      const p = paper.getBoundingClientRect();
      if (m.right < p.left || m.left > p.right) close();
      else place();
    }, { passive: true }),
  );
})();
