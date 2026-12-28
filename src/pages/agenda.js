// Les événements des agendas, répétitions comprises. `pages::home` donne les valeurs du format iCalendar
// (RFC 5545) telles qu'elles sont écrites ; `app::calendar` a déjà écarté ce qui n'en est pas.
// Vérifié par `outils/panorama/agenda.essai.js`.
const agenda = (() => {
  const PURSE = 200_000; // moins d'une demi-seconde ; un anniversaire en prend une centaine
  const DAYS = ['MO', 'TU', 'WE', 'TH', 'FR', 'SA', 'SU'];
  // Une date, une heure sans fuseau, ou un instant (« Z »).
  const read = (raw) => {
    const m = /^(\d{4})(\d\d)(\d\d)(?:T(\d\d)(\d\d)(\d\d)(Z?))?$/.exec(raw);
    if (!m) throw new RangeError(raw);
    const day = `${m[1]}-${m[2]}-${m[3]}`;
    return m[4]
      ? { utc: !!m[7], at: Temporal.PlainDateTime.from(`${day}T${m[4]}:${m[5]}:${m[6] === '60' ? 59 : m[6]}`) }
      : { whole: true, at: Temporal.PlainDate.from(day) };
  };
  const zoned = ({ at, utc, whole }, zone, here) =>
    whole ? at.toZonedDateTime(here) : at.toZonedDateTime(utc ? 'UTC' : zone || here);

  // Les jours d'une période que garde la règle, dans l'ordre.
  const inside = (from, days, rule, start) => {
    const by = (key) => rule[key]?.split(','),
      months = by('BYMONTH')?.map(Number),
      dates = by('BYMONTHDAY')?.map(Number),
      week = by('BYDAY')?.map((d) => [parseInt(d) || 0, DAYS.indexOf(d.slice(-2)) + 1]);
    const { FREQ } = rule,
      wide = FREQ === 'YEARLY' && !months && week, // « le vingtième lundi » se compte alors dans l'année
      out = [];
    for (let i = 0; i < days; i++) {
      const d = from.add({ days: i });
      if (months && !months.includes(d.month)) continue;
      if (FREQ === 'YEARLY' && !months && !week && d.month !== start.month) continue;
      if (dates && !dates.some((n) => (n > 0 ? n === d.day : d.day === d.daysInMonth + 1 + n))) continue;
      const [rank, size] = wide ? [d.dayOfYear, d.daysInYear] : [d.day, d.daysInMonth],
        first = Math.ceil(rank / 7),
        last = -Math.ceil((size - rank + 1) / 7);
      if (week) {
        if (!week.some(([n, day]) => day === d.dayOfWeek && (!n || FREQ === 'WEEKLY' || n === first || n === last)))
          continue;
      } else if (FREQ === 'WEEKLY' && d.dayOfWeek !== start.dayOfWeek) continue;
      else if ((FREQ === 'MONTHLY' || FREQ === 'YEARLY') && !dates && d.day !== start.day) continue;
      out.push(d);
    }
    const picks = by('BYSETPOS')?.map(Number);
    return picks ? out.filter((_, i) => picks.includes(i + 1) || picks.includes(i - out.length)) : out;
  };
  // Les jours d'une répétition, du début jusqu'à `end` ; ce qui précède `near` peut être sauté.
  // `purse` : les jours qu'il reste à examiner pour cet agenda. Des milliers de longues répétitions,
  // écrites par maladresse ou par malice, figeraient la page.
  function* repeat(raw, start, near, end, purse) {
    const rule = Object.fromEntries(raw.split(';').map((part) => part.toUpperCase().split('='))),
      step = Math.max(1, parseInt(rule.INTERVAL) || 1),
      unit = { DAILY: 'days', WEEKLY: 'weeks', MONTHLY: 'months', YEARLY: 'years' }[rule.FREQ];
    // ponytail: BYWEEKNO, BYYEARDAY et les heures multiples n'existent dans aucun des trois grands agendas : la première fois seulement.
    if (!unit || rule.BYWEEKNO || rule.BYYEARDAY || rule.BYHOUR || rule.BYMINUTE) return yield start;
    const monday = Math.max(0, DAYS.indexOf(rule.WKST ?? 'MO')) + 1;
    // Chaque année le même mois : le reste de l'année ne sert à rien.
    const narrow = rule.BYMONTH ? +rule.BYMONTH === start.month : !rule.BYDAY;
    const origin =
      unit === 'weeks'
        ? start.subtract({ days: (start.dayOfWeek - monday + 7) % 7 })
        : unit === 'months'
          ? start.with({ day: 1 })
          : unit === 'years'
            ? start.with(narrow ? { day: 1 } : { month: 1, day: 1 })
            : start;
    let left = parseInt(rule.COUNT) || Infinity,
      i = 0;
    // Sans compte à tenir, on commence juste avant la période demandée.
    if (left === Infinity && Temporal.PlainDate.compare(near, origin) > 0)
      i = Math.max(0, Math.floor(origin.until(near, { largestUnit: unit })[unit] / step) - 1);
    for (; purse.days > 0; i++) {
      const from = origin.add({ [unit]: i * step });
      if (Temporal.PlainDate.compare(from, end) > 0) return;
      const span = { days: 1, weeks: 7, months: from.daysInMonth, years: narrow ? from.daysInMonth : from.daysInYear }[unit];
      purse.days -= span;
      for (const d of inside(from, span, rule, start)) {
        if (Temporal.PlainDate.compare(d, start) < 0) continue;
        if (--left < 0) return;
        yield d;
      }
    }
  }

  // Les événements qui touchent les jours de `first` à `last`, dans le fuseau d'ici : `at` et `end` en
  // millisecondes, `whole` s'ils prennent la journée. Un événement illisible est passé.
  return (events, first, last, here = Temporal.Now.timeZoneId()) => {
    const from = first.toZonedDateTime(here).epochMilliseconds,
      to = last.add({ days: 1 }).toZonedDateTime(here).epochMilliseconds,
      out = [],
      purses = {};
    // Une fois déplacée porte la date qu'elle avait, dans le fuseau de la série : la répétition l'oublie.
    const moved = {};
    for (const e of events) if (e.instead) (moved[`${e.calendar} ${e.id}`] ??= []).push(e.instead);
    for (const e of events)
      try {
        const start = read(e.start),
          zone = start.utc ? 'UTC' : e.zone || here,
          whole = !!start.whole,
          day = whole ? start.at : start.at.toPlainDate(),
          ms = (raw) => zoned(raw, zone, here).epochMilliseconds;
        const lasts = e.lasts && Temporal.Duration.from(e.lasts),
          end = e.end && read(e.end),
          days = whole ? Math.max(1, end ? day.until(end.at).days : lasts ? lasts.total({ unit: 'days', relativeTo: day }) : 1) : 0,
          long = whole ? 0 : end ? Math.max(0, ms(end) - ms(start)) : lasts ? lasts.total({ unit: 'milliseconds', relativeTo: day.toZonedDateTime(zone) }) : 0;
        const put = (at) => {
          const a = ms(at),
            b = whole ? at.at.add({ days: Math.ceil(days) }).toZonedDateTime(here).epochMilliseconds : a + long;
          if (a < to && (b > from || (a === b && a >= from)))
            out.push({ calendar: e.calendar, title: e.title, whole, at: a, end: b });
        };
        if (!e.rule && !e.more.length) {
          put(start);
          continue;
        }
        const purse = (purses[e.calendar] ??= { days: PURSE }),
          gone = [...e.except, ...((!e.instead && moved[`${e.calendar} ${e.id}`]) || [])];
        // Une date écrite coûte à lire autant que quelques jours d'une répétition.
        purse.days -= 4 * (gone.length + e.more.length);
        if (purse.days <= 0) continue;
        const skip = new Set(
            gone.flatMap((raw) => {
              const x = read(raw);
              // Une date seule écarte toute la journée.
              return x.whole && !whole ? [`${x.at}`] : [ms(x)];
            }),
          ),
          until = /UNTIL=([0-9TZ]+)/i.exec(e.rule)?.[1],
          limit = until ? read(until.toUpperCase()) : null,
          stop = limit ? (limit.whole ? limit.at.add({ days: 1 }).toZonedDateTime(zone).epochMilliseconds - 1 : ms(limit)) : Infinity,
          seen = new Set();
        const times = function* () {
          if (e.rule) {
            const near = first.subtract({ days: Math.ceil(days + long / 864e5) + 2 });
            for (const d of repeat(e.rule, day, near, last.add({ days: 2 }), purse)) {
              const at = whole ? { whole, at: d } : { ...start, at: d.toPlainDateTime(start.at.toPlainTime()) };
              if (ms(at) > stop) break; // la fin de la règle, pas celle des dates ajoutées à la main
              yield at;
            }
          } else yield start;
          for (const raw of e.more) yield read(raw);
        };
        for (const at of times()) {
          const a = ms(at);
          if (seen.has(a) || skip.has(a) || skip.has(`${whole ? at.at : at.at.toPlainDate()}`)) continue;
          seen.add(a);
          put(at);
        }
      } catch {}
    return out.sort((a, b) => b.whole - a.whole || a.at - b.at || a.end - b.end);
  };
})();
