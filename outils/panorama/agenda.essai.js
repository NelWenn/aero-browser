// Vérifie `src/pages/agenda.js` : à coller après lui dans la console de Chrome (Node n'a pas encore Temporal).
(() => {
  const E = (start, more) => ({ calendar: 0, title: 't', zone: '', end: '', lasts: '', rule: '', more: [], except: [], id: 'a', instead: '', start, ...more }),
    D = Temporal.PlainDate.from,
    P = 'Europe/Paris';
  const list = (events, a, b, zone = P) =>
    agenda([].concat(events), D(a), D(b), zone).map((e) => { const z = Temporal.Instant.fromEpochMilliseconds(e.at).toZonedDateTimeISO(zone); return e.whole ? `${z.toPlainDate()}` : `${z.toPlainDateTime()}`.slice(5, 16); }).join(' ');
  const bad = [];
  const is = (name, got, want) => got === want || bad.push(`${name}\n  attendu ${want}\n  obtenu  ${got}`);
  is('une fois', list(E('20261227T150000', { zone: P, end: '20261227T160000' }), '2026-12-27', '2026-12-27'), '12-27T15:00');
  is('autre fuseau', list(E('20261227T090000', { zone: 'America/New_York' }), '2026-12-27', '2026-12-27'), '12-27T15:00');
  is('UTC', list(E('20261227T233000Z'), '2026-12-28', '2026-12-28'), '12-28T00:30');
  is('journée', list(E('20261224', { end: '20261227' }), '2026-12-26', '2026-12-30'), '2026-12-24');
  is('journée finie', list(E('20261224', { end: '20261227' }), '2026-12-27', '2026-12-30'), '');
  is('déborde de minuit', list(E('20261226T230000', { zone: P, lasts: 'PT2H' }), '2026-12-27', '2026-12-27'), '12-26T23:00');
  is('hebdo, heure d’été', list(E('20260323T100000', { zone: P, rule: 'FREQ=WEEKLY' }), '2026-03-23', '2026-04-06'), '03-23T10:00 03-30T10:00 04-06T10:00');
  is('New York vu de Paris', list(E('20260302T090000', { zone: 'America/New_York', rule: 'FREQ=WEEKLY;BYDAY=MO' }), '2026-03-02', '2026-03-30'), '03-02T15:00 03-09T14:00 03-16T14:00 03-23T14:00 03-30T15:00');
  is('mardi et jeudi, une semaine sur deux', list(E('20261201T080000', { zone: P, rule: 'FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH' }), '2026-12-01', '2026-12-31'), '12-01T08:00 12-03T08:00 12-15T08:00 12-17T08:00 12-29T08:00 12-31T08:00');
  is('compte', list(E('20261201T080000', { zone: P, rule: 'FREQ=DAILY;COUNT=3' }), '2026-12-02', '2026-12-31'), '12-02T08:00 12-03T08:00');
  is('jusqu’à, compris', list(E('20261201T080000', { zone: P, rule: 'FREQ=DAILY;UNTIL=20261203T070000Z' }), '2026-12-01', '2026-12-31'), '12-01T08:00 12-02T08:00 12-03T08:00');
  is('deuxième mardi', list(E('20260113T080000', { zone: P, rule: 'FREQ=MONTHLY;BYDAY=2TU' }), '2026-11-01', '2026-12-31'), '11-10T08:00 12-08T08:00');
  is('dernier vendredi', list(E('20260130T080000', { zone: P, rule: 'FREQ=MONTHLY;BYDAY=-1FR' }), '2026-11-01', '2026-12-31'), '11-27T08:00 12-25T08:00');
  is('dernier jour ouvré', list(E('20260130T080000', { zone: P, rule: 'FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1' }), '2026-10-01', '2026-11-30'), '10-30T08:00 11-30T08:00');
  is('le 31', list(E('20260131', { rule: 'FREQ=MONTHLY' }), '2026-02-01', '2026-05-31'), '2026-03-31 2026-05-31');
  is('29 février', list(E('20240229', { rule: 'FREQ=YEARLY' }), '2025-01-01', '2028-12-31'), '2028-02-29');
  is('anniversaire ancien', list(E('19700606', { rule: 'FREQ=YEARLY' }), '2026-06-01', '2026-06-30'), '2026-06-06');
  is('premier dimanche d’avril', list(E('20200405', { rule: 'FREQ=YEARLY;BYMONTH=4;BYDAY=1SU' }), '2026-01-01', '2026-12-31'), '2026-04-05');
  is('écartée', list(E('20261201T080000', { zone: P, rule: 'FREQ=DAILY;COUNT=4', except: ['20261202T080000', '20261203'] }), '2026-12-01', '2026-12-31'), '12-01T08:00 12-04T08:00');
  is('déplacée', list([E('20261201T080000', { zone: P, rule: 'FREQ=DAILY;COUNT=3' }), E('20261202T170000', { zone: P, instead: '20261202T080000' })], '2026-12-01', '2026-12-31'), '12-01T08:00 12-02T17:00 12-03T08:00');
  is('déplacée, écrite dans un autre fuseau', list([E('20261201T080000', { zone: P, rule: 'FREQ=DAILY;COUNT=3' }), E('20261202T110000', { zone: 'America/New_York', instead: '20261202T080000' })], '2026-12-01', '2026-12-31'), '12-01T08:00 12-02T17:00 12-03T08:00');
  is('ajoutée', list(E('20261201T080000', { zone: P, more: ['20261209T080000'] }), '2026-12-01', '2026-12-31'), '12-01T08:00 12-09T08:00');
  is('ajoutée après la fin de la règle', list(E('20261201T080000', { zone: P, rule: 'FREQ=WEEKLY;UNTIL=20261209T000000Z', more: ['20261222T090000'] }), '2026-12-01', '2026-12-31'), '12-01T08:00 12-08T08:00 12-22T09:00');
  is('illisible', list([E('20261340'), E('20261201T080000', { zone: 'Europe/Foo' }), E('20261202T080000', { zone: P })], '2026-12-01', '2026-12-31'), '12-02T08:00');
  const births = Array.from({ length: 1500 }, (_, i) => E(`1970${`${1 + (i % 12)}`.padStart(2, '0')}10`, { id: `n${i}`, rule: 'FREQ=YEARLY' }));
  is('1 500 anniversaires', `${agenda(births, D('2026-12-01'), D('2026-12-31'), P).length}`, '125');
  // Écrit pour nuire : la page ne se fige pas, et l'agenda voisin reste entier.
  const evil = Array.from({ length: 600 }, (_, i) => ({ ...E('00010101T080000', { zone: P, id: `m${i}`, rule: 'FREQ=YEARLY;BYDAY=MO;COUNT=999999' }), calendar: 1 })), t0 = performance.now();
  is('agenda voisin d’un agenda hostile', list([...evil, E('20261201T080000', { zone: P, rule: 'FREQ=DAILY;COUNT=2' })], '2026-12-01', '2026-12-31'), '12-01T08:00 12-02T08:00');
  const held = Math.round(performance.now() - t0);
  // Des centaines de milliers de dates ajoutées et retirées.
  const dated = Array.from({ length: 400 }, (_, i) => `${2027 + (i % 60)}${`${1 + (i % 12)}`.padStart(2, '0')}${`${1 + (i % 28)}`.padStart(2, '0')}`), t1 = performance.now();
  const flood = Array.from({ length: 600 }, (_, i) => ({ ...E('20261201T080000', { zone: P, id: `d${i}`, except: dated, more: dated.map((d) => `${d}T090000`) }), calendar: 1 }));
  is('agenda voisin d’une pluie de dates', `${list([...flood, E('20261203T080000', { zone: P })], '2026-12-01', '2026-12-31').includes('12-03T08:00')}`, 'true');
  const rain = Math.round(performance.now() - t1);
  const many = Array.from({ length: 2000 }, (_, i) => E('20150105T080000', { zone: P, id: `${i}`, rule: 'FREQ=WEEKLY;BYDAY=MO,WE' })), t = performance.now();
  const n = agenda(many, D('2026-12-01'), D('2026-12-31'), P).length;
  return `${bad.length ? bad.join('\n') : 'tout est juste'} ; 2000 répétitions, ${n} fois : ${Math.round(performance.now() - t)} ms ; agenda hostile : ${held} ms ; pluie de dates : ${rain} ms`;
})();
