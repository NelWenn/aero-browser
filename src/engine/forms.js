// Repère les formulaires de connexion d'une page web et prévient AERO (`engine::forms`).
//
// Exécuté avant tout script de la page, dans son monde : elle peut le tromper, mais ne peut parler
// que pour elle-même. AERO vérifie de son côté l'adresse du document, et ne remplit rien sans un
// clic dans son propre menu.
((send) => {
  'use strict';
  // Un jeu, une scène 3D, un dessin : décharger la page les perdrait, et rien ne les remettrait où
  // ils en étaient. Chaque cadre le dit pour lui, même celui d'un autre site.
  const drawn = (root) =>
    [...root.querySelectorAll('*')].some((e) =>
      e.shadowRoot ? drawn(e.shadowRoot) : e.localName === 'canvas' && e.clientWidth * e.clientHeight > 60000,
    );
  addEventListener('visibilitychange', () => document.hidden && drawn(document) && send('draft'), true);
  // Un document isolé par son site n'en a pas l'identité, malgré son adresse.
  if (self.origin !== location.origin) return;
  const visible = (e) => !e.disabled && e.getClientRects().length > 0;
  const inputs = (root) => [...root.querySelectorAll('input')].filter(visible);
  const hint = (e) => (e.getAttribute('autocomplete') || '').toLowerCase();
  const secret = (e) => e.type === 'password' && !/one-time|cc-/.test(hint(e));
  const plain = (e) => /^(text|email|tel)$/.test(e.type);
  const root = (e) => e.form || e.getRootNode();

  // Champ du nom d'utilisateur : celui qui précède le mot de passe ou, seul, celui qui le dit.
  const user = (all) => {
    const at = all.findIndex(secret);
    const before = (at < 0 ? all : all.slice(0, at)).filter(plain);
    const said = before.findLast((e) => /username|email/.test(hint(e)));
    const looks = (e) => /user|login|email|identif|account/i.test(e.name + e.id + e.type);
    return said || (at < 0 ? before.find(looks) : before.at(-1));
  };

  let open = false;
  const leave = () => {
    if (open) send('left');
    open = false;
  };
  const report = (e) => {
    if (!(e instanceof HTMLInputElement) || !visible(e)) return false;
    const all = inputs(root(e));
    if (!secret(e) && e !== user(all)) return false;
    const fresh = secret(e) && (/new-password/.test(hint(e)) || all.filter(secret).length > 1);
    const box = e.getBoundingClientRect();
    const px = (v) => Math.round(v * devicePixelRatio);
    const at = self === top ? [box.x, box.y, box.width, box.height].map(px) : [];
    send('field', fresh, ...at);
    return (open = true);
  };
  const sent = (from) => {
    const all = inputs(from);
    const name = user(all)?.value || '';
    const full = all.filter((e) => secret(e) && e.value);
    if (!full.length) {
      if (name) send('user', name);
      return;
    }
    // Changement de mot de passe : le nouveau est celui qui est tapé deux fois, ou qui le dit.
    const twice = full.find((e, i) => full.some((other, j) => j > i && other.value === e.value));
    const fresh = twice || full.find((e) => /new-password/.test(hint(e)));
    send('sent', name, (fresh || full[0]).value, !!fresh || self !== top);
    // Sans changer de page, la connexion a réussi quand plus rien ne demande le mot de passe.
    let tries = 20;
    const timer = setInterval(() => {
      const asking = inputs(document).some(secret);
      if (!asking) send('settled', false);
      if (!asking || !--tries) clearInterval(timer);
    }, 500);
  };
  addEventListener('load', () => self === top && send('settled', inputs(document).some(secret)));

  const on = (type, run) =>
    addEventListener(type, (event) => event.isTrusted && run(event, event.composedPath()[0]), {
      capture: true,
      passive: true,
    });
  on('click', (event, target) => {
    if (report(target)) return;
    leave();
    const button = target instanceof Element && target.closest('button,input[type=submit],[role=button]');
    if (button) sent(button.form || button.getRootNode());
  });
  on('keydown', (event, target) => {
    if (event.key === 'ArrowDown' && !open) report(target);
    if (event.key === 'Enter' && !open && target instanceof HTMLInputElement) sent(root(target));
  });
  on('submit', (event, target) => sent(target));
  for (const type of ['input', 'focusout', 'scroll', 'wheel']) on(type, leave);

  // Texte commencé, que décharger la page perdrait. Une recherche n'en est pas un, ni le champ
  // seul d'un filtre. ponytail: au-delà de 5 000 signes, un éditeur de page est un document, que
  // son site enregistre ou défend lui-même (`beforeunload`).
  const drafts = new Set();
  on('beforeinput', (event, target) => {
    if (!(target instanceof HTMLElement) || /combobox|searchbox/.test(target.role)) return;
    if (target.isContentEditable || target.type === 'textarea' || plain(target)) drafts.add(target);
  });
  on('visibilitychange', () => {
    if (!document.hidden) return;
    const text = (e) => (e.isContentEditable ? e.textContent : e.value).trim().length;
    for (const e of drafts) if (!e.isConnected) drafts.delete(e);
    const left = [...drafts].filter((e) => text(e) && !(e.isContentEditable && text(e) > 5000));
    const lone = left.length === 1 && plain(left[0]) && left[0].form?.method !== 'post';
    if (left.length && !lone) send('draft');
  });
})
