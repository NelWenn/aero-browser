// Glissières, couleur libre, filtre et touches : ce qu'un lien ne sait pas faire. AERO intercepte
// l'adresse demandée, comme celle d'un lien (`actions`).
(() => {
  const filter = (field) => {
    const words = field.value.trim().toLowerCase();
    for (const row of document.querySelectorAll('[data-find]'))
      row.hidden = !row.dataset.find.toLowerCase().includes(words);
  };
  let timer = 0;
  let wanted = null;
  const send = () => {
    timer = 0;
    if (!wanted) return;
    location.href = wanted.dataset.do + encodeURIComponent(wanted.value);
    wanted = null;
    timer = setTimeout(send, 90);
  };
  const ask = (field) => {
    wanted = field;
    if (!timer) send();
  };
  addEventListener('input', ({ target }) => {
    if ('filter' in target.dataset) filter(target);
    if (!target.dataset.do) return;
    const shown = target.parentElement.querySelector('output');
    if (shown) shown.value = target.value + shown.dataset.unit;
    ask(target);
  });
  // La palette se ferme : la couleur est choisie, et `pages::patch` peut réécrire la page.
  addEventListener('change', ({ target }) => {
    if (target.type !== 'color') return;
    target.dataset.done = '';
    ask(target);
  });
  // Un lien annoncé comme bouton répond à Espace, et les flèches parcourent un choix exclusif.
  addEventListener('keydown', (event) => {
    if (event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) return;
    const link = event.target.closest?.('a[role]');
    const all = [...(link?.closest('[role=radiogroup]')?.querySelectorAll('[role=radio]') ?? [])];
    const way = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key];
    const next = event.key === ' ' ? link : way && all[(all.indexOf(link) + way + all.length) % all.length];
    if (!next) return;
    event.preventDefault();
    next.focus();
    next.click();
  });
})();
