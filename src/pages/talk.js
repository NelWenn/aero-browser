// Page de réponse et panneau. À chaque pas, AERO envoie toute la conversation (`talk::push`) : seul
// ce qui a changé est touché, et seuls les mots nouveaux apparaissent en fondu. Ce qui se lit déjà ne
// bouge pas, ce qu'on tape reste.
{
  const main = document.querySelector('main');
  const dock = document.querySelector('.dock');
  const field = dock.querySelector('textarea');
  const told = document.querySelector('p.told');
  const answers = document.body.className === 'ask';
  const still = matchMedia('(prefers-reduced-motion: reduce)');
  const tint = new CSSStyleSheet();
  document.adoptedStyleSheets = [tint];

  // --- Rapprocher la page de son nouvel état

  const parse = (html) => {
    const box = document.createElement('template');
    box.innerHTML = html;
    return box.content.firstElementChild;
  };
  // Les enfants d'un élément. Un texte et ses mots encore en fondu (`a-word`) comptent pour un.
  const items = (parent) => {
    const all = [];
    for (const node of parent.childNodes) {
      const text = node.nodeType === Node.TEXT_NODE || node.localName === 'a-word';
      const last = all.at(-1);
      if (text && last?.text != null) {
        last.text += node.textContent;
        last.nodes.push(node);
      } else all.push({ nodes: [node], text: text ? node.textContent : null });
    }
    return all;
  };
  const kin = (a, b) => {
    if (a.text != null || b.text != null) return a.text != null && b.text != null;
    const [x, y] = [a.nodes[0], b.nodes[0]];
    return x.localName === y.localName && x.classList[0] === y.classList[0];
  };
  // `born` reçoit les éléments ajoutés.
  const morph = (old, next, born) => {
    for (const { name } of [...old.attributes]) if (!next.hasAttribute(name)) old.removeAttribute(name);
    for (const { name, value } of next.attributes)
      if (old.getAttribute(name) !== value) old.setAttribute(name, value);
    const was = items(old);
    for (const item of items(next)) {
      const twin = was.length && kin(was[0], item) ? was.shift() : null;
      if (!twin) {
        for (const node of item.nodes) old.insertBefore(node, was[0]?.nodes[0] ?? null);
        if (item.text == null) born.push(item.nodes[0]);
      } else if (item.text == null) {
        morph(twin.nodes[0], item.nodes[0], born);
      } else if (item.text.startsWith(twin.text)) {
        if (item.text !== twin.text) twin.nodes.at(-1).after(item.text.slice(twin.text.length));
      } else {
        twin.nodes[0].before(item.text);
        twin.nodes.forEach((node) => node.remove());
      }
    }
    was.forEach(({ nodes }) => nodes.forEach((node) => node.remove()));
  };

  // --- Faire apparaître

  const rise = (el, i = 0) =>
    el.animate(
      { opacity: [0, 1], translate: ['0 10px', '0 0'] },
      { duration: 620, delay: i * 50, easing: 'cubic-bezier(0.2, 0.7, 0.1, 1)', fill: 'backwards' },
    );
  // Ce qui a un fond apparaît d'un bloc ; le reste, par mots.
  const WHOLE = 'pre, .sheet, .cite, code, li';
  // Les morceaux de `node` au-delà des `had` premiers caractères, dans l'ordre de lecture.
  const fresh = (node, had, size) => {
    const units = [];
    const packs = new RegExp(`(?:\\s*\\S+){1,${size}}\\s*`, 'g');
    let at = 0;
    const visit = (parent) => {
      for (const child of [...parent.childNodes]) {
        const from = at;
        const end = at + child.textContent.length;
        if (end <= had || child.localName === 'a-word') at = end;
        else if (child.nodeType === Node.TEXT_NODE) {
          const text = from < had ? child.splitText(had - from) : child;
          const words = (text.data.match(packs) ?? []).map((pack) => {
            const word = document.createElement('a-word');
            word.textContent = pack;
            return word;
          });
          if (words.length) text.replaceWith(...words);
          units.push(...words);
          at = end;
        } else if (from >= had && child.matches(WHOLE)) {
          units.push(child);
          at = end;
        } else visit(child);
      }
    };
    visit(node);
    return units;
  };
  // Les mots se suivent d'un envoi à l'autre : un nouveau n'apparaît jamais avant ceux d'avant, et la
  // file ne prend pas plus d'un tiers de seconde de retard sur ce qui est reçu.
  let queue = 0;
  const reveal = (prose, had) => {
    const units = fresh(prose, had, Math.ceil((prose.textContent.length - had) / 160) || 1);
    const now = document.timeline.currentTime;
    queue = Math.max(queue, now);
    const pace = Math.max(0, Math.min(24, (now + 330 - queue) / units.length));
    units.forEach((unit) => {
      const fade = unit.animate({ opacity: [0, 1] }, { duration: 420, easing: 'ease-out', fill: 'backwards' });
      fade.startTime = queue;
      queue += pace;
      if (unit.localName !== 'a-word') return;
      // Une fois lu, un mot redevient du texte comme un autre.
      fade.onfinish = () => {
        const parent = unit.parentNode;
        unit.replaceWith(...unit.childNodes);
        parent?.normalize();
      };
    });
  };

  // --- Suivre AERO

  const places = new Map();
  let shown = null;
  let was = [];
  let follow = false;
  let height = 0;
  const end = () => document.documentElement.scrollHeight - innerHeight;
  const last = () => main.querySelector('.turn:last-child');
  // Qui a rejoint la fin de lui-même y reste ; qui remonte est laissé tranquille.
  addEventListener(
    'scroll',
    () => {
      follow = scrollY >= height && (follow || end() - scrollY < 32) && last()?.getBoundingClientRect().top < 0;
      height = scrollY;
    },
    { passive: true },
  );

  const show = (state) => {
    const now = JSON.parse(state);
    const calm = now.still || still.matches;
    // Une conversation vide n'a pas de nom : sa première question la continue.
    const known = shown === now.talk || (!shown && now.begins);
    const other = shown != null && !known;
    if (other) places.set(shown, scrollY);
    shown = now.talk;
    if (document.documentElement.lang !== now.lang) document.documentElement.lang = now.lang;
    if (document.title !== now.title) document.title = now.title;
    if (was.tiles !== now.tiles) tint.replaceSync(now.tiles);

    const [turns, turn] = [main.querySelectorAll('.turn').length, last()];
    const said = turn?.querySelector('.step')?.textContent;
    const had = turn?.querySelector('.prose')?.textContent.length ?? 0;
    const low = follow && turn?.getBoundingClientRect().top < 0;
    const held = main.contains(document.activeElement);
    const seat = main.querySelector('.hello') && dock.getBoundingClientRect().top;

    const born = [];
    if (other) main.replaceChildren();
    now.parts.forEach((html, i) => {
      if (!other && html === was[i]) return;
      const [old, next] = [main.children[i], parse(html)];
      if (!old) {
        main.append(next);
        born.push(next);
      } else if (old.localName === next.localName) morph(old, next, born);
      else {
        old.replaceWith(next);
        born.push(next);
      }
    });
    while (main.children.length > now.parts.length) main.lastElementChild.remove();
    if (was.dock !== now.dock) morph(dock, parse(now.dock), []);
    was = Object.assign(now.parts, { tiles: now.tiles, dock: now.dock });

    // Le lien suivi a pu disparaître avec sa réponse : le clavier reste à la conversation.
    if (held && document.activeElement === document.body) field.focus({ preventScroll: true });

    const latest = last();
    const step = latest?.querySelector('.step');
    if (told.textContent !== (step?.textContent ?? '')) told.textContent = step?.textContent ?? '';
    const asked = known && main.querySelectorAll('.turn').length > turns;
    if (other || (!known && !answers)) {
      const place = places.get(shown);
      if (place == null && latest) latest.scrollIntoView();
      else scrollTo(0, place ?? 0);
      return;
    }
    if (asked) latest.scrollIntoView({ behavior: calm ? 'auto' : 'smooth' });
    else if (low) scrollTo({ top: end(), behavior: calm ? 'auto' : 'smooth' });
    if (calm || !known) return;

    for (const el of born) {
      if (el.closest('.prose, .top')) continue;
      [...(el.matches('.turn, .found') ? el.children : [el])].forEach(rise);
    }
    if (step && !asked && step.textContent !== said) step.animate({ opacity: [0, 1] }, 420);
    const prose = latest?.querySelector('.prose');
    if (prose) reveal(prose, asked ? 0 : had);
    // Le champ de l'accueil descend à sa place sous la conversation.
    const drop = seat && !main.querySelector('.hello') && seat - dock.getBoundingClientRect().top;
    if (drop)
      dock.animate(
        { translate: [`-50% ${drop}px`, '-50% 0'] },
        { duration: 640, easing: 'cubic-bezier(0.3, 0.7, 0, 1)' },
      );
  };
  window.talk = show;

  // --- Le champ

  // Un long brouillon l'agrandit : la fin de la réponse reste au-dessus.
  new ResizeObserver(() => main.style.setProperty('--dock', `${dock.offsetHeight}px`)).observe(dock);

  field.addEventListener('keydown', (event) => {
    // 229 : une méthode de saisie compose encore, Entrée valide son mot.
    if (event.key !== 'Enter' || event.shiftKey || event.isComposing || event.keyCode === 229) return;
    event.preventDefault();
    if (!event.repeat) dock.requestSubmit();
  });
  dock.addEventListener('submit', (event) => {
    if (!field.value.trim()) return event.preventDefault();
    // Le formulaire est lu après cet appel.
    setTimeout(() => {
      field.value = '';
      field.focus({ preventScroll: true });
    });
  });
  dock.addEventListener('click', ({ target }) => {
    if (target.closest('.stop')) field.focus({ preventScroll: true });
  });
  // Dans le panneau, AERO reçoit Échap lui-même.
  if (answers)
    addEventListener('keydown', (event) => {
      if (event.key === 'Escape' && !event.isComposing && main.querySelector('[data-busy]'))
        dock.querySelector('.stop').click();
    });
}
