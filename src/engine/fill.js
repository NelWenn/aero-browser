(site, user, password, fresh) => {
  if (location.origin !== site || self.origin !== site) return;
  let at = document.activeElement;
  while (at?.shadowRoot?.activeElement) at = at.shadowRoot.activeElement;
  if (!(at instanceof HTMLInputElement)) return;
  const all = [...(at.form || at.getRootNode()).querySelectorAll('input')].filter(
    (e) => !e.disabled && !e.readOnly && e.getClientRects().length,
  );
  const hint = (e) => (e.getAttribute('autocomplete') || '').toLowerCase();
  const secrets = all.filter((e) => e.type === 'password' && !/one-time|cc-/.test(hint(e)));
  // Les bibliothèques d'interface remplacent `value` : l'accès d'origine les prévient.
  const { set } = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
  const write = (e, text) => {
    set.call(e, fresh && e.maxLength > 0 ? text.slice(0, e.maxLength) : text);
    for (const type of ['input', 'change']) e.dispatchEvent(new Event(type, { bubbles: true }));
  };
  if (fresh) {
    for (const e of secrets) if (!/current/.test(hint(e))) write(e, password);
    return;
  }
  const before = all.slice(0, secrets.length ? all.indexOf(secrets[0]) : all.length);
  const names = before.filter((e) => /^(text|email|tel)$/.test(e.type));
  const name =
    names.findLast((e) => /username|email/.test(hint(e))) || (names.includes(at) ? at : names.at(-1));
  if (name && user) write(name, user);
  const target = at.type === 'password' ? at : secrets[0];
  if (target) {
    write(target, password);
    target.focus();
  }
}
