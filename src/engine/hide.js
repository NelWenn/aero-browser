// Cache, dans un document, ce que les listes disent publicitaire (`engine::guard`).
//
// `text` : un sélecteur CSS par ligne. `send` : présent la première fois, pour dire à AERO les noms
// que la page donne à ses éléments ; il répond avec les sélecteurs qui les concernent.
((text, send) => {
  'use strict';
  const sheet = new CSSStyleSheet();
  // Un seul sélecteur invalide fait refuser toute une règle : elle se coupe jusqu'à l'isoler.
  const add = (list) => {
    try {
      if (list.length) sheet.insertRule(`${list.join(',')}{display:none!important}`);
    } catch {
      const half = list.length >> 1;
      if (half) [list.slice(0, half), list.slice(half)].forEach(add);
    }
  };
  add(text.split('\n').filter(Boolean));
  // ponytail: une page qui remplace toute cette liste montre de nouveau des places vides.
  document.adoptedStyleSheets.push(sheet);
  if (!send) return;

  // Tout ce qui suit attend un temps mort : une page animée garde ses images entières. Seuls les
  // éléments ajoutés comptent, comme pour uBlock ; une classe qui change à chaque image, non.
  const seen = new Set();
  let fresh = [];
  let added = [];
  // Ce que contient le dernier élément ajouté, et où en est sa lecture.
  let inside = [];
  let at = 0;
  const note = (name) => {
    if (name.length > 200 || /\s/.test(name) || seen.has(name)) return;
    seen.add(name);
    fresh.push(name);
  };
  const look = (element) => {
    // Le champ d'un formulaire peut prendre la place d'une de ses propriétés.
    if (element.id && typeof element.id === 'string') note(`#${element.id}`);
    if (element.classList instanceof DOMTokenList) for (const name of element.classList) note(`.${name}`);
  };
  const left = () => at < inside.length || added.length > 0;
  const step = () => {
    if (at >= inside.length) {
      const node = added.pop();
      if (!node.isConnected) return;
      look(node);
      [inside, at] = [Element.prototype.querySelectorAll.call(node, '[class],[id]'), 0];
    }
    for (const end = Math.min(at + 50, inside.length); at < end; at++) look(inside[at]);
  };
  let due = false;
  const work = (idle) => {
    due = false;
    // Une page qui ne souffle jamais n'y perd que 2 ms par seconde.
    const until = performance.now() + (idle.didTimeout ? 2 : idle.timeRemaining() - 1);
    do step();
    while (left() && performance.now() < until);
    // AERO refuse un message trop long.
    while (fresh.length) send(fresh.splice(0, 400).join('\n'));
    if (seen.size > 20000) {
      // Une page peut inventer des noms sans fin : les premiers suffisent.
      watch.disconnect();
      [inside, added] = [[], []];
    } else if (left()) later();
  };
  const later = () => {
    if (!due) requestIdleCallback(work, { timeout: 1000 });
    due = true;
  };
  const watch = new MutationObserver((changes) => {
    for (const { addedNodes } of changes) {
      for (const node of addedNodes) if (node.nodeType === 1) added.push(node);
    }
    // Des éléments jetés sitôt créés, comme des particules : autant relire la page.
    if (added.length > 2000) added = [document.documentElement];
    if (added.length) later();
  });
  watch.observe(document, { subtree: true, childList: true });
  added.push(document.documentElement);
  later();
})
