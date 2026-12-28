// Page Nouvel onglet : un paysage plus large que l'écran, de la mer aux hauts plateaux, à l'heure qu'il est
// dehors. Chaque dossier de sites y a son endroit, et la caméra voyage de l'un à l'autre.
//
// `SCENE` (home.glsl) met en couleur cinq plans peints d'avance par `outils/panorama`. Au repos, le paysage se
// peint par tranches, en avance ; l'écran, lui, est composé à chacune de ses images. En voyage, plus rien ne
// se calcule : des images déjà éclairées glissent l'une devant l'autre (« Le voyage »). Les données
// viennent de `pages::home` : dans `#data` à l'ouverture, puis par `home.update`. Rien de
// l'historique n'arrive ici : seulement des sites, leur nom et leur icône.
(() => {
  const root = document.documentElement,
    main = document.querySelector('main'),
    canvas = document.querySelector('.view');
  const calm = matchMedia('(prefers-reduced-motion: reduce)');
  let data = JSON.parse(document.getElementById('data').textContent);
  const still = () => data.still || calm.matches; // une image fixe : ni vent, ni voyage

  const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
  const mix = (a, b, t) => a + (b - a) * t;
  const blend = (p, q, t) => p.map((x, i) => mix(x, q[i], t));
  const smooth = (t) => {
    t = clamp(t);
    return t * t * (3 - 2 * t);
  };
  const make = (html) => {
    const t = document.createElement('template');
    t.innerHTML = html.trim();
    return t.content.firstElementChild;
  };
  const esc = (s) =>
    String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
  const say = (en, ...values) => values.reduce((s, v) => s.replace('{}', () => v), data.words[en] ?? en);
  // Lucide 1.94.0 (ISC), comme `ui::icons`.
  const ICONS = {
    pencil:
      '<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/>',
    folder:
      '<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>',
    house:
      '<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"/><path d="M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
    x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
    plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
    back: '<path d="m15 18-6-6 6-6"/>', // chevron-left
    next: '<path d="m9 18 6-6-6-6"/>', // chevron-right
    'eye-off':
      '<path d="M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49"/><path d="M14.084 14.158a3 3 0 0 1-4.242-4.242"/><path d="M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143"/><path d="m2 2 20 20"/>',
  };
  const icon = (name, size = 16, stroke = 1.75) =>
    `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${stroke}" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name]}</svg>`;
  // Un site qu'on vient d'ajouter n'a pas encore sa vraie pastille : AERO la renvoie aussitôt.
  const site = (url) =>
    data.sites[url] ?? {
      name: host(url),
      tile: `<span class="tile" aria-hidden="true">${esc(host(url)[0]?.toUpperCase() ?? '')}</span>`,
    };
  const host = (url) => {
    try {
      return new URL(url).hostname.replace(/^www\./, '');
    } catch {
      return url;
    }
  };

  // ------------------------------------------------------------------------ Dire à AERO

  // Une demande à la fois, dans l'ordre (`actions`). D'un même réglage, seul le dernier état compte. Par une
  // requête, pas par un lien : Chromium prépare toute une page pour un lien, et l'image s'arrête.
  const queue = [],
    LATEST = ['home', 'sky', 'theme', 'accent', 'city', 'city-find'];
  let sending = false,
    answering = 0,
    late = null;
  const send = (action, value = '') => {
    if (!['sky', 'type', 'city-find', 'search'].includes(action)) late = null; // elle ne sait rien de ce changement ; AERO va répondre
    const old = queue.findIndex(([a]) => a === action);
    if (action === 'type') {
      // Ce qu'on tape passe devant, d'un bloc : la barre, ouverte par la première lettre, reçoit la suite.
      if (old >= 0) queue[old][1] += value;
      else queue.unshift([action, value]);
    } else {
      if (old >= 0 && LATEST.includes(action)) queue.splice(old, 1);
      queue.push([action, value]);
    }
    if (!sending) flush();
  };
  const flush = () => {
    const next = queue.shift();
    sending = !!next;
    clearTimeout(answering);
    answering = 0;
    if (next) {
      const ask = new XMLHttpRequest();
      ask.open('GET', `?do=${next[0]}&key=${data.key}&v=${encodeURIComponent(next[1])}`);
      ask.onloadend = flush;
      ask.send();
      return;
    }
    // Reçue n'est pas faite : AERO répondra encore à celles d'avant, et la page irait en arrière.
    answering = setTimeout(() => {
      answering = 0;
      take();
    }, 90);
  };

  // ------------------------------------------------------------------------ Le paysage

  // Toutes ses longueurs sont en hauteurs de page : il ne change pas quand la fenêtre s'élargit.
  // `outils/panorama/peindre.mjs` a peint les plans avec les mêmes nombres.
  const JOURNEY = 5.2,
    HORIZON = 0.55, // là où il est peint
    SHOWN = 0.5, // là où il est montré
    WIDE = 2.4;
  // Un lieu (`lands/*.js`) et ses cinq plans : ce qui les fait défiler, leur image et son cadre.
  const survey = (key) => {
    const own = LANDS[key] ? key : 'coast',
      realm = LANDS[own];
    return {
      key: own,
      realm,
      planes: realm.layers.map(([z, low, high, dots], i) => {
        const f = 6 / z,
          long = JOURNEY * f + WIDE + 0.2;
        return { names: ['plan', 'jour'].map((kind) => `${own}-${kind}-${i}`), f, wide: Math.round(long * dots), dots, box: [-WIDE / 2 - 0.1, low, long, high - low] };
      }),
    };
  };
  let country = survey(data.land); // celui qu'on voit

  // Les tons du jour, selon la hauteur du soleil en degrés. `sky` : de l'horizon vers le haut. Au lever et
  // au coucher, la même hauteur n'a pas la même couleur : `soir` dit ce qui change alors.
  const HOURS = [
    { at: -18, sky: '33456F 22335F 121F45 070E26', sun: 'A9BEF0', bright: 0.3, shade: '2C3D78', dim: 0.66, air: '2B3B68', sea: '081630', shoal: '174562', glow: '7E95CF', foam: '8FB4DC', ground: '07142A' },
    { at: -9, sky: '8E95BC 5A6EA6 2C4684 14285C', sun: 'B4BCE6', bright: 0.4, shade: '465A96', dim: 0.78, air: '5C6C98', sea: '142E54', shoal: '2C6482', glow: 'E2A79C', foam: 'A4B8E0', ground: '12233E',
      soir: { sky: 'BC9092 66709E 2C4580 14275A', air: '666E94', shade: '465890', glow: 'F2A67E' } },
    { at: -3.5, sky: 'F7C8A4 D2B4B0 7E95BE 3C62A0', sun: 'F2BCA4', bright: 0.85, shade: '7888AE', dim: 0.86, air: 'CDB2AA', sea: '2F5880', shoal: '5C9CAC', glow: 'FFD8B4', foam: 'E4D6E4', ground: '1E3C56',
      soir: { sky: 'FFB074 DE9F88 7C86A8 355290', sun: 'F6AE88', air: 'C69C8C', shade: '62729E', sea: '3C4C80', shoal: '6C84AC', glow: 'FFC084', ground: '2C3454' } },
    { at: 1, sky: 'FFD09E F6CAAE A8B8D4 4E82C4', sun: 'FFC890', bright: 2.2, shade: '8798BE', dim: 0.86, air: 'F0D2B8', sea: '3F7C9E', shoal: '7CC4C4', glow: 'FFEBCB', foam: 'FFF6F0', ground: '23536E',
      soir: { sky: 'FFC07C F4B486 9DA4BA 4A6CA6', sun: 'FFB474', bright: 2.5, shade: '7486AE', air: 'E8B48C', sea: '4C6A9C', shoal: '8CA0B8', glow: 'FFD09C', ground: '3C4868' } },
    { at: 9, sky: 'FFDDB4 F1D2BC 98B9E4 477FCB', sun: 'FFE2B8', bright: 2.5, shade: '90A2D0', dim: 0.88, air: 'EED6C6', sea: '30809F', shoal: '78CCC6', glow: 'FFF4DC', foam: 'FFFFFF', ground: '33586A',
      soir: { sky: 'FFDCA2 F6D4AC A8BCD6 4879BC', sun: 'FFD798', shade: '8EA0C4', air: 'EED0A8', glow: 'FFEBC4', sea: '40809F' } },
    { at: 22, sky: 'EFEAE0 C4DCEE 74ADE6 3474CC', sun: 'FFF0DA', bright: 2.75, shade: '8EA8D8', dim: 0.9, air: 'D6E2EC', sea: '2F82AC', shoal: '74CFCC', glow: 'FFFCF4', foam: 'FFFFFF', ground: '3E6470' },
    { at: 45, sky: 'DCECF7 A8CFF0 5798E2 2566C6', sun: 'FFF7EC', bright: 2.85, shade: '82A8E4', dim: 0.92, air: 'C2DAF0', sea: '247CB0', shoal: '6ED2D2', glow: 'FFFFFF', foam: 'FFFFFF', ground: '3E6878' },
  ];
  const COLS = 128,
    ROWS = 64,
    HEIGHTS = [0, 0.1, 0.27, 0.6];

  const toLinear = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  const toSrgb = (x) => 255 * clamp(x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055);
  const linear = (hex) => [1, 3, 5].map((i) => toLinear(parseInt(hex.slice(i, i + 2), 16) / 255));
  const lab = ([r, g, b]) => {
    const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b),
      m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b),
      s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    return [
      0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
      1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
      0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
    ];
  };
  const unlab = ([L, a, b]) => {
    const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3,
      m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3,
      s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
    return [
      4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
      -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
      -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
    ].map((x) => Math.max(0, x));
  };
  // Courbe douce qui passe par des couleurs posées à des abscisses.
  const curve = (xs, cs, x) => {
    let i = 0;
    while (i < xs.length - 2 && x > xs[i + 1]) i++;
    const slope = (j) =>
      j <= 0 || j >= xs.length - 1
        ? cs[j].map(() => 0)
        : cs[j].map((_, k) => (cs[j + 1][k] - cs[j - 1][k]) / (xs[j + 1] - xs[j - 1]));
    const w = xs[i + 1] - xs[i],
      t = clamp((x - xs[i]) / w),
      a = slope(i),
      b = slope(i + 1),
      t2 = t * t,
      t3 = t2 * t;
    return cs[i].map(
      (v, k) =>
        (2 * t3 - 3 * t2 + 1) * v +
        (t3 - 2 * t2 + t) * w * a[k] +
        (3 * t2 - 2 * t3) * cs[i + 1][k] +
        (t3 - t2) * w * b[k],
    );
  };
  // ------------------------------------------------------------------------ L'heure qu'il est dehors

  const RAD = Math.PI / 180,
    { sin, cos, tan, asin, acos, atan2 } = Math;
  // Où l'on est, à peu près, sans rien demander à personne : le fuseau de l'ordinateur. La ville de la
  // météo, si on en a choisi une, est plus juste. Ailleurs : 45° nord, et la longitude du décalage.
  const ZONES = {
    'Europe/Paris': [47, 2.5], 'Europe/Brussels': [50.8, 4.4], 'Europe/Zurich': [46.8, 8], 'Europe/Luxembourg': [49.6, 6.1], 'Europe/London': [52, -1], 'Europe/Dublin': [53.3, -6.3], 'Europe/Madrid': [40.4, -3.7], 'Europe/Lisbon': [38.7, -9.1], 'Europe/Rome': [42, 12.5], 'Europe/Berlin': [51, 10], 'Europe/Amsterdam': [52.2, 5.3], 'Europe/Stockholm': [59.3, 18], 'Europe/Oslo': [60, 10.7], 'Europe/Helsinki': [60.2, 25], 'Europe/Athens': [38, 23.7],
    'America/New_York': [40.7, -76], 'America/Toronto': [44, -77], 'America/Chicago': [39, -90], 'America/Denver': [39.7, -105], 'America/Los_Angeles': [36, -120], 'America/Montreal': [45.5, -73.6], 'America/Vancouver': [49.3, -123], 'America/Mexico_City': [19.4, -99], 'America/Sao_Paulo': [-23, -46.6], 'America/Argentina/Buenos_Aires': [-34.6, -58.4], 'America/Guadeloupe': [16.2, -61.5], 'America/Martinique': [14.6, -61], 'America/Cayenne': [4.9, -52.3],
    'Africa/Casablanca': [33, -7], 'Africa/Algiers': [36, 3], 'Africa/Tunis': [35, 10], 'Africa/Dakar': [14.7, -17], 'Africa/Abidjan': [6, -4], 'Africa/Johannesburg': [-27, 27], 'Asia/Dubai': [25, 55], 'Asia/Kolkata': [22, 78], 'Asia/Shanghai': [31, 115], 'Asia/Tokyo': [35.7, 139.7], 'Asia/Seoul': [37, 127], 'Asia/Singapore': [1.3, 103.8],
    'Australia/Sydney': [-33.9, 151], 'Australia/Melbourne': [-37.8, 145], 'Pacific/Auckland': [-38, 175.5], 'Pacific/Noumea': [-22, 166], 'Indian/Reunion': [-21, 55.5], 'Pacific/Tahiti': [-17.6, -149.5],
    // Les noms que donne Chromium, et le reste du sud, où les saisons sont à l'envers.
    'America/Buenos_Aires': [-34.6, -58.4], 'Asia/Calcutta': [22, 78], 'America/Santiago': [-33.4, -70.7], 'America/Lima': [-12, -77], 'America/Bogota': [4.6, -74], 'America/Guayaquil': [-2.2, -79.9], 'America/Caracas': [10.5, -66.9], 'America/Montevideo': [-34.9, -56.2], 'America/Asuncion': [-25.3, -57.6], 'America/La_Paz': [-16.5, -68.1], 'America/Bahia': [-13, -38.5], 'America/Fortaleza': [-3.7, -38.5], 'America/Manaus': [-3.1, -60], 'America/Cuiaba': [-15.6, -56.1],
    'Australia/Brisbane': [-27.5, 153], 'Australia/Perth': [-32, 115.9], 'Australia/Adelaide': [-34.9, 138.6], 'Australia/Hobart': [-42.9, 147.3], 'Australia/Darwin': [-12.5, 130.8], 'Pacific/Fiji': [-17.8, 178], 'Pacific/Port_Moresby': [-9.4, 147.2], 'Pacific/Honolulu': [21.3, -157.9],
    'Asia/Jakarta': [-6.2, 106.8], 'Asia/Bangkok': [13.8, 100.5], 'Asia/Saigon': [10.8, 106.7], 'Asia/Ho_Chi_Minh': [10.8, 106.7], 'Asia/Manila': [14.6, 121], 'Asia/Kuala_Lumpur': [3.1, 101.7], 'Asia/Hong_Kong': [22.3, 114.2],
    'Africa/Nairobi': [-1.3, 36.8], 'Africa/Lagos': [6.5, 3.4], 'Africa/Kinshasa': [-4.3, 15.3], 'Africa/Luanda': [-8.8, 13.2], 'Africa/Harare': [-17.8, 31], 'Africa/Maputo': [-26, 32.6], 'Africa/Windhoek': [-22.6, 17.1], 'Indian/Mauritius': [-20.2, 57.5], 'Indian/Antananarivo': [-18.9, 47.5],
  };
  const where = () => {
    if (data.city) return [data.city.lat, data.city.lon];
    return ZONES[Intl.DateTimeFormat().resolvedOptions().timeZone] ?? [45, -new Date().getTimezoneOffset() / 4];
  };
  // Hauteur au-dessus de l'horizon, en degrés, et avancée dans la journée (`late`) : -1 au lever, 0 au plus
  // haut, 1 au coucher. `q` est le côté du ciel, qui s'inverse au sud de l'équateur. `deep` monte à 1 au cœur de
  // la nuit, où `late` passe d'un coup du soir au matin : rien de visible ne doit alors en dépendre. Formules courtes de l'Astronomical Almanac, justes à un demi-degré près.
  const course_ = (lon, lat, tilt, days, [north, east]) => {
    const dec = asin(sin(lat) * cos(tilt) + cos(lat) * sin(tilt) * sin(lon)),
      right = atan2(sin(lon) * cos(tilt) - tan(lat) * sin(tilt), cos(lon)),
      turn = ((280.46062 + 360.98564737 * days + east) * RAD - right) % (2 * Math.PI),
      h = turn > Math.PI ? turn - 2 * Math.PI : turn < -Math.PI ? turn + 2 * Math.PI : turn,
      n = north * RAD,
      set = acos(clamp(-tan(n) * tan(dec), -0.97, 0.97));
    return { el: asin(sin(n) * sin(dec) + cos(n) * cos(dec) * cos(h)) / RAD, q: (h / set) * (north < 0 ? -1 : 1), late: h / set, deep: smooth((Math.abs(h) / Math.PI - 0.94) / 0.06) };
  };
  const heavens = (time, place) => {
    const d = time / 864e5 - 10957.5,
      tilt = 23.439 * RAD,
      g = (357.529 + 0.98560028 * d) * RAD,
      sun = (280.459 + 0.98564736 * d + 1.915 * sin(g) + 0.02 * sin(2 * g)) * RAD,
      moon = (218.316 + 13.176396 * d + 6.289 * sin((134.963 + 13.064993 * d) * RAD)) * RAD,
      wax = (((moon - sun) % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI);
    return {
      ...course_(sun, 0, tilt, d, place),
      moon: { ...course_(moon, 5.128 * sin((93.272 + 13.22935 * d) * RAD) * RAD, tilt, d, place), wax },
    };
  };
  // Le ciel d'un endroit du voyage. Le paysage suit l'heure ; un peu plus tôt sur la mer, un peu plus tard
  // sur les hauteurs. S'il suit plutôt l'apparence, le voyage fait passer la journée, ou reste la nuit.
  const FULL = { el: 32, q: -0.62, wax: Math.PI };
  const moment = (u) => {
    if (data.sky !== 'theme') return { ...outside, el: outside.el - clamp(outside.late * 5, -1, 1) * (1 - outside.deep) * (u - 0.4) * 1.6 };
    if (data.dark) return { el: -18, q: 1.5, late: 1.5, moon: FULL };
    const x = clamp(u) * 5,
      i = Math.min(4, Math.floor(x)),
      els = [1.5, 7, 12, 24, 40, 1.5],
      q = x < 4 ? -0.86 + x * 0.18 : mix(-0.14, 0.9, x - 4);
    return { el: mix(els[i], els[i + 1], x - i), q, late: q, moon: { ...FULL, el: -20 } };
  };
  // Le temps qu'il fait, d'après le code de la météo (WMO 4677) : nuages, pluie, neige, brouillard.
  const RAIN = { 51: 0.3, 53: 0.45, 55: 0.6, 56: 0.4, 57: 0.6, 61: 0.45, 63: 0.7, 65: 1, 66: 0.5, 67: 0.9, 80: 0.5, 81: 0.75, 82: 1, 95: 0.9, 96: 1, 99: 1 },
    SNOW = { 71: 0.4, 73: 0.7, 75: 1, 77: 0.4, 85: 0.5, 86: 1 },
    OVERCAST = { 0: 0, 1: 0.12, 2: 0.4, 3: 0.9, 45: 0.7, 48: 0.7 };
  const abroad = () => (data.sky === 'theme' || data.weather?.failed ? null : data.weather); // le temps que montre le paysage
  const outlook = () => {
    const w = abroad(),
      code = w?.code,
      rain = RAIN[code] ?? 0,
      snow = SNOW[code] ?? 0,
      storm = +(code >= 95);
    // Sans pluie, la vraie part de ciel couvert ; les nuages les plus hauts laissent encore passer le jour.
    const cover = rain || snow ? 0.92 : code <= 3 && w.cover != null ? 0.9 * (w.cover / 100) ** 1.3 : (OVERCAST[code] ?? 0.08);
    return { cover, rain, snow, fog: +(code === 45 || code === 48), storm, murk: storm || rain * 0.4 };
  };
  // Force du vent, de 0 à 1 : le réglage de la page, que le vent réel module. Et son sens : on regarde le
  // sud, l'est est donc à gauche ; au sud de l'équateur, c'est l'inverse.
  const breeze = () => (data.wind / 100) * (abroad() ? 2 * mix(0.3, 1, clamp(data.weather.wind / 45)) : 1);
  const heading = () => {
    const x = Math.sin((abroad()?.from ?? 270) * RAD) * (where()[0] < 0 ? -1 : 1);
    return (x < 0 ? -1 : 1) * Math.max(0.3, Math.abs(x));
  };
  let outside = heavens(Date.now(), where());
  const darkness = (el) => smooth((-3 - el) / 9);
  // D'où vient la lumière : du matin (à gauche), d'en haut, du soir (à droite).
  const from = ({ el, q }) => {
    const high = Math.max(smooth((el - 10) / 32), smooth((0.55 - Math.abs(q)) / 0.45) * smooth((el - 4) / 10)),
      left = smooth((0.5 - q) / 1);
    return [(1 - high) * left, high, (1 - high) * (1 - left)];
  };
  // Ce que la lune éclaire : rien si elle est couchée ou nouvelle.
  const moonlight = ({ el, wax }) => smooth((el + 1) / 9) * (0.5 - 0.5 * cos(wax));

  const read = (list) => list.split(' ').map((hex) => lab(linear(`#${hex}`))),
    TINTS = ['sun', 'shade', 'air', 'sea', 'shoal', 'glow', 'foam', 'ground'];
  // Les tons du matin et ceux du soir, avec ce que le lieu y change (`hours`, par hauteur du soleil).
  const days = {};
  const hours = () =>
    (days[country.key] ??= [false, true].map((late) =>
      HOURS.map((h) => {
        const own = country.realm.hours?.[h.at],
          t = late ? { ...h, ...h.soir, ...own, ...own?.soir } : { ...h, ...own };
        return { at: h.at, sky: read(t.sky), dim: [t.dim], bright: [t.bright], ...Object.fromEntries(TINTS.map((k) => [k, read(t[k])[0]])) };
      }),
    ));
  const ATS = HOURS.map((h) => h.at);
  // Le tableau des tons : une colonne par endroit du voyage, une rangée par usage (`home.glsl`).
  const palette = () => {
    const out = new Float32Array(COLS * ROWS * 4),
      [dawns, dusks] = hours(),
      stuff = country.realm.matter,
      matter = stuff && read(stuff.map(([, hex]) => hex).join(' ')),
      part = data.colour.blue ? 0.1 : 0.4,
      { cover, murk, fog } = outlook(),
      gloom = smooth((cover - 0.3) / 0.6);
    for (let i = 0; i < COLS; i++) {
      const u = i / (COLS - 1),
        m = moment(u),
        night = darkness(m.el),
        el = clamp(m.el, -18, 45),
        // Le matin et le soir se rejoignent en milieu de journée comme en pleine nuit.
        late = mix(smooth((m.late + 0.35) / 0.7), 0.5, Math.max(smooth((-9 - m.el) / 3), m.deep ?? 0)),
        pick = (k) => blend(curve(ATS, dawns.map((h) => h[k]), el), curve(ATS, dusks.map((h) => h[k]), el), late),
        air = lab(linear(night > 0.5 ? data.colour.wing : data.colour.flap)),
        pull = mix(0.8, 0.55, night);
      // L'air prend la couleur choisie ; la clarté reste celle de l'heure.
      const tinted = (c, k) => [c[0], mix(c[1], air[1] * pull, part * k), mix(c[2], air[2] * pull, part * k)];
      const lay = (row, c, force = 1) => {
        const v = unlab(c),
          n = (row * COLS + i) * 4;
        for (let j = 0; j < 3; j++) out[n + j] = v[j] * force;
        out[n + 3] = 1;
      };
      const twice = (row, c, force) => [row, row + 1].forEach((r) => lay(r, c, force));
      const heights = [0, 1, 2, 3].map((j) =>
        tinted(blend(curve(ATS, dawns.map((h) => h.sky[j]), el), curve(ATS, dusks.map((h) => h.sky[j]), el), late), 1),
      ).map(([l, a, b]) => [l * (1 - 0.1 * gloom - 0.2 * murk), a * (1 - 0.72 * gloom), b * (1 - 0.72 * gloom)]);
      for (let r = 0; r < 32; r++) lay(r, curve(HEIGHTS, heights, 0.62 * (r / 31) ** (1 / 0.62)));
      const full = moonlight(m.moon);
      twice(40, tinted(pick('sun'), 0.35), pick('bright')[0] * mix(1, 0.55 + 2.1 * full, night) * (1 - 0.7 * gloom) * (1 - 0.5 * murk));
      twice(42, tinted(pick('shade'), 0.6), pick('dim')[0] * mix(1, 0.72 + 0.34 * full, night) * (1 - 0.32 * murk));
      const [l, a, b] = tinted(pick('air'), 1); // le brouillard est gris perle
      twice(44, [l, a * (1 - 0.8 * fog), b * (1 - 0.8 * fog)], 1 - 0.42 * murk);
      for (const [row, key, k] of [[46, 'sea', 0.7], [48, 'shoal', 0.5], [50, 'ground', 0.5], [54, 'glow', 0.45], [58, 'foam', 0.2]])
        twice(row, tinted(pick(key), k), 1 - (key === 'glow' ? 0.15 : 0.42) * murk);
      if (matter) twice(52, curve(stuff.map(([x]) => x), matter, u));
      // La lumière qui reste après le coucher vient d'en haut, puis de la lune.
      const day = from(m),
        after = blend([0.12, 0.8, 0.08], from(m.moon), full),
        ways = blend(blend(day, after, smooth((-1 - m.el) / 7)), [0.2, 0.62, 0.18], gloom * 0.85);
      for (const row of [60, 61]) out.set([...ways, 1], (row * COLS + i) * 4);
    }
    return out;
  };

  // ------------------------------------------------------------------------ Mouvement

  const spring = (x = 0) => ({ x, v: 0, to: x });
  // Ressort sans rebond, exact quel que soit le pas.
  const advance = (s, f, dt) => {
    const w = 2 * Math.PI * f,
      d = s.x - s.to,
      e = Math.exp(-w * dt),
      t = (s.v + w * d) * dt;
    s.v = (s.v - w * t) * e;
    s.x = s.to + (d + t) * e;
  };
  const settled = (s, e = 1e-4) => Math.abs(s.x - s.to) < e && Math.abs(s.v) < e * 8;
  // `cam` : où l'on est, de 0 à 1 ; `back` : la caméra recule et montre tout ; `rise` : elle prend de
  // la hauteur en voyageant ; `mist` : la brume se lève derrière la recherche ; `open` : un panneau se déplie ; `gust` : une bourrasque ;
  // `dive` : elle plonge vers le site qu'on ouvre ; `land` : à l'ouverture, elle finit sa course sous
  // les yeux ; `px`, `py` : le regard suit le pointeur.
  const s = {
    cam: spring(),
    back: spring(),
    tone: spring(1),
    px: spring(),
    py: spring(),
    mist: spring(),
    open: spring(),
    gust: spring(),
    dive: spring(),
    rise: spring(),
    land: spring(),
    ask: spring(), // ce que la barre de commande ajoute au champ, en px
  };
  const PACE = {
    cam: 1.06,
    rise: 1.5,
    back: 0.85,
    tone: 0.7,
    px: 0.8,
    py: 0.8,
    mist: 1.2,
    open: 2.1,
    gust: 0.6,
    dive: 1.6,
    land: 0.85,
    ask: 2.2,
  };

  let W = 1,
    H = 1,
    large = 1.5,
    fit = 1; // page en px, sa largeur en hauteurs ; `fit` : ce qu'un écran très large recadre
  let far = 0.36; // horizon quand la caméra a reculé, depuis le haut
  // Ce que chaque plan montre, de près comme de loin : son abscisse au centre et sa largeur vue.
  const swayed = (t) => 0.012 * Math.sin(t * 0.19) + 0.007 * Math.sin(t * 0.11 + 1) - s.px.x * 0.02;
  const framing = (cam, back, t = 0) => {
    const sway = swayed(t),
      dive = s.dive.x * (1 - back),
      z = (1 - 0.09 * dive) * fit ** (1 - back);
    const layer = (f) => {
      const full = (JOURNEY * f + (f === 1 ? 1.25 : Math.min(large, WIDE))) / large,
        k = full ** back,
        m = full === 1 ? back : (k - 1) / (full - 1);
      return [mix((cam * JOURNEY + sway) * f, (JOURNEY * f) / 2, m), k * z * (1 - 0.1 * dive * f)];
    };
    return {
      cam,
      views: [...country.planes.map((l) => layer(l.f)), layer(0.06)], // le ciel est loin : il bouge à peine
      hz: mix(SHOWN - s.py.x * 0.006, 1 - far, smooth(back)),
      zoom: z * 2.5 ** back,
    };
  };

  // Où sont les astres dans l'image, en hauteurs de page depuis l'horizon, et ce que fait le ciel. Le soleil
  // sort du cadre en milieu de journée.
  const lights = (u) => {
    const m = moment(u),
      reach = Math.min(large * 0.44, 0.94),
      { el, q } = m,
      { cover, rain, snow, fog } = outlook(),
      dark = darkness(el),
      { moon } = m,
      up = 1 - moon.q ** 2,
      near = 1 - (m.deep ?? 0); // au soleil de minuit, il s'efface le temps de changer de côté
    return {
      sun: [
        0.156 + q * reach,
        1.35 * tan(el * RAD) + 0.3 * Math.max(0, 1 - (q / 0.5) ** 2) * smooth(el / 6),
        smooth((el + 10) / 10) * mix(1, 0.34, smooth((el - 5) / 25)) * (1 - 0.6 * cover) * near,
        smooth((el + 1.5) / 2) * near,
      ],
      moon: [
        0.156 + moon.q * reach,
        up > 0 ? 0.46 * up ** 0.45 : -0.2,
        // Aucune lune en plein jour.
        moonlight(moon) * mix(0.14, 1, dark) * (1 - smooth((el - 2) / 8)) * (1 - 0.6 * cover) * (1 - smooth((cover - 0.3) / 0.55)),
        moon.wax,
      ],
      sky: [cover, rain, snow, fog],
      white: [snow && mix(0.75, 1.1, snow)],
      dark: [dark],
    };
  };

  // ------------------------------------------------------------------------ La carte graphique

  // Transparente, pour qu'un plan se peigne à part ; le paysage, lui, est toujours opaque.
  const gl = canvas.getContext('webgl2', {
    antialias: false,
    depth: false,
    powerPreference: 'high-performance',
  });
  // Les images des nuanceurs, chacune à sa place, la même pour tous.
  const UNITS = 'p0 p1 p2 p3 p4 j0 j1 j2 j3 j4 noise clouds tones night own digits soft from to'.split(' '),
    [NOISE, CLOUDS, TONES, NIGHT, OWN, DIGITS, SOFT, FROM, TO] = [10, 11, 12, 13, 14, 15, 16, 17, 18];
  const SMALL = [150, 100]; // le même paysage en petit, où se lit la couleur des textes, et que floute le verre
  let scene = null,
    ratio = 1;
  let tone = palette(),
    toneFrom = tone,
    toneTo = tone,
    lightFrom = null,
    lightNow = null;
  // Le temps du vent ; le chemin des nuages ; le temps de ce qui tombe, en vraies secondes ; la neige posée sur
  // le verre ; l'éclair : quand, et où.
  let wind = 0,
    drift = 0,
    falls = 40,
    pile = 0.5,
    bolt = { at: -1e6, x: 0, next: 0 };
  let faceInk = null,
    glassTint = [0.97, 0.98, 1, 0.6],
    glassTo = glassTint;
  // Les plaques de verre : la recherche, deux widgets, le panneau ouvert, le bouton du bas.
  const panes = Array.from({ length: 5 }, () => ({ at: [0, 0, 0, 0], round: 0, on: 0 }));
  const zones = { foot: [0.4, 0.2], face: [0, 0, 0, 0], split: 0.8 }; // où sont les textes : voiles et lecture
  const CLEAR = [0, 0, 0, 0];

  const pause = (ms) => new Promise((done) => setTimeout(done, ms));
  const load = (name) =>
    new Promise((done, fail) => {
      const ask = new XMLHttpRequest();
      ask.open('GET', `/${name}.avif`);
      ask.responseType = 'blob';
      ask.onload = () =>
        ask.status === 200 ? done(ask.response) : fail(new Error(`${name} : ${ask.status}`));
      ask.onerror = () => fail(new Error(name));
      ask.send();
    });
  const files = {};
  // Des mesures, pas des couleurs : aucun profil, aucune multiplication par la transparence.
  const RAW = { imageOrientation: 'flipY', premultiplyAlpha: 'none', colorSpaceConversion: 'none' };
  const image = async (name, resizeWidth) =>
    createImageBitmap(
      await (files[name] ??= load(name)),
      resizeWidth ? { ...RAW, resizeWidth, resizeQuality: 'high' } : RAW,
    );
  const texture = (repeat) => {
    const t = gl.createTexture(),
      edge = repeat ? gl.REPEAT : gl.CLAMP_TO_EDGE;
    gl.bindTexture(gl.TEXTURE_2D, t);
    for (const [k, v] of [
      [gl.TEXTURE_MIN_FILTER, gl.LINEAR],
      [gl.TEXTURE_MAG_FILTER, gl.LINEAR],
      [gl.TEXTURE_WRAP_S, edge],
      [gl.TEXTURE_WRAP_T, edge],
    ])
      gl.texParameteri(gl.TEXTURE_2D, k, v);
    return t;
  };
  const fill = (t, bitmap, small, [inner, outer] = [gl.RGBA8, gl.RGBA]) => {
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texImage2D(gl.TEXTURE_2D, 0, inner, outer, gl.UNSIGNED_BYTE, bitmap);
    bitmap.close();
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, small ? gl.LINEAR_MIPMAP_LINEAR : gl.LINEAR);
    if (small) gl.generateMipmap(gl.TEXTURE_2D);
  };
  // Rien à ménager : la page s'ouvre, et n'a encore rien montré. Sinon, les images arrivent par bandes, même dans
  // la page d'avance : elle partage la carte graphique avec celle qu'on regarde.
  const rush = () => !scene && !parked && !document.hidden;
  // Une bande par image de l'écran : sans pause, elles feraient la queue, et la page qu'on regarde derrière elles.
  const breathe = () => (document.hidden ? pause(30) : new Promise(requestAnimationFrame));
  // La même, par bandes. D'un coup, elle retiendrait l'écran cent millisecondes, et Chromium la
  // réduirait sur le fil de la page : une bande à chaque image, puis la carte la réduit et la retourne. Rien si
  // `stale` dit que ce n'est plus la peine. Sans `wide`, elle garde sa taille.
  const drip = async (name, wide, [inner, outer] = [gl.RGBA8, gl.RGBA], stale) => {
    const { imageOrientation, ...asIs } = RAW,
      bitmap = await createImageBitmap(await (files[name] ??= load(name)), asIs),
      { width, height } = bitmap,
      blank = (w, h) => {
        const t = texture();
        gl.texImage2D(gl.TEXTURE_2D, 0, inner, w, h, 0, outer, gl.UNSIGNED_BYTE, null);
        return t;
      },
      draft = blank(width, height),
      rows = Math.max(8, Math.floor(180_000 / width));
    wide ??= width;
    for (let y = 0; y < height && !stale(); y += rows) {
      gl.bindTexture(gl.TEXTURE_2D, draft);
      gl.pixelStorei(gl.UNPACK_SKIP_ROWS, y);
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, y, width, Math.min(rows, height - y), outer, gl.UNSIGNED_BYTE, bitmap);
      gl.pixelStorei(gl.UNPACK_SKIP_ROWS, 0);
      gl.flush();
      await breathe();
    }
    bitmap.close();
    let t = null;
    if (!stale()) {
      const level = Math.max(0, Math.floor(Math.log2(width / wide))),
        tall = Math.round((height * wide) / width),
        ends = [gl.READ_FRAMEBUFFER, gl.DRAW_FRAMEBUFFER].map((end) => [end, gl.createFramebuffer()]);
      gl.bindTexture(gl.TEXTURE_2D, draft);
      if (level) gl.generateMipmap(gl.TEXTURE_2D);
      t = blank(wide, tall);
      ends.forEach(([end, frame], i) => {
        gl.bindFramebuffer(end, frame);
        gl.framebufferTexture2D(end, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, i ? t : draft, i ? 0 : level);
      });
      gl.blitFramebuffer(0, 0, width >> level, height >> level, 0, tall, wide, 0, gl.COLOR_BUFFER_BIT, gl.LINEAR);
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      for (const [, frame] of ends) gl.deleteFramebuffer(frame);
    }
    gl.deleteTexture(draft);
    return t;
  };
  const pour = (t, values) => {
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, COLS, ROWS, 0, gl.RGBA, gl.FLOAT, values);
  };
  const [COMMON, LAND, SCAPE, PANE, FALL, FALL_INK] = SCENE.split(/^\/{4}.*$/m),
    WHOLE = 'void main() { gl_Position = vec4(vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4. - 1., 0, 1); }';
  const PUT = {
    [gl?.FLOAT]: 'uniform1fv',
    [gl?.INT]: 'uniform1iv',
    [gl?.FLOAT_VEC2]: 'uniform2fv',
    [gl?.FLOAT_VEC3]: 'uniform3fv',
    [gl?.FLOAT_VEC4]: 'uniform4fv',
  };
  // Un nuanceur prêt à servir : `use` le choisit et lui donne ses valeurs, sans celles qu'il ignore.
  const compile = async (vertex, fragment) => {
    const program = gl.createProgram(),
      later = gl.getExtension('KHR_parallel_shader_compile');
    for (const [kind, code] of [
      [gl.VERTEX_SHADER, vertex],
      [gl.FRAGMENT_SHADER, fragment],
    ]) {
      const shader = gl.createShader(kind);
      gl.shaderSource(shader, COMMON + code);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    // Plus d'une seconde la première fois : la page n'attend pas, Windows garde ensuite le résultat.
    while (later && !gl.isContextLost() && !gl.getProgramParameter(program, later.COMPLETION_STATUS_KHR))
      await pause(16);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS))
      throw new Error(
        gl.getProgramInfoLog(program) + gl.getAttachedShaders(program).map((x) => gl.getShaderInfoLog(x)),
      );
    gl.useProgram(program);
    const set = {};
    for (let i = 0; i < gl.getProgramParameter(program, gl.ACTIVE_UNIFORMS); i++) {
      const { name, type } = gl.getActiveUniform(program, i),
        at = gl.getUniformLocation(program, name),
        id = name.replace('[0]', '');
      if (type === gl.SAMPLER_2D) gl.uniform1i(at, UNITS.indexOf(id.slice(2)));
      else set[id] = (v) => gl[PUT[type]](at, typeof v === 'number' ? [v] : v);
    }
    return (values) => {
      gl.useProgram(program);
      for (const name in values) set[name]?.(values[name]);
    };
  };

  // Les plans à la finesse de cette fenêtre : plus grands, ils coûteraient de la mémoire pour rien. La
  // page préparée d'avance les garde à moitié fins, soit un quart de la mémoire, et s'affine une fois vue.
  const layers = async (next) => {
    const wanted = (canvas.height / fit) * (parked || (!scene && document.hidden) ? 0.5 : 1);
    if (!next || Math.abs(wanted / next.density - 1) < 0.12) return;
    next.density = wanted;
    const most = gl.getParameter(gl.MAX_TEXTURE_SIZE),
      shown = next === scene,
      quick = rush(),
      moves = () => !parked && !document.hidden && !(settled(s.cam) && settled(s.land, 4e-4) && settled(s.back) && settled(s.open, 1e-3));
    const lay = async (l, i, name, other) => {
      const full = Math.round(l.wide * (other ? 0.7 : 1)),
        wide = Math.round(Math.min(full, (l.wide * wanted * (other ? 0.7 : 1)) / l.dots, most)),
        at = i + 5 * other,
        // Une matière et deux lumières ; ou une vraie couleur et quatre lumières.
        kind = next.country.realm.matter ? (other ? [gl.RG8, gl.RG] : undefined) : other ? undefined : [gl.SRGB8_ALPHA8, gl.RGBA],
        stale = () => next.density !== wanted || next.lost,
        small = () => (!other && i > 2) || editing; // l'eau reflète les deux derniers, flous
      if (!quick && full <= most) {
        if (shown)
          do await pause(60);
          while (!stale() && (brewing || moves())); // un lieu qui va laisser sa place ne s'affine pas
        const t = stale() ? null : await drip(name, wide, kind, stale);
        if (!t) return;
        gl.deleteTexture(next.maps[at]);
        next.maps[at] = t;
        next.fine[at] = false;
        if (small()) refine([at], next);
        return;
      }
      const bitmap = await image(name, wide < full && wide);
      if (stale()) return bitmap.close();
      fill(next.maps[at], bitmap, small(), kind);
      next.fine[at] = small();
    };
    const all = next.country.planes.flatMap((l, i) => l.names.map((name, other) => [l, i, name, other]));
    if (quick) return Promise.all(all.map((one) => lay(...one)));
    // Sinon un plan à la fois, et quand rien ne bouge s'il est déjà à l'écran. Posés ensemble, ils figeraient l'image.
    for (const one of all) await lay(...one);
  };
  const refine = (which = [...Array(10).keys()], one = scene) =>
    which.forEach((i) => {
      if (!one || one.fine[i]) return;
      gl.bindTexture(gl.TEXTURE_2D, one.maps[i]);
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      one.fine[i] = true;
    });

  // Quittée depuis une minute, la page rend les 60 Mo du paysage, qui revient avec elle en un fondu.
  const REST = 60_000;
  const lose = gl?.getExtension('WEBGL_lose_context');
  let shed = false,
    leaving = 0;
  const release = () => {
    if (!scene || !lose) return;
    shed = true;
    lose.loseContext();
  };
  const regain = () => {
    if (!shed || !gl.isContextLost()) return;
    shed = false;
    lose.restoreContext();
  };

  let brewing = null, // le paysage qui se prépare, derrière celui qu'on voit s'il y en a un
    turning = 0; // depuis quand l'un se fond dans l'autre
  gl?.canvas.addEventListener('webglcontextlost', (e) => {
    e.preventDefault();
    for (const one of [scene, brewing]) if (one) one.lost = true;
    scene = brewing = null;
    turning = 0;
    lay();
    plain();
    root.classList.remove('seen');
    if (shed && !document.hidden) regain();
    marks();
    wake();
  });
  const unload = (maps) => maps.forEach((map) => map && gl.deleteTexture(map));
  const start = async () => {
    if (!gl || gl.isContextLost()) return;
    if (brewing) brewing.lost = true;
    brewing = null;
    if (scene?.country.key === data.land) return; // on est revenu à celui qu'on a sous les yeux
    const old = scene,
      // D'un lieu à l'autre restent le ciel, la vitre, ce qui tombe, et l'image qu'on a sous les yeux.
      ours = (_, i) => i < 10 || i === NIGHT || i === OWN,
      next = {
        shots: [0, 1, 2].map(() => ({ frame: gl.createFramebuffer(), wide: 0, tall: 0, part: [1, 1] })),
        ...old,
        country: survey(data.land),
        maps: UNITS.map((unit, i) => (old && !ours(unit, i) ? old.maps[i] : texture(i === NOISE || i === CLOUDS || i === OWN))),
        tones: old?.tones ?? texture(),
        fine: Array(10).fill(false),
        density: 0, // la finesse de ses images
        lost: false,
      },
      { key, realm, planes } = next.country,
      pose = async (i, name, small) => {
        if (rush()) {
          const bitmap = await image(name);
          return next.lost || fill(next.maps[i], bitmap, small);
        }
        const t = await drip(name, undefined, undefined, () => next.lost);
        if (!t) return;
        gl.deleteTexture(next.maps[i]);
        next.maps[i] = t;
        if (!small) return;
        gl.bindTexture(gl.TEXTURE_2D, t);
        for (const side of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, side, gl.REPEAT);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
        gl.generateMipmap(gl.TEXTURE_2D);
      };
    brewing = next;
    if (!old) {
      country = next.country;
      retune();
    }
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    const ink = await Promise.all([
      compile(WHOLE, LAND + realm.shader + SCAPE),
      old?.pane ?? compile(WHOLE, PANE),
      old?.fall ?? compile(FALL, FALL_INK),
      layers(next),
      ...(old ? [] : ['bruit', 'nuages'].map((name, i) => pose(NOISE + i, name, true))),
      realm.nook && pose(NIGHT, `${key}-nuit`),
      realm.own && pose(OWN, `${key}-own`, true),
    ]).catch((error) => {
      if (next.lost) return;
      next.lost = true;
      brewing = null;
      unload(next.maps.filter(ours));
      throw error;
    });
    if (next.lost) return unload(next.maps.filter(ours));
    [next.land, next.pane, next.fall] = ink;
    brewing = null;
    // Le ciel a pu changer en attendant. Un voyage en cours finit chez l'ancien, avec ses tons.
    if (old) {
      strip();
      country = next.country;
      retune();
    }
    pour(next.maps[TONES], tone);
    pour(next.tones, toneTo);
    next.land({ u_box: planes.flatMap((l) => l.box), u_nook: (realm.nook ?? Array(5).fill(CLEAR)).flat() });
    if (editing) refine(undefined, next); // la caméra a reculé pendant qu'il se préparait
    if (old) return replace(old, next);
    // Deux petits paysages : celui que floute le verre, et celui où se lisent les couleurs d'ailleurs.
    [next.frame, next.probe] = [next.maps[SOFT], texture()].map((map) => {
      const frame = gl.createFramebuffer();
      gl.bindTexture(gl.TEXTURE_2D, map);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, ...SMALL, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
      gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, map, 0);
      return frame;
    });
    scene = next;
    alone = true;
    band = cost = 0;
    timing = looking = null;
    lay();
    timer = gl.getExtension('EXT_disjoint_timer_query_webgl2'); // à redemander à chaque contexte
    engrave();
    layers(next).then(() => turning || draw()); // la fenêtre a pu changer de taille entre-temps
    approach();
    marks();
    if (parked) readAll();
    draw();
    tellSky();
    root.classList.add('seen');
    wake();
  };

  // Le lieu choisi ailleurs, s'il n'est pas déjà là ou en chemin.
  let moving = 0;
  const catchUp = () => {
    clearTimeout(moving);
    if ((brewing?.country ?? country).key !== data.land) start().catch(give);
  };

  // Un autre lieu, au même endroit du voyage : il se peint d'un coup, puis paraît à travers l'ancien.
  const replace = (old, next) => {
    scene = next;
    old.lost = true;
    unload(old.maps.filter((map) => !next.maps.includes(map)));
    for (const name in files) if (!/^(bruit|nuages)$/.test(name) && !name.startsWith(`${next.country.key}-`)) delete files[name];
    marks();
    if (!parked && scene.shots[1].map) {
      scene.shots.unshift(...scene.shots.splice(1, 1));
      const one = shot(1);
      land(one.frame, [one.wide, one.tall], scenery(framing(s.cam.x, s.back.x, wind), s.back.x));
      one.part = [1, 1];
      band = 0;
      alone = false;
      turning = performance.now();
      veilFrom = veil;
      mixed = 0;
    }
    layers(next).then(() => turning || draw()); // la fenêtre a pu changer de taille entre-temps
    lay();
    tellSky();
    if (parked) {
      readAll();
      draw();
    }
    wake();
  };

  // Ce qui est allumé en ville : la rue dès le crépuscule, les fenêtres du soir jusque vers minuit et au petit
  // matin, celles des couche-tard. Si le ciel suit l'apparence, c'est toujours le soir.
  const lamps = (u) => {
    const { el } = moment(u),
      d = new Date(),
      h = data.sky === 'theme' ? 20 : d.getHours() + d.getMinutes() / 60,
      night = h < 12 ? h : h - 24; // de -12 à 12, minuit au milieu
    return [smooth((2 - el) / 7), smooth((5 - el) / 7) * Math.max(1 - smooth((night + 1.6) / 2.2), 0.8 * smooth((night - 5.4) / 1.4)), smooth((4 - el) / 7) * mix(1, 0.35, smooth((night - 1.5) / 2) * (1 - smooth((night - 5) / 1.5)))];
  };
  const season = () => {
    const d = new Date();
    return (d - new Date(d.getFullYear(), 0)) / 31_622_400_000;
  };
  // Tout ce que le paysage montre à cet instant. `aim` : là où il va, pour y lire une couleur.
  // `aside` : ailleurs que sous les yeux.
  const scenery = (view, back, { aim = false, aside = aim, blur = 0 } = {}) => {
    const there = lights(view.cam),
      k = aim || !lightFrom ? 1 : clamp(s.tone.x),
      now = k < 1 ? Object.fromEntries(Object.entries(there).map(([key, v]) => [key, blend(lightFrom[key], v, k)])) : there;
    if (!aside) lightNow = now;
    // Derrière les chiffres, un astre ne laisse que sa lueur : son disque coupé en ferait des taches.
    const [fx, fy, fw, fh] = zones.face,
      [sx, sk] = view.views[country.planes.length],
      free = ([x, y]) => {
        const [px, py] = [(x - sx) / sk, view.hz + y / view.zoom];
        return smooth((Math.hypot(Math.max(fx - px, px - fx - fw, 0), Math.max(fy - py, py - fy - fh, 0)) - 0.004) / 0.03);
      };
    return {
      u_view: view.views.flat(),
      u_fine: scene.fine[0] ? Math.max(0, Math.log2(view.zoom * mix(1, 1.25, back))) : 0,
      u_large: large,
      u_hz: view.hz,
      u_zoom: view.zoom,
      u_time: aim ? 0 : wind,
      u_drift: aim ? 0 : drift,
      u_dark: now.dark,
      u_sun: now.sun,
      u_moon: now.moon,
      u_sky: now.sky,
      u_white: now.white,
      u_year: season(),
      u_free: [free(now.sun), free(now.moon)],
      u_mist: aim ? 0 : s.mist.x,
      u_rise: aim ? 0 : 0.085 * s.rise.x * (1 - back),
      u_blur: blur,
      u_back: back,
      u_wind: aim ? 0 : (0.25 + 0.75 * breeze()) * !still() + s.gust.x,
      u_foot: zones.foot,
      u_lamps: lamps(view.cam),
    };
  };
  const bind = (unit, map) => {
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, map);
  };
  // Le paysage, dans une toile à part ; ou seulement la tranche qui va de `a` à `b`.
  const land = (frame, [w, h], values, a = 0, b = 1) => {
    gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
    gl.viewport(0, 0, w, h);
    gl.scissor(0, Math.round(a * h), w, Math.round(b * h) - Math.round(a * h));
    gl.enable(gl.SCISSOR_TEST);
    scene.maps.slice(0, DIGITS).forEach((map, i) => bind(i, map));
    scene.land({ u_res: [w, h], u_at: [0, 0], u_only: -1, ...values });
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.disable(gl.SCISSOR_TEST);
    gl.activeTexture(gl.TEXTURE0);
  };
  // En petit, ce que floute le verre : déjà doux, et rien n'y tombe.
  const blurred = (values) => land(scene.frame, SMALL, { ...values, u_fine: 2.6, u_blur: 0, u_mist: 0 });
  // En petit aussi, dans les tons où l'on va, pour y lire une couleur.
  const sample = (view, back) => {
    const { maps, tones } = scene,
      shown = maps[TONES];
    maps[TONES] = tones;
    land(scene.probe, SMALL, scenery(view, back, { aim: true }));
    maps[TONES] = shown;
  };

  // --- Trois images du paysage : celle qu'on quitte, celle où l'on va, et la prochaine, qui se peint par
  // tranches. Aucune image de l'écran n'attend donc un paysage entier, et rien ne bouge par à-coups.
  let band = 0,
    bands = 4,
    ahead = null, // ce que montrera la prochaine
    alone = true, // rien à fondre : la dernière a été peinte d'un coup
    beat = 1 / 60, // durée d'une image de l'écran
    cost = 0, // ce que coûte un paysage entier à la carte graphique, en millisecondes ; 0 : on l'ignore
    quality = 1; // finesse en voyage : moins de points plutôt que des saccades
  let timer = null,
    timing = null,
    turn = 0;
  const timed = (share, paint, when = true) => {
    if (timing && gl.getQueryParameter(timing.query, gl.QUERY_RESULT_AVAILABLE)) {
      const spent = gl.getQueryParameter(timing.query, gl.QUERY_RESULT) / 1e6 / timing.share;
      if (spent > 0 && spent < 2000) cost = cost ? mix(cost, spent, 0.12) : spent;
      gl.deleteQuery(timing.query);
      timing = null;
      turn++;
    }
    if (!timer || timing || !when) return paint();
    timing = { query: gl.createQuery(), share };
    gl.beginQuery(timer.TIME_ELAPSED_EXT, timing.query);
    paint();
    gl.endQuery(timer.TIME_ELAPSED_EXT);
  };
  const shot = (i) => {
    const one = scene.shots[i],
      { width: w, height: h } = canvas;
    if (one.wide === w && one.tall === h) return one;
    Object.assign(one, { wide: w, tall: h, part: [1, 1] });
    if (one.map) gl.deleteTexture(one.map);
    one.map = texture();
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.bindFramebuffer(gl.FRAMEBUFFER, one.frame);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, one.map, 0);
    return one;
  };
  // D'un coup : la caméra bouge, ou rien n'est encore peint.
  const whole = (values, fast) => {
    if (!fast) quality = 1;
    else if (cost) quality = clamp(Math.round(20 * Math.sqrt((620 * beat) / cost)) / 20, 0.5, 1);
    const q = quality,
      one = shot(1),
      box = [one.wide, one.tall].map((x) => Math.round(x * q));
    if (panes.some((g) => g.on)) blurred(values);
    timed(q * q, () => land(one.frame, box, values));
    one.part = [box[0] / one.wide, box[1] / one.tall];
    band = 0;
    alone = true;
  };
  // Une tranche, à chaque image de l'écran. Rend où en est le fondu.
  const slice = (values) => {
    if (!band) {
      ahead = values();
      // Une quinzaine de paysages par seconde, moins si la carte graphique peine.
      bands = clamp(Math.ceil(Math.max(0.064 / beat - 0.2, cost / (350 * beat))), 2, 12);
      if (panes.some((g) => g.on)) blurred(ahead);
    }
    const one = shot(2);
    timed(1 / bands, () => land(one.frame, [one.wide, one.tall], ahead, band / bands, (band + 1) / bands), band === turn % bands);
    one.part = [1, 1];
    return ++band / bands;
  };
  // D'un lieu à l'autre : l'image attend, le flou du verre la rejoint du même pas.
  const melt = (values) => {
    const to = smooth((performance.now() - turning) / 900);
    gl.enable(gl.BLEND);
    gl.blendColor(0, 0, 0, (to - mixed) / Math.max(1 - mixed, 1e-3));
    gl.blendFunc(gl.CONSTANT_ALPHA, gl.ONE_MINUS_CONSTANT_ALPHA);
    blurred(values());
    gl.disable(gl.BLEND);
    if (to === 1) [turning, alone] = [0, true];
    return to;
  };
  // La vitre : le paysage, l'heure, le verre, puis ce qui tombe devant.
  const compose = (view, back, k) => {
    const { maps, shots } = scene,
      [from, to] = alone ? [shots[1], shots[1]] : shots,
      now = lightNow,
      [, rain, snow] = now.sky,
      gale = breeze(),
      since = (performance.now() - bolt.at) / 1000,
      flash = since < 0 || since > 2 ? 0 : 0.55 * Math.exp(-7 * since) + (since > 0.17 ? 0.38 * Math.exp(-5 * (since - 0.17)) : 0);
    const values = {
      u_res: [canvas.width, canvas.height],
      u_view: view.views.flat(),
      u_large: large,
      u_hz: view.hz,
      u_zoom: view.zoom,
      u_back: back,
      u_dark: now.dark,
      u_sun: now.sun,
      u_moon: now.moon,
      u_bare: smooth(bare),
      u_sky: [now.sky[0], rain * falling, snow * falling, now.sky[3]],
      u_foot: zones.foot,
      u_mix: alone ? 1 : k,
      u_part: [...from.part, ...to.part],
      u_low: veil.low,
      u_high: veil.high,
      u_shade: veil.shade,
      u_split: zones.split,
      u_face: zones.face,
      u_ink: [...(faceInk ?? CLEAR.slice(1)).map((x) => x / 255), 1 - smooth(back * 3)],
      u_glass: panes.flatMap((g) => g.at),
      u_pane: panes.flatMap((g) => [g.round, g.on * (1 - smooth(back * 3)), smooth(snow * 3) * pile, 0]),
      u_tint: glassTint,
      u_fall: [falls, heading() * (0.05 + 0.3 * gale + 0.02 * Math.sin(falls * 0.4)), flash, bolt.x],
      u_pan: view.views[0][0],
    };
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, canvas.width, canvas.height);
    [NOISE, TONES, DIGITS, SOFT].forEach((i) => bind(i, maps[i]));
    bind(FROM, from.map);
    bind(TO, to.map);
    scene.pane(values);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    // La première image, encore cachée, trace une goutte et un flocon : la carte graphique met un dixième de
    // seconde à s'y préparer, qui se verrait à la première averse.
    const first = !scene.warm;
    scene.warm = true;
    if (((rain || snow) && falling) || first) {
      gl.enable(gl.BLEND);
      gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      FALLING.forEach(([most, part], kind) => {
        const count = Math.ceil(most * Math.min(1, now.sky[part] * falling + 0.001) * Math.min(1.4, large / 1.5));
        if (!now.sky[part] && !first) return;
        scene.fall({ ...values, u_kind: kind, u_most: most * Math.min(1.4, large / 1.5) });
        gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, count);
      });
      gl.disable(gl.BLEND);
    }
    gl.activeTexture(gl.TEXTURE0);
  };
  // Combien, au plus fort : gouttes, éclaboussures, embruns sur le verre, flocons.
  const FALLING = [[1250, 1], [300, 1], [260, 1], [1000, 2]];
  let bare = 0; // le paysage s'est effacé devant ses images, de 0 à 1
  let falling = 1; // ce qui tombe se retire quand la page s'endort

  // ------------------------------------------------------------------------ L'encre des textes

  const light = (p) =>
    0.2126 * toLinear(p[0] / 255) + 0.7152 * toLinear(p[1] / 255) + 0.0722 * toLinear(p[2] / 255);
  const css = (p) => `rgb(${p.map(Math.round).join(' ')})`;
  const contrast = (a, b) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
  // L'heure et la date ont la même encre ; l'ombre qui les détache est plus forte sous la date, plus fine.
  const head = (date, clock) => {
    const both = ink([[date, 4.6], [clock, 3.1]], 0.7),
      only = (dots, goal) => ink([[dots, goal]], both.ink[0] === 255 ? 1 : -1);
    return { ...only(date, 4.6), shade: only(clock, 3.1) };
  };
  // Encre claire ou foncée, et le voile le plus léger qui la rend nette. Un voile sombre creuse les couleurs
  // du paysage, un voile clair les délave : à choisir, le premier. `favour` : ce qu'on lui passe encore.
  const ink = (texts, favour) => {
    const all = texts.flatMap(([p]) => p),
      mean = all.reduce((sum, p) => sum.map((x, i) => x + p[i] / all.length), [0, 0, 0]);
    const sorted = texts.map(([p, goal]) => [p.map((q) => [light(q), q]).sort((a, b) => a[0] - b[0]), goal]);
    const deep = (part, top) => {
      const c = mean.map((x) => x - part * Math.min(...mean)),
        k = Math.min(1, top / Math.max(1, ...c));
      return c.map((x) => x * k);
    };
    const [white, dark] = [
      { ink: [255, 255, 255], veil: deep(0.55, 64), rank: 0.97 },
      { ink: deep(0.7, 30), veil: blend(mean, [255, 255, 255], 0.9), rank: 0.03 },
    ].map((c) => {
      const l = light(c.ink);
      c.a = 0;
      while (
        c.a < 0.9 &&
        !sorted.every(
          ([p, goal]) =>
            contrast(l, light(blend(p[Math.floor(c.rank * (p.length - 1))][1], c.veil, c.a))) >= goal,
        )
      )
        c.a += 0.02;
      return c;
    });
    white.other = dark;
    dark.other = white;
    return white.a <= 1.4 * dark.a + favour ? white : dark;
  };

  // Lue dans l'image à chaque endroit et entre eux, puis suivie pendant le voyage.
  let notes = [],
    toRead = [],
    foot = null, // l'encre du bas, blanche ou non, et son lieu
    veil = { high: CLEAR, low: CLEAR, shade: CLEAR },
    veilFrom = veil;
  const box = (e) => {
    const r = e.getBoundingClientRect();
    return [r.left / W, r.top / H, r.right / W, r.bottom / H];
  };
  const note = (u, px) => {
    const [w, h] = SMALL;
    let at;
    if (scene) {
      if (!px) {
        px = new Uint8Array(w * h * 4);
        sample(framing(u, 0), 0);
        gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
      }
      at = (x, y) => {
        const i = 4 * ((h - 1 - y) * w + x);
        return [px[i], px[i + 1], px[i + 2]];
      };
    } else at = (_, y) => plainAt(u, y / h, false);
    const dots = ([x0, y0, x1, y1]) => {
      const out = [];
      for (let y = Math.floor(y0 * h); y <= Math.min(h - 1, y1 * h); y++)
        for (let x = Math.max(0, Math.floor(x0 * w)); x <= Math.min(w - 1, x1 * w); x++) out.push(at(x, y));
      return out;
    };
    return {
      u,
      feet: [0, w - 1].map((x) => at(x, h - 1)),
      field: scene && dots(zones.search),
      high: head(dots(zones.date), dots(zones.clock)),
      low: ink(
        [
          [dots(zones.names), 5],
          [dots(zones.labels), 5.2],
        ],
        0.1,
      ),
    };
  };
  // Tout de suite ici, puis ailleurs, un endroit par image.
  const marks = () => {
    const here = stops[now]?.at ?? 0;
    notes = [note(here)];
    toRead = stops
      .flatMap((d, i) => (i ? [0.25, 0.5, 0.75].map((k) => mix(stops[i - 1].at, d.at, k)) : []).concat(d.at))
      .filter((u) => u !== here)
      .sort((a, b) => Math.abs(b - here) - Math.abs(a - here));
    if (scene && !country.realm.matter && foot?.key !== country.key) readAll(); // rien n'est encore visible
    agree();
  };
  // Sur la côte, l'eau et le sable alternent : à chacun son encre. Ailleurs, la même d'un bout à l'autre du
  // voyage, celle qui demande le moins de voile en tout ; elle ne change plus pour un rien.
  const agree = () => {
    if (!scene || country.realm.matter) return;
    const known = foot?.key === country.key,
      pick = (n, white) => ((n.low.ink[0] === 255) === white ? n.low : n.low.other),
      cost = (white) => notes.reduce((sum, n) => sum + pick(n, white).a, 0) / notes.length;
    if (!toRead.length) foot = { key: country.key, white: cost(true) <= 1.4 * cost(false) + (known ? (foot.white ? 0.2 : -0.05) : 0.08) };
    else if (!known) return;
    for (const n of notes) n.low = pick(n, foot.white);
  };
  const readOne = (px) => {
    notes.push(note(toRead.pop(), px));
    notes.sort((a, b) => a.u - b.u);
    agree();
  };
  // Un endroit peint en petit, dont la carte graphique garde les couleurs jusqu'à ce qu'on les demande.
  const snap = (u) => {
    const buffer = gl.createBuffer();
    sample(framing(u, 0), 0);
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, buffer);
    gl.bufferData(gl.PIXEL_PACK_BUFFER, SMALL[0] * SMALL[1] * 4, gl.STREAM_READ);
    gl.readPixels(0, 0, ...SMALL, gl.RGBA, gl.UNSIGNED_BYTE, 0);
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, null);
    return buffer;
  };
  const develop = (buffer) => {
    const px = new Uint8Array(SMALL[0] * SMALL[1] * 4);
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, buffer);
    gl.getBufferSubData(gl.PIXEL_PACK_BUFFER, 0, px);
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, null);
    gl.deleteBuffer(buffer);
    return px;
  };
  // Tous demandés avant d'en lire un : on n'attend la carte qu'une fois.
  const readAll = () => {
    const asked = scene ? toRead.map(snap) : [];
    while (toRead.length) readOne(asked.length && develop(asked.pop()));
  };
  // Un endroit après l'autre, sans jamais attendre la carte graphique : elle répond une image ou deux plus tard.
  let looking = null;
  const readNext = () => {
    if (!scene) return readOne();
    if (!looking) {
      looking = { of: toRead, buffer: snap(toRead.at(-1)), sync: gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0) };
      gl.flush();
    } else if (gl.clientWaitSync(looking.sync, 0, 0) !== gl.TIMEOUT_EXPIRED) {
      const { of, buffer, sync } = looking,
        px = develop(buffer);
      looking = null;
      gl.deleteSync(sync);
      if (of === toRead) readOne(px); // sinon le ciel a changé entre-temps
    }
  };
  const inkAt = (u) => {
    let i = notes.findIndex((n) => n.u >= u - 1e-4);
    if (i < 0) i = notes.length - 1;
    const b = notes[i],
      a = notes[Math.max(0, i - 1)],
      k = a === b ? 1 : clamp((u - a.u) / (b.u - a.u)),
      close = k > 0.5 ? b : a;
    const mixed = (part) => [
      ...blend(a[part].veil, b[part].veil, k).map((x) => x / 255),
      mix(a[part].a, b[part].a, k) * (1 - s.back.x),
    ];
    const shade = [...blend(a.high.shade.veil, b.high.shade.veil, k).map((x) => x / 255), mix(a.high.shade.a, b.high.shade.a, k)];
    return { inks: [close.high.ink, close.low.ink], veil: { high: mixed('high'), low: mixed('low'), shade } };
  };
  const put = {},
    style = (name, value) => {
      if (put[name] !== value) root.style.setProperty(name, (put[name] = value));
    };

  // Une couleur du tableau, rangée et place non entières.
  const tint = (map, r, u) => {
    const x = clamp(u) * (COLS - 1),
      i = Math.min(COLS - 2, Math.floor(x)),
      j = Math.floor(r),
      at = (a, b) =>
        [0, 1, 2].map((k) => mix(map[(a * COLS + b) * 4 + k], map[(a * COLS + b + 1) * 4 + k], x - i));
    return blend(at(j, i), at(Math.min(ROWS - 1, j + 1), i), r - j);
  };
  const climb = (e) => 31 * clamp(e / 0.62) ** 0.62;
  // Sans carte graphique : le même ciel, uni de gauche à droite, au-dessus d'un sol.
  const plainAt = (u, y, back = editing) => {
    const line = back ? far : 1 - SHOWN;
    return (
      y < line
        ? tint(toneTo, climb((1 - SHOWN) * (1 - y / line)), u)
        : blend(tint(toneTo, 44, u), tint(toneTo, 50, u), smooth((y - line) / (back ? 0.1 : 0.3)))
    ).map(toSrgb);
  };
  // Le fond de secours, sans carte graphique. Derrière le paysage il ne se voit pas, et le changer ferait
  // repeindre toute la fenêtre.
  const plain = () => {
    if (scene) return;
    const steps = editing
      ? [0, far / 3, far * 0.7, far, far + 0.03, far + 0.06, far + 0.1, 1]
      : [0, 0.12, 0.24, 0.36, 0.44, 0.49, 0.505, 0.55, 0.65, 0.75, 0.85, 1];
    style(
      '--plain',
      `linear-gradient(${steps.map((y) => `${css(plainAt(s.cam.to, y))} ${y * 100}%`).join(',')})`,
    );
  };

  // La barre du haut prolonge le ciel de l'endroit où l'on va : même calcul que dans l'image.
  let told = '';
  const hex = (colors) => colors.map((c) => c.map((x) => Math.round(x).toString(16).padStart(2, '0')).join('')).join('');
  const tellSky = (again) => {
    const back = s.back.to,
      view = framing(s.cam.to, back),
      e = (1 - view.hz) * view.zoom,
      [cx, cs] = view.views[0],
      [ax, as] = view.views[5],
      {
        sun: [sx, sy, glow],
        moon: [mx, my, shine],
        sky: [, , , fog],
      } = lights(s.cam.to),
      read = notes.find((n) => n.u === s.cam.to),
      map = toneTo;
    const tones = Array.from({ length: 9 }, (_, i) => {
      const p = (i / 8 - 0.5) * large,
        u = clamp((cx + p * cs * mix(0.4, 1, back)) / JOURNEY),
        a = ax + p * as,
        r = Math.hypot(a - sx, (e - sy) * 1.15),
        m = Math.hypot(a - mx, e - my);
      let c = scene
        ? tint(map, climb(e), mix(mix(u, smooth(u), back), 0.45, 0.75 * back * smooth((e - 0.08) / 0.42)))
        : tint(map, climb(1 - SHOWN), s.cam.to);
      if (scene) {
        // Même calcul que `heaven`.
        c = blend(c, tint(map, 54, u), clamp(glow * (0.6 * Math.exp(-8 * r) + 0.4 * Math.exp(-2.4 * r) + 0.34 * Math.exp(-1.5 * Math.abs(a - sx) - 9 * e))));
        c = c.map((x, i) => x + [0.52, 0.66, 1][i] * shine * (0.13 * Math.exp(-11 * m) + 0.035 * Math.exp(-3.2 * m)));
        c = blend(c, tint(map, 44, u), mix(0.98, 0.88, smooth((e - 0.1) / 0.4)) * fog);
      }
      c = c.map((x) => toSrgb(x * mix(1, 0.4, back)));
      return c;
    });
    const l = tones.map(light),
      white = contrast(1, Math.max(...l)) > contrast(0.006, Math.min(...l));
    // Et les deux coins du bas, avec le voile qui y passe.
    let feet = [0, 1].map(() => plainAt(s.cam.to, 1));
    if (scene && read && !back) feet = read.feet.map((c) => blend(c, read.low.veil, read.low.a));
    else if (scene) {
      sample(view, back);
      feet = [0, SMALL[0] - 1].map((x) => {
        const px = new Uint8Array(4);
        gl.readPixels(x, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
        return [...px.subarray(0, 3)];
      });
    }
    // Et le verre du champ derrière son texte, tel que le peint `glass` : la barre d'AERO s'y pose.
    let pane = '';
    if (read?.field && !back) {
      const mean = [0, 1, 2].map((i) => read.field.reduce((sum, p) => sum + p[i], 0) / read.field.length),
        grey = 0.3 * mean[0] + 0.6 * mean[1] + 0.1 * mean[2];
      pane = `-${hex([mean.map((x, i) => clamp(mix(mix(grey, x, 1.28), glassTo[i] * 255, glassTo[3]), 0, 255))])}${+(root.dataset.glass === 'dark')}`;
    }
    const value = `${hex([...tones, ...feet])}-${+white}${pane}`;
    if (value !== told || again) send('sky', (told = value));
  };

  // ------------------------------------------------------------------------ Le jour : l'heure, les noms, les sites

  const time = make('<div class="time"><div class="date"></div><time class="clock"></time></div>'),
    [date, clock] = time.children;
  const names = make('<nav class="places"></nav>'),
    rows = make('<div class="rows-of-sites"></div>');
  const day = make('<div class="day"></div>');
  const tune = make(`<button class="tune">${icon('pencil')}<span></span></button>`);
  let search = main.querySelector('.search');
  main.addEventListener('click', (e) => {
    const link = e.target.closest('.search a');
    if (!link) return;
    e.preventDefault();
    send('search', new URLSearchParams(link.search).get('v'));
  });
  const widgets = make('<div class="widgets"></div>');
  main.append(day);
  if (!data.private) main.append(tune);
  day.append(time, search, widgets, names, rows);

  const MOST = 7,
    MOST_SITES = 24,
    limit = (id) => (id === 'favourites' ? 12 : MOST_SITES); // les favoris : `VISIBLE_FAVORITES`
  // Tient les dossiers à distance les uns des autres, du bord de mer (0) aux hauts plateaux (1).
  // `held` : celui qu'on tient, qui ne cède pas.
  const spread = (list, held) => {
    const l = [...list].sort((a, b) => a.at - b.at),
      gap = Math.min(0.156, 1 / Math.max(1, l.length - 1)),
      i = Math.max(0, l.indexOf(held)),
      u = l.map((d) => d.at);
    for (let j = i + 1; j < l.length; j++) u[j] = Math.max(u[j], u[j - 1] + gap);
    for (let j = i - 1; j >= 0; j--) u[j] = Math.min(u[j], u[j + 1] - gap);
    u[u.length - 1] = Math.min(1, u.at(-1));
    for (let j = l.length - 2; j >= 0; j--) u[j] = Math.min(u[j], u[j + 1] - gap);
    u[0] = Math.max(0, u[0]);
    for (let j = 1; j < l.length; j++) u[j] = Math.max(u[j], u[j - 1] + gap);
    return l.map((d, j) => ({ ...d, at: +u[j].toFixed(4) }));
  };
  // Réécrit une partie de la page, seulement si elle change.
  const written = new Map();
  const write = (box, html) => {
    if (written.get(box) === html) return false;
    written.set(box, html);
    box.innerHTML = html;
    return true;
  };
  let stops = [],
    now = 0,
    axis = [],
    labels = [],
    shelves = [],
    editing = false;
  const furnish = () => {
    const id = stops[now]?.id ?? (data.start || data.last);
    stops = spread(data.places);
    now = stops.findIndex((d) => d.id === id);
    if (now < 0) now = nearest(s.cam.to);
    names.setAttribute('aria-label', say('Folders'));
    const link = (url) =>
      `<a class="site" href="${esc(url)}" draggable="false">${site(url).tile}<span>${esc(site(url).name)}</span></a>`;
    const PRIVATE =
      'When you close this window, AERO forgets its history, cookies and sign-ins. Your downloads stay. Sites, your internet provider, and your school or employer can still see what you visit.';
    const empty = (d) =>
      `<p class="none">${esc(say(data.private ? PRIVATE : d.id === 'favourites' ? 'Your favourite sites will appear here. Add some with Customise.' : 'This folder is empty. Add sites to it with Customise.'))}</p>`;
    const more = `<button class="site more"><span class="tile"></span><span>${esc(say('More sites'))}</span></button>`;
    // Le clavier reste où il était, sur le même site si possible.
    const active = document.activeElement,
      url = rows.contains(active) && active.getAttribute('href'),
      on = names.contains(active) || rows.contains(active);
    write(names, stops.map((d, i) => `<button class="place" data-i="${i}">${esc(d.name)}</button>`).join(''));
    write(
      rows,
      stops
        .map(
          (d) =>
            `<div class="row" role="group" aria-label="${esc(d.name)}">${d.sites.length ? d.sites.slice(0, MOST_SITES).map(link).join('') + more : empty(d)}</div>`,
        )
        .join(''),
    );
    shelves = [...rows.children].map((e, i) => ({
      e,
      all: [...e.children],
      sites: [...e.querySelectorAll('a')],
      more: e.querySelector('.more'),
      page: shelves[i]?.page ?? 0,
    }));
    labels = [...names.children];
    measure();
    if (on && !active.isConnected)
      (shelves[now].sites.find((b) => b.getAttribute('href') === url) ?? labels[now]).focus({
        preventScroll: true,
      });
  };

  // Place du champ, sous l'heure : `pages::home::field` fait le même calcul, car la vraie barre s'ouvre dessus.
  const field = () => {
    const margin = clamp(W * 0.048, 16, 72),
      size = Math.round(clamp(Math.min(H * 0.235, W * 0.3), 72, 230)),
      tall = clamp(H * 0.062, 24, 64) + clamp(H * 0.025, 16, 21) * 0.7 + clamp(H * 0.024, 12, 22) + size * 0.7,
      w = Math.min(W - 2 * margin, 620);
    return {
      x: Math.round((W - w) / 2),
      y: Math.round(tall + clamp(H * 0.045, 18, 42)),
      w: Math.round(w),
      margin,
      size,
    };
  };
  const measure = () => {
    const { x, y, w, margin, size } = field(),
      foot = Math.round(clamp(H * 0.066, 56, 64)),
      tile = clamp(Math.round(H * 0.075), 46, 68);
    // Une rangée de douze au plus, deux quand la page est assez haute ; les noms remontent d'autant.
    const room = W - 2 * Math.min(margin, 40),
      most = clamp(Math.floor(room / 76), 1, 12),
      lines = clamp(Math.ceil(Math.max(...stops.map((d) => d.sites.length)) / most), 1, H > 560 ? 2 : 1),
      deep = lines * (tile + 43);
    const name = Math.round(clamp(Math.min(H * 0.086, W * 0.062), 38, 84));
    for (const [k, v] of Object.entries({ size, foot, tile, margin, deep, name })) style(`--${k}`, `${v}px`);
    Object.assign(search.style, { left: `${x}px`, top: `${y}px`, width: `${w}px` });
    hang(x, y, w, H - foot - deep - 19 - name);
    stops.forEach((d, i) => {
      const shelf = shelves[i],
        { e, sites, more } = shelf,
        count = Math.min(sites.length, most * lines),
        across = Math.max(1, Math.ceil(count / Math.ceil(count / most || 1))),
        wide = Math.min(112, room / across);
      // Trop pour la place : la dernière case tourne la page.
      const part = sites.length > count ? Math.max(1, count - 1) : MOST_SITES;
      shelf.page %= Math.ceil(sites.length / part) || 1;
      sites.forEach((b, j) => {
        b.hidden = Math.floor(j / part) !== shelf.page;
      });
      if (more) {
        more.hidden = sites.length <= count;
        more.firstElementChild.textContent = `+${sites.filter((b) => b.hidden).length}`;
      }
      e.style.setProperty('--row', `${Math.ceil(across * wide)}px`);
      e.style.setProperty('--wide', `${wide}px`);
      e.style.setProperty('--s', `${Math.min(tile, wide - 14)}px`);
      e.classList.toggle('tight', wide < 90);
    });
    // Les noms gardent entre eux la distance du paysage, sans se toucher ni sortir de la page.
    const l = labels.map((n) => {
      n.half = n.offsetWidth / 2;
      n.part = Math.min(1, (W * 0.23) / n.half); // un nom long rapetisse sur la même ligne
      return 2 * n.half * n.part;
    });
    axis = [0];
    for (let i = 1; i < l.length; i++)
      axis.push(
        axis[i - 1] +
          Math.max(
            Math.min(
              (stops[i].at - stops[i - 1].at) * W * 1.85,
              W * 0.4,
              W / 2 - margin * 0.7 - Math.max(l[i], l[i - 1]) * 0.21,
            ),
            l[i - 1] / 2 + l[i] * 0.21 + 34,
            l[i - 1] * 0.21 + l[i] / 2 + 34,
          ),
      );
    const high = box(names);
    Object.assign(zones, {
      date: box(date),
      clock: box(clock),
      face: zones.face,
      names: [0.04, high[1], 0.96, high[3]],
      labels: [0.12, 1 - (foot + deep - tile - 15) / H, 0.88, 1 - foot / H],
      search: box(search),
      foot: [1 - high[1] + 0.13, 1 - (high[1] + high[3]) / 2 + 0.01],
    });
    seenAt = null;
    engrave();
    if (opened) settleSheet();
    else glaze();
  };
  // Où sont les noms et les rangées quand la caméra est en `cam`, à `rise` du sol : l'élément, sa place, sa
  // force. Plus près que le sol, les sites filent plus vite que lui.
  const texts = (cam, rise) => {
    let i = stops.findIndex((d) => d.at > cam);
    if (i < 0) i = stops.length;
    i = clamp(i, 1, Math.max(1, stops.length - 1));
    const a = stops[i - 1],
      b = stops[i],
      step = b ? (axis[i] - axis[i - 1]) / (b.at - a.at) : W,
      where = (a ? axis[i - 1] : 0) + (cam - (a?.at ?? 0)) * step,
      ground = (JOURNEY * H) / fit,
      gap = Math.min(1, ...stops.slice(1).map((d, j) => d.at - stops[j].at)) * ground;
    return [
      ...labels.map((e, j) => {
        const x = axis[j] - where,
          beside =
            Math.abs(x) /
            Math.max(1, x < 0 ? axis[j + 1] - axis[j] || W * 0.4 : axis[j] - axis[j - 1] || W * 0.4),
          k = mix(1, 0.42, smooth(beside)) * e.part;
        return {
          e,
          transform: `translate(${(x - e.half * k).toFixed(2)}px, 0px) scale(${k.toFixed(4)})`,
          opacity: j !== now && Math.abs(x) - e.half * k > W / 2 ? 0 : mix(1, 0.88, smooth(beside)),
        };
      }),
      ...shelves.map(({ e }, j) => {
        const x = (stops[j].at - cam) * ground;
        return {
          e,
          transform: `translate(${(x * 1.2).toFixed(2)}px, ${(rise * H * 0.05).toFixed(2)}px)`,
          opacity: j !== now && Math.abs(x) * 1.2 > W ? 0 : 1 - smooth((Math.abs(x) / gap - 0.4) * 2),
        };
      }),
    ];
  };
  const follow = (cam) => {
    const shown = 1 - smooth((s.back.x - 0.5) * 4); // les textes du bas attendent que le sol soit revenu sous eux
    names.style.opacity = rows.style.opacity = shown;
    for (const { e, transform, opacity } of texts(cam, s.rise.x))
      Object.assign(e.style, { transform, opacity, visibility: opacity ? '' : 'hidden' });
  };
  const situate = () => {
    labels.forEach((n, i) =>
      i === now ? n.setAttribute('aria-current', 'true') : n.removeAttribute('aria-current'),
    );
    shelves.forEach(({ e }, i) => {
      e.inert = i !== now;
    });
    // Le clavier peut s'y poser avant que la caméra n'arrive.
    labels[now].style.visibility = shelves[now].e.style.visibility = '';
  };
  let noted = 0;
  const nearest = (u) =>
    stops.reduce((m, d, i) => (Math.abs(d.at - u) < Math.abs(stops[m].at - u) ? i : m), 0);
  const go = (i) => {
    i = clamp(i, 0, stops.length - 1);
    s.cam.to = stops[i].at;
    if (i !== now) {
      now = i;
      situate();
      if (data.last !== stops[i].id) {
        data.last = stops[i].id;
        // AERO le retient une fois qu'on est arrivé : rien ne doit troubler le voyage.
        clearTimeout(noted);
        noted = setTimeout(save, 1600);
      }
    }
    plain();
    if (trip || free()) return depart();
    tellSky();
    wake();
  };

  // ------------------------------------------------------------------------ Le voyage

  // À l'arrêt, le paysage vit : il se calcule. En route, le sol n'est plus que des images déjà éclairées, une
  // par distance, que la carte graphique fait glisser seule (`animate`) : rien de ce que font la page ou AERO
  // ne peut les faire trembler. Peintes par morceaux quand personne ne bouge, elles attendent cachées sous le
  // paysage. Le ciel et le temps qu'il fait, eux, vivent toujours : figés, ils sauteraient au départ et à
  // l'arrivée. Le ciel, si loin qu'il bouge à peine, se peint derrière elles ; la pluie, la neige et la brume
  // passent devant, sur la vitre.
  const road = make(
      '<div class="road" aria-hidden="true"><canvas></canvas><div class="plates"></div><i></i><i></i><i></i><i></i></div>',
    ),
    [above, ground] = road.children,
    frosted = [...road.querySelectorAll('i')];
  canvas.before(road);
  const FAR = country.planes.length - 1, // le dernier plan et l'eau : une image par dossier, car la lumière y change
    STEP = 1 / 120;
  let plates = [],
    toPaint = [],
    painted = null, // la lumière qu'elles montrent, et l'ombre des nuages
    dressed = '', // les plaques de verre qu'elles portent
    rehearsal = null, // la répétition générale, une fois par page
    trip = null; // en route : à la main, ou vers un endroit (`anims`)
  // Plus d'images : un voyage en cours est arrivé, les suivants se calculent en attendant les prochaines.
  const strip = () => {
    arrive();
    bare = 0;
    road.classList.remove('on');
    ground.replaceChildren();
    plates = [];
    toPaint = [];
    dressed = '';
  };
  // Leurs places, encore vides.
  const lay = () => {
    strip();
    if (!scene || parked || editing || still() || stops.length < 2) return;
    const most = gl.getParameter(gl.MAX_TEXTURE_SIZE),
      half = (large / 2) * fit,
      far = country.planes[FAR],
      low = HORIZON - SHOWN * fit - 0.01;
    const plate = (only, x0, x1, y0, y1, fine, at) => {
      const dot = Math.min((H * ratio * fine) / fit, most / (x1 - x0)), // points par hauteur de page peinte
        e = document.createElement('canvas'),
        size = H / fit;
      e.width = Math.ceil((x1 - x0) * dot);
      e.height = Math.min(canvas.height, Math.ceil((y1 - y0) * dot));
      e.style.top = `${(1 - SHOWN) * H - (y1 - HORIZON) * size}px`;
      e.style.width = `${(e.width / dot) * size}px`;
      e.style.height = `${(e.height / dot) * size}px`;
      ground.append(e);
      plates.push({ e, ctx: e.getContext('2d'), only, f: country.planes[only].f, x0, y0: y1 - e.height / dot, fine: (dot * fit) / (H * ratio), at, done: false });
    };
    stops.forEach((d, i) => {
      const { f, box } = far,
        reach = half + JOURNEY * f * (0.06 + Math.max(d.at - (stops[i - 1]?.at ?? d.at), (stops[i + 1]?.at ?? d.at) - d.at)) + 0.01;
      plate(FAR, d.at * JOURNEY * f - reach, d.at * JOURNEY * f + reach, low, Math.min(box[1] + box[3], HORIZON + (1 - SHOWN) * fit + 0.02), 0.7, i);
    });
    // En mouvement, un peu moins de finesse ne se voit pas.
    for (let i = FAR - 1; i >= 0; i--) {
      const { f, box } = country.planes[i],
        reach = half + 0.06 * JOURNEY * f + 0.03;
      plate(i, -reach, JOURNEY * f + reach, Math.max(low, box[1] - 0.06), box[1] + box[3] + (country.realm.over?.[i] ?? 0), 0.8);
    }
    renew();
  };
  const renew = () => {
    painted = { tone, drift, at: now };
    const near = (t) => (t.at == null ? 0.5 : Math.abs(t.at - now));
    toPaint = [...plates]
      .sort((a, b) => near(a) - near(b))
      .flatMap((t) => Array.from({ length: Math.ceil(t.e.width / canvas.width) }, (_, i) => [t, i * canvas.width]));
  };
  // Une autre lumière : aucune ne sert avant d'être repeinte.
  const redo = () => {
    for (const t of plates) t.done = false;
    renew();
  };
  const stale = () =>
    tone === toneTo && (tone !== painted?.tone || Math.abs(drift - painted.drift) > 0.06 || (data.sky === 'theme' && now !== painted.at));
  // Un morceau d'image, peint à la place du paysage juste avant lui, puis rangé.
  const paint = () => {
    const [t, from] = toPaint.shift(),
      { e, ctx, only, fine } = t,
      wide = Math.min(canvas.width, e.width - from);
    if (!from) {
      // Tous ses morceaux montrent le même instant.
      const view = framing(t.at == null ? stops[now].at : stops[t.at].at, 0),
        res = [W * ratio * fine, H * ratio * fine];
      t.values = {
        ...scenery(view, 0, { aside: true }),
        u_only: only,
        u_res: res,
        u_mist: 0,
        u_rise: 0,
        u_fine: scene.fine[FAR] && only === FAR ? 1 : 0,
      };
      t.from = [res[0] * (0.5 + (t.x0 - view.views[only][0]) / (fit * large)), res[1] * (view.hz + (t.y0 - HORIZON) / fit)];
    }
    land(null, [wide, e.height], { ...t.values, u_at: [t.from[0] + from, t.from[1]] });
    ctx.clearRect(from, 0, wide, e.height);
    ctx.drawImage(canvas, 0, canvas.height - e.height, wide, e.height, from, 0, wide, e.height);
    t.done ||= from + wide >= e.width;
  };
  const free = () => plates.length > 0 && scene && !turning && tone === toneTo && !editing && !opened && !s.ask.to && !document.hidden && s.back.x < 1e-3;
  const ready = () => free() && plates.every((t) => t.done);
  // Où est chaque image quand la caméra est en `cam`, élan d'arrivée compris, à `rise` du sol. Un lointain
  // recouvre le précédent.
  const slides = (cam, rise, { sway, dip }) =>
    plates.map(({ e, f, x0, at }) => {
      // Un lointain s'éteint sous le suivant, où il épaissirait les crêtes ; mais pas avant que celui-ci ne le
      // couvre tout à fait, même entre deux positions d'un voyage rapide.
      const next = stops[at + 1]?.at,
        x = W / 2 + ((x0 - (cam * JOURNEY + sway) * f) / fit) * H,
        y = ((0.085 * rise * f) / fit + dip) * H;
      return {
        e,
        transform: `translate3d(${x.toFixed(2)}px, ${y.toFixed(2)}px, 0px)`,
        opacity: cam === next || cam > next + 0.05 ? 0 : at ? clamp((cam - stops[at - 1].at) / (stops[at].at - stops[at - 1].at)) : 1,
      };
    });
  // Le ciel, peint d'abord dans la toile du paysage, puis rangé derrière les images.
  const heights = (values) => {
    const [w, h] = [W, (1.04 - SHOWN) * H].map((x) => Math.round(x * ratio * 0.75)),
      res = [w, H * ratio * 0.75];
    if (above.width !== w || above.height !== h) {
      Object.assign(above, { width: w, height: h });
      above.style.height = `${(100 * h) / res[1]}%`;
    }
    land(null, [w, h], { ...values, u_only: 5, u_res: res, u_at: [0, res[1] - h] });
    above.getContext('2d', { alpha: false }).drawImage(canvas, 0, canvas.height - h, w, h, 0, 0, w, h);
  };
  const lean = () => ({ sway: swayed(wind), dip: s.py.x * 0.006 });
  // Le paysage laisse la place à ses images.
  const open = () => {
    if (trip) return;
    if (rehearsal) {
      rehearsal.forEach((a) => a.cancel());
      rehearsal = []; // elles retiendraient leurs images
    }
    if (s.ask.x) {
      s.ask = spring();
      stretch();
    }
    if (s.open.x) {
      s.open = spring(); // un panneau qui se referme ne reste pas sur la route
      unfold();
    }
    trip = lean();
    // Celles qui manquent encore, ou une image à moitié repeinte, qui montrerait une couture : les finir, puis
    // rendre sa toile au paysage.
    const missing = !ready() || !!toPaint[0]?.[1];
    if (missing)
      do paint();
      while (toPaint[0]?.[1] || (toPaint.length && !ready()));
    dress();
    road.classList.add('on');
    root.classList.add('going');
    loop();
  };
  // Le flou du verre, que la vitre ne peut plus faire quand les images passent derrière elle.
  const dress = () => {
    const worn = [W, H, ...panes.map((p) => [p.at, p.round, p.on >= 0.5])].join();
    if (worn === dressed) return;
    dressed = worn;
    frosted.forEach((e, i) => {
      const { at: [x, y, w, h], round, on } = panes[i < 3 ? i : 4];
      e.hidden = on < 0.5;
      Object.assign(e.style, { left: `${W / 2 + (x - w) * H}px`, top: `${(1 - y - h) * H}px`, width: `${2 * w * H}px`, height: `${2 * h * H}px`, borderRadius: `${round * H}px` });
    });
  };
  // Une carte graphique compile chaque effet la première fois qu'il sert, et l'écran attend. Le premier
  // voyage se joue donc une fois sous le paysage, qui le cache, pendant que personne ne bouge.
  const rehearse = (values) => {
    heights(values);
    const next = stops[now + 1] ?? stops[now - 1],
      hung = lean(),
      { tracks } = plan([s.cam.x, 0, s.cam.x, 0, 0, 0, 0, 0], next.at, hung);
    for (const { e, transform, opacity } of slides(s.cam.x, 0, hung)) Object.assign(e.style, { transform, opacity, visibility: '' });
    road.classList.add('on');
    rehearsal = plates.map(({ e }) => e.animate(tracks.get(e), 320));
    rehearsal.at(-1).onfinish = () => {
      rehearsal = [];
      if (!trip) road.classList.remove('on');
    };
  };
  const at = () => {
    const x = clamp((document.timeline.currentTime - (trip.anims[0].startTime ?? Infinity)) / 1000 / STEP, 0, trip.path.length - 1),
      i = Math.min(trip.path.length - 2, Math.floor(x));
    return blend(trip.path[i], trip.path[i + 1], x - i);
  };
  // Reprend la caméra là où elle est.
  const seize = () => {
    if (!trip?.anims) return;
    [s.cam.x, s.cam.v, , , s.rise.x, s.rise.v, s.land.x, s.land.v] = at();
    halt();
    pose();
  };
  const halt = () => {
    trip.anims.forEach((a) => a.cancel());
    trip.timers.forEach(clearTimeout);
    trip.anims = null;
  };
  const pose = () => {
    for (const { e, transform, opacity } of slides(s.cam.x + s.land.x, s.rise.x, trip))
      Object.assign(e.style, { transform, opacity, visibility: opacity ? '' : 'hidden' });
    follow((seenAt = s.cam.x));
  };
  // Tout le trajet est connu dès le départ : une caméra qui suit un guide, pour partir sans à-coup.
  const plan = (state, goal, hung) => {
    const [cam, guide, rise, land] = [0, 2, 4, 6].map((i) => ({ x: state[i], v: state[i + 1], to: 0 })),
      path = [],
      tracks = new Map(),
      far = JOURNEY * H,
      every = 2; // une position sur deux suffit : entre elles, l'écart se compte en dixièmes de point
    guide.to = goal;
    const step = () => {
      path.push([cam.x, cam.v, guide.x, guide.v, rise.x, rise.v, land.x, land.v]);
      if ((path.length - 1) % every) return;
      for (const { e, transform, opacity } of [...slides(cam.x + land.x, rise.x, hung), ...texts(cam.x, rise.x)]) {
        if (!tracks.has(e)) tracks.set(e, []);
        tracks.get(e).push({ transform, opacity });
      }
    };
    while (path.length % every || (path.length < 200 && !(path.length && Math.abs(cam.x - guide.to) * far < 0.4 && Math.abs(cam.v) * far < 6))) {
      step();
      advance(guide, 4.5, STEP);
      cam.to = guide.x;
      advance(cam, 1.25, STEP);
      rise.to = clamp((Math.abs(cam.v) - 0.04) * 2.2);
      advance(rise, PACE.rise, STEP);
      advance(land, PACE.land, STEP);
    }
    Object.assign(cam, { x: guide.to, v: 0 });
    Object.assign(rise, { x: 0, v: 0 });
    Object.assign(land, { x: 0, v: 0 });
    step();
    return { path, tracks };
  };
  const depart = () => {
    open();
    if (!trip.anims) Object.assign(trip, lean());
    const now_ = document.timeline.currentTime,
      running = !!trip.anims,
      { path, tracks } = plan(running ? at() : [s.cam, s.cam, s.rise, s.land].flatMap(({ x, v }) => [x, v]), s.cam.to, trip),
      duration = (path.length - 1) * STEP * 1000,
      anims = [];
    for (const [e, frames] of tracks) {
      e.style.visibility = frames.some((f) => f.opacity) ? '' : 'hidden';
      if (e.style.visibility) continue;
      anims.push(e.animate(frames, { duration, fill: 'both' }));
      if (running) anims.at(-1).startTime = now_;
    }
    if (running) halt();
    Object.assign(trip, { path, anims, timers: [setTimeout(half, duration * 0.3), setTimeout(arrive, duration)] });
    wake();
  };
  // À mi-chemin, là où tout bouge : l'encre des textes et la barre du haut passent aux couleurs d'arrivée.
  const half = () => {
    inkAt(s.cam.to).inks.forEach((c, i) => style(['--ink-high', '--ink-low'][i], css(c)));
    tellSky();
  };
  // On est posé : le paysage reprend, exactement où sont ses images, et reparaît peu à peu devant elles.
  const arrive = () => {
    if (!trip) return;
    if (trip.anims) halt();
    Object.assign(s.cam, { x: s.cam.to, v: 0 });
    Object.assign(s.rise, { x: 0, v: 0, to: 0 });
    Object.assign(s.land, { x: 0, v: 0 });
    pose();
    trip = null;
    draw();
    root.classList.remove('going');
    tellSky(); // s'il s'est arrêté avant la mi-chemin
    wake();
    if (late) take();
  };

  const tellTime = () => {
    const d = new Date(),
      lang = data.french ? 'fr-FR' : 'en-GB',
      [h, m] = [d.getHours(), d.getMinutes()].map((n) => String(n).padStart(2, '0'));
    date.textContent = d
      .toLocaleDateString(lang, { weekday: 'long', day: 'numeric', month: 'long' })
      .replace(/^./, (c) => c.toUpperCase());
    if (clock.dateTime !== `${h}:${m}`) {
      clock.dateTime = `${h}:${m}`;
      clock.innerHTML = `${h}<i>:</i>${m}`;
      engrave();
    }
  };
  // L'heure et la date, gravées dans l'image à la place exacte de celles de la page, qui restent là pour les
  // lecteurs d'écran.
  const engrave = () => {
    if (!scene) return;
    const [a, b] = [date, clock].map((e) => e.getBoundingClientRect()),
      px = parseFloat(getComputedStyle(clock).fontSize),
      pad = px * 0.2, // de quoi loger l'ombre
      [x, y] = [Math.min(a.left, b.left) - pad, a.top - Math.min(pad, a.top)],
      [w, h] = [Math.max(a.right, b.right) + pad - x, b.bottom + pad - y],
      paper = new OffscreenCanvas(Math.ceil(w * ratio) || 1, Math.ceil(h * ratio) || 1),
      ctx = paper.getContext('2d', { alpha: false, willReadFrequently: true }),
      range = new Range();
    ctx.scale(ratio, ratio);
    ctx.translate(-x, -y);
    ctx.fillStyle = '#fff';
    ctx.textAlign = 'center';
    for (const e of [date, clock]) {
      const { fontFamily, fontWeight, fontSize, letterSpacing } = getComputedStyle(e);
      ctx.font = `${fontWeight} ${fontSize} ${fontFamily}`;
      ctx.letterSpacing = letterSpacing;
      if (e === date) ctx.fillText(e.textContent, (a.left + a.right) / 2, a.bottom);
      else
        for (const part of e.childNodes) {
          const text = part.firstChild ?? part; // les deux-points, remontés
          [...text.data].forEach((c, i) => {
            range.setStart(text, i);
            range.setEnd(text, i + 1);
            const r = range.getBoundingClientRect();
            ctx.fillText(c, (r.left + r.right) / 2, b.bottom - (part === text ? 0 : px * 0.075));
          });
        }
    }
    gl.bindTexture(gl.TEXTURE_2D, scene.maps[DIGITS]);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, gl.RED, gl.UNSIGNED_BYTE, paper);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    gl.generateMipmap(gl.TEXTURE_2D); // lue de loin, elle devient sa propre ombre
    zones.face = [(x - W / 2) / H, 1 - (y + h) / H, w / H, h / H];
    zones.split = 1 - ((a.bottom + b.top) / 2 - y) / h;
  };
  // Le ciel change : d'un coup s'il a seulement avancé d'une minute, en fondu depuis celui qu'on voit sinon.
  // Les tons d'ici et de maintenant, d'un coup.
  const retune = () => {
    tone = toneTo = palette();
    lightFrom = null;
    s.tone.x = 1;
    s.tone.v = 0;
  };
  const recolour = (fade) => {
    outside = heavens(Date.now(), where());
    toneTo = palette();
    if (fade && !parked) {
      veilFrom = veil;
      lightFrom = lightNow;
      toneFrom = tone;
      tone = toneFrom.slice();
      s.tone.x = s.tone.v = 0;
    } else if (settled(s.tone, 2e-3)) tone = toneTo;
    if (scene) {
      pour(scene.tones, toneTo);
      if (tone === toneTo) pour(scene.maps[TONES], tone);
    }
    frost();
    plain();
  };
  let shown = 0; // la minute que montre le ciel
  const minutes = (fade) => {
    const minute = Math.floor(Date.now() / 60_000),
      gone = minute - shown,
      glass = root.dataset.glass;
    tellTime();
    if (gone && data.sky !== 'theme') {
      shown = minute;
      recolour(fade && gone > 4);
      if (gone > 4 && tone === toneTo) redo();
      // L'encre se relit de temps en temps : une minute ne la change pas, sauf celle du verre au crépuscule.
      if (gone > 4 || minute % 5 === 0 || root.dataset.glass !== glass) {
        marks();
        if (parked) readAll();
        tellSky();
      }
    }
    if (gone) tellWidgets();
    if (parked) draw();
    else if (!frame && !document.hidden) frame = requestAnimationFrame(tick); // une image, sans relancer le vent
  };
  const everyMinute = () => {
    setTimeout(everyMinute, 60_050 - (Date.now() % 60_000)); // d'abord : rien ne doit arrêter l'heure
    minutes();
  };

  // ------------------------------------------------------------------------ Les widgets : la météo et l'agenda, dans le même verre que la recherche

  // Dessins d'AERO : un soleil, une lune, un nuage et ce qui en tombe. `day` : il fait jour.
  const CLOUD = 'M9 24.5a5.5 5.5 0 0 1-.6-10.97 8 8 0 0 1 15.3-1.6A6.4 6.4 0 0 1 23.6 24.5Z',
    CRESCENT = 'M20.5 19.6A9.3 9.3 0 0 1 12.2 6.2a9.3 9.3 0 1 0 12.3 11.9 9.3 9.3 0 0 1-4 1.5Z';
  const glyph = (code, day, size) => {
    const wet = RAIN[code],
      snow = SNOW[code],
      fog = code === 45 || code === 48,
      storm = code >= 95,
      star = (x, y, k) =>
        day
          ? `<g transform="translate(${x} ${y}) scale(${k})"><circle r="11.5" fill="url(#halo)"/><circle r="7" fill="url(#sun)"/></g>`
          : `<path d="${CRESCENT}" transform="translate(${x - 16 * k} ${y - 15 * k}) scale(${k})" fill="url(#moon)"/>`,
      up = wet || snow || fog || storm ? -3.5 : 0,
      drops = [11, 16.5, 22].map((x, i) => {
        const y = 23.5 + (i % 2) * 2.2;
        return snow
          ? `<circle cx="${x}" cy="${y + 2}" r="1.7" fill="var(--flake)"/>`
          : `<rect x="${x - 1.1}" y="${y - 0.6}" width="2.2" height="5.2" rx="1.1" transform="rotate(16 ${x} ${y})" fill="var(--drop)"/>`;
      });
    const body =
      code <= 1 || code == null
        ? star(16, 16, day ? 1.12 : 1) + (code === 1 ? `<path d="${CLOUD}" transform="translate(9 13.4) scale(.56)" fill="url(#cloud)"/>` : '')
        : (code === 2 || code === 80 || code === 85 ? (day ? star(21, 11 + up * 0.4, 0.86) : star(24.5, 8 + up * 0.5, 0.66)) : '') +
          `<path d="${CLOUD}" transform="translate(0 ${up + (day ? 0 : 2)})" fill="url(#cloud)"/>` +
          (fog
            ? '<rect x="6" y="23.4" width="17" height="2.4" rx="1.2" fill="url(#cloud)"/><rect x="10" y="27.4" width="16" height="2.4" rx="1.2" fill="url(#cloud)"/>'
            : storm
              ? '<path d="m17.8 18.5-5 6.6h3.5l-1.5 5 5.4-7h-3.7l1.9-4.6Z" fill="var(--bolt)"/>'
              : wet || snow
                ? drops.join('')
                : '');
    return `<svg class="glyph" width="${size}" height="${size}" viewBox="0 0 32 32" aria-hidden="true">${body}</svg>`;
  };
  const shade = (id, a, b) =>
    `<linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop class="${id}-a" stop-color="${a}"/><stop class="${id}-b" offset="1" stop-color="${b}"/></linearGradient>`;
  main.append(
    make(
      `<svg class="defs" width="0" height="0" aria-hidden="true"><defs>${shade('sun', '#FFD76A', '#FF9F2E')}${shade('moon', '#FFE9A8', '#F0BE5E')}${shade('cloud', '#FFFFFF', '#C3CEE2')}<radialGradient id="halo"><stop offset=".55" stop-color="#FFB347" stop-opacity=".42"/><stop offset="1" stop-color="#FFB347" stop-opacity="0"/></radialGradient></defs></svg>`,
    ),
  );
  const skyWord = (code) =>
    say(
      { 0: 'Clear sky', 1: 'Mostly clear', 2: 'Partly cloudy', 3: 'Overcast', 45: 'Fog', 48: 'Fog', 61: 'Light rain', 63: 'Rain', 65: 'Heavy rain', 66: 'Freezing rain', 67: 'Freezing rain', 71: 'Light snow', 73: 'Snow', 75: 'Heavy snow', 77: 'Snow', 82: 'Heavy showers', 85: 'Snow showers', 86: 'Snow showers' }[code] ??
        (code < 60 ? 'Drizzle' : code < 85 ? 'Showers' : 'Thunderstorm'),
    );
  const degrees = (t) => `${Math.round(t)}°`.replace('-', '−');
  const LANG = () => (data.french ? 'fr-FR' : 'en-GB'),
    capital = (t) => t.replace(/^./, (c) => c.toUpperCase());
  // L'heure de la ville, pas celle d'ici.
  const there = (at, options) =>
    new Date((at + data.weather.offset) * 1000).toLocaleString(LANG(), { ...options, timeZone: 'UTC' });
  const hourOf = (ms) => new Date(ms).toLocaleTimeString(LANG(), { hour: '2-digit', minute: '2-digit' });

  const pills = new Map(),
    sheets = new Map();
  for (const id of ['weather', 'calendar']) {
    const pill = make('<button class="widget"><span class="face"></span><span class="lines"><b></b><small></small></span></button>'),
      sheet = make('<div class="sheet" popover role="dialog"></div>');
    pill.popoverTargetElement = sheet;
    pills.set(id, pill);
    sheets.set(id, sheet);
    main.append(sheet);
    sheet.addEventListener('beforetoggle', ({ newState }) => {
      if (newState === 'open') openSheet(id);
    });
    sheet.addEventListener('toggle', ({ newState }) => {
      // L'autre panneau a pu s'ouvrir entre-temps, et fermer celui-ci.
      if (newState === 'closed') pill.setAttribute('aria-expanded', 'false');
      if (opened !== id) return;
      if (newState === 'closed') return closeSheet();
      settleSheet(); // il a maintenant une taille
      wake();
    });
  }
  let opened = '',
    managing = false, // l'agenda montre ses réglages
    sought = false; // la vraie barre est ouverte par-dessus
  const face = (id, sign, top, below) => {
    const pill = pills.get(id),
      [badge, { children: lines }] = pill.children;
    write(badge, sign);
    lines[0].textContent = top;
    lines[1].textContent = below;
  };
  // Autour de la recherche si la page est large, dessous sinon ; nulle part si elle est trop petite.
  const hang = (x, y, w, bottom) => {
    const on = data.private ? [] : data.widgets.filter((id) => pills.has(id)),
      side = Math.min(232, x - 14 - 20),
      beside = side >= 188,
      wide = beside ? side : on.length > 1 ? (w - 12) / 2 : Math.min(w, 304),
      top = beside ? y : y + 56 + 12,
      fits = beside || top + 56 + 10 < bottom;
    widgets.replaceChildren(...on.map((id) => pills.get(id)));
    widgets.hidden = !fits;
    on.forEach((id, i) => {
      const left = beside ? (i ? x + w + 14 : x - 14 - wide) : on.length > 1 ? x + i * (wide + 12) : x + (w - wide) / 2;
      Object.assign(pills.get(id).style, { left: `${left}px`, top: `${top}px`, width: `${wide}px` });
    });
    if (opened && (!fits || !on.includes(opened))) sheets.get(opened).hidePopover();
  };
  // Chaque plaque du nuanceur suit son élément.
  const paneOf = (r, round, e) => ({
    at: [(r.x + r.width / 2 - W / 2) / H, 1 - (r.y + r.height / 2) / H, r.width / 2 / H, r.height / 2 / H],
    round: Math.min(round, r.height / 2) / H,
    on: +(r.width > 0 && !e?.classList.contains('under')),
  });
  // Le champ s'étire vers le bas pour devenir la barre de commande.
  const stretch = () => {
    const { x, y, width, height } = search.getBoundingClientRect();
    panes[0] = paneOf({ x, y, width, height: height + s.ask.x }, 28, search);
  };
  const glaze = () => {
    stretch();
    [...widgets.children].forEach((e, i) => {
      panes[i + 1] = paneOf(e.getBoundingClientRect(), 28, e);
    });
    for (let i = 1 + widgets.children.length; i < 3; i++) panes[i].on = 0;
    panes[4] = tune.isConnected ? paneOf(tune.getBoundingClientRect(), 18, tune) : panes[4];
  };
  // Le panneau sort de sa pastille.
  let target = null;
  const unfold = () => {
    if (!target) return;
    const k = s.open.x,
      { from, to } = target,
      r = Object.fromEntries(['x', 'y', 'width', 'height'].map((key) => [key, mix(from[key], to[key], k)]));
    panes[3] = { ...paneOf(r, mix(26, 24, k)), on: smooth(k * 4) };
    if (!s.open.to && k < 0.004) panes[3].on = 0;
  };
  const settleSheet = () => {
    const sheet = sheets.get(opened),
      from = pills.get(opened).getBoundingClientRect(),
      beside = Math.abs(from.y - search.getBoundingClientRect().y) < 2,
      width = Math.min(W - 24, beside ? 560 : Math.max(field().w, 320));
    sheet.style.width = `${width}px`;
    sheet.style.maxHeight = `${H - 24}px`;
    const height = sheet.offsetHeight,
      x = clamp(beside ? (from.x < W / 2 ? from.x : from.right - width) : (W - width) / 2, 12, Math.max(12, W - width - 12)),
      y = clamp(from.bottom + 10, 12, Math.max(12, H - height - 12));
    Object.assign(sheet.style, { left: `${x}px`, top: `${y}px` });
    target = { from, to: { x, y, width, height } };
    yields();
    glaze();
  };
  const openSheet = (id) => {
    arrive();
    opened = id;
    managing = false;
    picked = null;
    month = null;
    furnishSheet();
    pills.get(id).setAttribute('aria-expanded', 'true');
    s.open.x = still() ? 1 : 0;
    s.open.v = 0;
    s.open.to = 1;
  };
  const closeSheet = () => {
    pills.get(opened).setAttribute('aria-expanded', 'false');
    opened = '';
    s.open.to = 0;
    yields();
    glaze();
    wake();
  };
  // Ce que le panneau ouvert recouvre s'efface sous lui.
  const yields = () => {
    const over = opened && target?.to,
      hidden = (r) =>
        !!over && r.x < over.x + over.width && r.right > over.x && r.y < over.y + over.height && r.bottom > over.y;
    day.classList.toggle('yields', sought || (!!over && over.y + over.height > names.offsetTop - 6));
    [search, ...widgets.children, tune].forEach((e) => e.classList.toggle('under', hidden(e.getBoundingClientRect())));
  };
  // Le verre est clair de jour, sombre de nuit ; son encre suit.
  const frost = () => {
    const night = scene || gl ? darkness(moment(s.cam.to).el) > 0.42 : data.dark;
    glassTo = night ? [0.055, 0.075, 0.15, 0.56] : [0.965, 0.978, 1, 0.64];
    root.dataset.glass = night ? 'dark' : 'light';
  };

  // --- La météo

  // Une prévision a pu être reçue avant minuit : ce qui est fini ne s'affiche plus.
  const coming = () => {
    const w = data.weather,
      left = (rows, lasts, most) => rows.filter(([at]) => (at + lasts) * 1000 > Date.now()).slice(0, most);
    if (!w || w.failed) return w;
    const [hours, days] = [left(w.hours, 3600, 24), left(w.days, 86_400, 7)];
    return hours.length > 1 && days.length ? { ...w, hours, days } : null; // après une semaine de veille, à redemander
  };
  const weatherSheet = () => {
    const { city } = data,
      w = coming();
    const ask = `<form class="ask"><input autocomplete="off" spellcheck="false" maxlength="80" placeholder="${esc(say('Search for a city'))}" aria-label="${esc(say('Search for a city'))}"></form><div class="found" role="listbox" aria-label="${esc(say('Cities'))}"></div>`;
    if (!city || managing)
      return `<header><h2>${esc(say('Weather'))}</h2>${city ? `<button class="quiet" data-do="back">${esc(say('Done'))}</button>` : ''}</header>${ask}<p class="hint">${esc(say('AERO asks Open-Meteo, a free weather service, for the city you type here, then for the weather around it.'))}</p>`;
    const head = (temp, words) =>
      `<header>${w && !w.failed ? glyph(w.code, w.day, 52) : ''}<div class="now"><strong>${esc(temp)}</strong><span>${esc(words)}</span></div><button class="quiet" data-do="manage" title="${esc(say('Change the city'))}">${esc(city.name)}</button></header>`;
    if (!w || w.failed)
      return head('–', say(w ? 'The weather isn’t available right now. AERO will try again.' : 'Asking for the weather…'));
    return `${head(degrees(w.temp), `${skyWord(w.code)}, ${say('feels like {}', degrees(w.feels))}, ${say('wind {} km/h', Math.round(w.wind))}`)}${ribbon(w)}${week(w)}<footer><a href="https://open-meteo.com/" draggable="false">${esc(say('Weather data by Open-Meteo.com'))}</a></footer>`;
  };
  // Les vingt-quatre heures qui viennent : un ruban dont la hauteur est la température, et la couleur celle du ciel à cette heure-là.
  const ribbon = ({ hours }) => {
    const [w, h, base] = [520, 104, 30],
      temps = hours.map(([, t]) => t),
      [low, high] = [Math.min(...temps), Math.max(...temps)],
      reach = Math.max(6, high - low),
      x = (i) => (i / (hours.length - 1)) * w,
      y = (t) => base + (1 - (t - low) / reach) * 44,
      place = where();
    const bend = (points) =>
      points.reduce((d, [px, py], i) => {
        if (!i) return `M${px} ${py}`;
        const [qx, qy] = points[i - 1],
          m = (px + qx) / 2;
        return `${d}C${m} ${qy} ${m} ${py} ${px} ${py}`;
      }, '');
    const top = bend(hours.map(([, t], i) => [+x(i).toFixed(1), +y(t).toFixed(1)])),
      wet = hours.some(([, , , rain]) => rain >= 15),
      sky = hours.map(([at], i) => {
        const { el, late } = heavens(at * 1000, place),
          set = late > 0 ? dusks : dawns,
          c = curve(ATS, set.map((one) => blend(one.sky[1], one.sky[2], 0.7)), clamp(el, -18, 45));
        return `<stop offset="${(i / (hours.length - 1)).toFixed(3)}" stop-color="${css(unlab(c).map(toSrgb))}"/>`;
      });
    const ticks = hours
      .map(([at, t], i) =>
        i % 3 || i > 21
          ? ''
          : `<text x="${clamp(x(i), 12, w - 12)}" y="${(y(t) - 9).toFixed(1)}" class="temp">${degrees(t)}</text><text x="${x(i)}" y="${h + 17}" class="hour${i ? '' : ' first'}">${esc(there(at, data.french ? { hour: 'numeric' } : { hour: '2-digit', minute: '2-digit' }))}</text>`,
      )
      .join('');
    return `<svg class="ribbon" viewBox="0 0 ${w} ${h + 22}" role="img" aria-label="${esc(say('Next 24 hours, from {} to {}', degrees(low), degrees(high)))}"><defs><linearGradient id="hours">${sky.join('')}</linearGradient><clipPath id="under"><rect y="0" width="${w}" height="${h}" rx="14"/></clipPath></defs><g clip-path="url(#under)"><path d="${top}V${h}H0Z" fill="url(#hours)"/>${wet ? `<path d="${bend(hours.map(([, , , rain], i) => [+x(i).toFixed(1), +(h - Math.max(0, rain - 10) * 0.34).toFixed(1)]))}V${h}H0Z" fill="var(--drop)" opacity=".78"/>` : ''}</g>${ticks}</svg>`;
  };
  // Une température a toujours la même couleur, d'une semaine à l'autre.
  const warmth = (t) =>
    css(
      unlab(
        curve([-10, 4, 15, 25, 36], ['7C8CF0', '4FA3F0', '6FC79A', 'F5B642', 'EE5B3A'].map((hex) => lab(linear(`#${hex}`))), clamp(t, -10, 36)),
      ).map(toSrgb),
    );
  const week = ({ days }) => {
    const low = Math.min(...days.map(([, a]) => a)),
      reach = Math.max(8, Math.max(...days.map(([, , b]) => b)) - low),
      y = (t) => 50 * (1 - (t - low) / reach);
    return `<ol class="week">${days
      .map(([at, min, max, code, rain], i) => {
        const [top, foot] = [y(max), Math.max(y(min), y(max) + 8)];
        return `<li><span>${esc(i ? there(at, { weekday: 'short' }).replace('.', '') : say('Today'))}</span>${glyph(code, true, 28)}<i class="wet">${rain >= 15 ? `${rain}${data.french ? ' ' : ''}%` : ''}</i><svg width="26" height="88" viewBox="0 0 26 88" role="img" aria-label="${esc(`${skyWord(code)}, ${degrees(min)}, ${degrees(max)}`)}"><defs><linearGradient id="t${i}" x1="0" y1="0" x2="0" y2="1"><stop stop-color="${warmth(max)}"/><stop offset="1" stop-color="${warmth(min)}"/></linearGradient></defs><text x="13" y="${(top + 11).toFixed(1)}">${degrees(max)}</text><rect x="10" y="${(top + 17).toFixed(1)}" width="6" height="${(foot - top + 3).toFixed(1)}" rx="3" fill="url(#t${i})"/><text x="13" y="${(foot + 34).toFixed(1)}" class="min">${degrees(min)}</text></svg></li>`;
      })
      .join('')}</ol>`;
  };
  let asking = 0,
    wanted = ''; // la ville demandée
  const seek = (name) => send('city-find', (wanted = name));
  const cities = (found) => {
    const list = sheets.get('weather').querySelector('.found');
    if (!list) return;
    list.innerHTML = found?.length
      ? found
          .map(
            (c, i) =>
              `<button role="option" data-city="${i}"><b>${esc(c.name)}</b><span>${esc([c.region, c.country].filter((x) => x && x !== c.name).join(', '))}</span></button>`,
          )
          .join('')
      : `<p class="wrong" role="alert">${esc(say(found ? 'No city by that name' : 'Open-Meteo didn’t answer. Check your connection.'))}</p>`;
    list.found = found;
    list.wanted = wanted;
    settleSheet();
    wake();
  };
  sheets.get('weather').addEventListener('input', ({ target: { value } }) => {
    clearTimeout(asking);
    const name = value.trim();
    if (name.length > 1) asking = setTimeout(seek, 350, name);
    else sheets.get('weather').querySelector('.found').replaceChildren();
  });

  // --- L'agenda

  const DAY = 864e5,
    HUES = ['var(--mine)', '#E0607E', '#2FA98C', '#E39A2D', '#8B6BE8', '#4AA8D8'];
  let month = null, // premier jour du mois montré
    picked = null, // jour choisi
    owned = data.calendars?.length ?? 0,
    events = [],
    eventsKey = '';
  const today = () => {
    const d = new Date();
    return Temporal.PlainDate.from({ year: d.getFullYear(), month: d.getMonth() + 1, day: d.getDate() });
  };
  // Les événements entre deux jours, gardés tant que ni eux ni ces jours ne changent.
  const between = (first, last) => {
    const key = `${first} ${last} ${eventsKey}`;
    if (events.key !== key) {
      events = agenda(data.events, first, last);
      events.key = key;
    }
    return events;
  };
  const when = (e, present) => {
    const soon = Math.round((e.at - present) / 60_000),
      d = Temporal.Instant.fromEpochMilliseconds(e.at).toZonedDateTimeISO(Temporal.Now.timeZoneId()).toPlainDate(),
      away = today().until(d).days,
      ends = new Date(e.end),
      named = away === 1 ? say('Tomorrow') : capital(new Date(e.at).toLocaleDateString(LANG(), { weekday: 'long', day: 'numeric', month: 'long' }));
    if (e.whole) return away > 0 ? named : say('All day');
    if (e.at <= present) {
      const day = ends.toDateString() === new Date(present).toDateString() ? '' : `${ends.toLocaleDateString(LANG(), { weekday: 'short', day: 'numeric' })}, `;
      return say('Until {}', day + hourOf(e.end));
    }
    if (away > 0) return `${named}, ${hourOf(e.at)}`;
    return soon < 60 ? `${hourOf(e.at)}, ${say('in {} min', Math.max(1, soon))}` : hourOf(e.at);
  };
  const sheetOf = (d) =>
    `<svg class="glyph" width="32" height="32" viewBox="0 0 32 32" aria-hidden="true"><rect x="3" y="3" width="26" height="26" rx="8" fill="var(--sheet)"/><path d="M3 11a8 8 0 0 1 8-8h10a8 8 0 0 1 8 8Z" fill="#EE5B4E"/><text x="16" y="24.4">${d}</text></svg>`;
  // Sans événement, un agenda jamais lu ne dit pas que la journée est libre.
  const emptiness = () => {
    const unread = data.calendars.filter((c) => !c.read);
    return !unread.length ? '' : unread.some((c) => c.failed) ? 'Not available right now' : 'Asking…';
  };
  const calendarFace = () => {
    const first = today(),
      present = Date.now(),
      next = between(first, first.add({ days: 14 }))
        .filter((e) => e.end > present || (e.at === e.end && e.at >= present))
        .sort((a, b) => a.at - b.at),
      // Ce qui a une heure compte plus que ce qui prend la journée.
      e = next.find((x) => !x.whole && x.at < present + DAY) ?? next[0];
    const [top, below] = !data.calendars.length
      ? [say('Calendar'), say('Add yours')]
      : e
        ? [data.discreet ? say('Next event') : e.title || say('Untitled'), when(e, present)]
        : [say(emptiness() || 'Nothing planned'), emptiness() ? '' : say('In the next two weeks')];
    face('calendar', sheetOf(first.day), top, below);
  };
  // AERO garde les événements passés jusqu'au mois d'avant (`calendar::BEHIND`).
  const earliest = () => today().with({ day: 1 }).subtract({ months: 1 }).toString();
  const calendarSheet = () => {
    if (!data.calendars.length || managing) return calendarsSheet();
    const present = today();
    month ??= present.with({ day: 1 });
    const start = month.subtract({ days: month.dayOfWeek - 1 }),
      last = start.add({ days: 41 }),
      ends = [last, present.add({ days: 14 })].sort(Temporal.PlainDate.compare)[1],
      begins = [start, present].sort(Temporal.PlainDate.compare)[0],
      all = between(begins, ends),
      zone = Temporal.Now.timeZoneId(),
      bounds = (d) => [d, d.add({ days: 1 })].map((x) => x.toZonedDateTime(zone).epochMilliseconds),
      of = (d) => {
        const [a, b] = bounds(d);
        return all.filter((e) => e.at < b && (e.end > a || (e.at === e.end && e.at >= a)));
      },
      name = (d, options) => d.toLocaleString(LANG(), options);
    const cells = Array.from({ length: 42 }, (_, i) => {
      const d = start.add({ days: i }),
        dots = [...new Set(of(d).map((e) => e.calendar))].slice(0, 3);
      return `<button data-day="${d}"${d.month === month.month ? '' : ' class="off"'}${d.equals(present) ? ' aria-current="date"' : ''} aria-pressed="${!!picked?.equals(d)}" aria-label="${esc(name(d, { weekday: 'long', day: 'numeric', month: 'long' }))}">${d.day}<span>${dots.map((c) => `<i data-hue="${c % HUES.length}"></i>`).join('')}</span></button>`;
    }).join('');
    // Ce qui dure plusieurs jours ne commence qu'une fois.
    const line = (e, d) => {
      const [a, b] = bounds(d),
        time = e.whole || (e.at < a && e.end >= b) ? say('All day') : e.at < a ? say('Until {}', hourOf(e.end)) : hourOf(e.at);
      return `<li data-hue="${e.calendar % HUES.length}"><i></i><span>${esc(time)}</span><b>${esc(e.title || say('Untitled'))}</b></li>`;
    };
    const days = picked ? [picked] : Array.from({ length: 15 }, (_, i) => present.add({ days: i })),
      list = days
        .map((d) => [d, of(d).filter((e) => picked || e.whole || e.end > Date.now())])
        .filter(([, l]) => l.length)
        .slice(0, 8)
        .map(
          ([d, l]) =>
            `<h3>${esc(d.equals(present) ? say('Today') : present.until(d).days === 1 ? say('Tomorrow') : capital(name(d, { weekday: 'long', day: 'numeric', month: 'long' })))}</h3><ul>${l.slice(0, 12).map((e) => line(e, d)).join('')}</ul>`,
        )
        .join('');
    const heads = Array.from({ length: 7 }, (_, i) => `<span>${esc(name(start.add({ days: i }), { weekday: 'narrow' }))}</span>`).join('');
    return `<div class="agenda"><div class="month"><header><h2>${esc(capital(name(month, { month: 'long', year: 'numeric' })))}</h2><button class="turn" data-turn="-1"${`${month}` > earliest() ? '' : ' disabled'} aria-label="${esc(say('Previous month'))}">${icon('back', 16, 2)}</button><button class="turn" data-turn="1" aria-label="${esc(say('Next month'))}">${icon('next', 16, 2)}</button></header><div class="days"><div class="heads" aria-hidden="true">${heads}</div>${cells}</div></div><div class="list"><div class="scroll">${list || `<p class="hint">${esc(say(emptiness() || (picked ? 'Nothing planned that day' : 'Nothing planned')))}</p>`}</div><button class="quiet" data-do="manage">${esc(say('Calendars'))}</button></div></div>`;
  };
  const calendarsSheet = () => {
    const list = data.calendars
      .map(
        (c, i) =>
          `<li data-hue="${i % HUES.length}"><i></i><b>${esc(c.name)}</b><span>${esc(c.failed ? say('Not answering') : c.host)}</span><button class="turn" data-drop="${c.id}" aria-label="${esc(say('Remove {}', c.name))}">${icon('x', 14, 2)}</button></li>`,
      )
      .join('');
    return `<header><h2>${esc(say('Calendars'))}</h2>${data.calendars.length ? `<button class="quiet" data-do="back">${esc(say('Done'))}</button>` : ''}</header>${list ? `<ul class="mine">${list}</ul>` : ''}<form class="ask"><input autocomplete="off" spellcheck="false" maxlength="2048" placeholder="${esc(say('Paste the address of a calendar'))}" aria-label="${esc(say('Paste the address of a calendar'))}"><button>${esc(say('Add'))}</button></form><p class="wrong" role="alert"></p><dl class="hint"><dt>Google</dt><dd>${esc(say('In Google Calendar on a computer, open the settings of your calendar and copy its “Secret address in iCal format”.'))}</dd><dt>iCloud</dt><dd>${esc(say('In the Calendar app, share your calendar, turn on “Public calendar” and copy the link. Anyone who has that link can read the calendar.'))}</dd></dl><p class="hint">${esc(say('AERO keeps this address encrypted on this computer, and only reads the calendar.'))}</p>${data.calendars.length ? `<button class="switch" role="switch" aria-checked="${data.discreet}" data-do="discreet"><span>${esc(say('Hide the titles on the home page'))}</span><i></i></button>` : ''}`;
  };
  const refused = (why) => {
    const box = sheets.get('calendar').querySelector('.wrong');
    if (!box) return;
    box.textContent = say(
      {
        offline: 'This calendar didn’t answer. Check your connection.',
        full: 'You already have as many calendars as AERO can show.',
        known: 'This calendar is already here.',
        large: 'This calendar is too large for AERO.',
      }[why] ??
        'That isn’t the address of a calendar',
    );
    sheets.get('calendar').querySelector('.ask button').disabled = false;
    settleSheet();
    wake();
  };

  // --- Les deux

  const furnishSheet = () => {
    if (!opened) return;
    const sheet = sheets.get(opened),
      html = opened === 'weather' ? weatherSheet() : calendarSheet(),
      active = sheet.contains(document.activeElement) && document.activeElement;
    // Une saisie en cours ne se laisse pas effacer.
    if (active?.matches?.('input') && active.value && written.get(sheet)?.includes('class="ask"') && html.includes('class="ask"')) return;
    const at = active && [...sheet.querySelectorAll('button, input, a')].indexOf(active);
    sheet.setAttribute('aria-label', say(opened === 'weather' ? 'Weather' : 'Calendar'));
    if (!write(sheet, html)) return;
    sheet.querySelectorAll('[data-hue]').forEach((e) => e.style.setProperty('--hue', HUES[e.dataset.hue]));
    if (active) (sheet.querySelectorAll('button, input, a')[at] ?? sheet.querySelector('input, button'))?.focus({ preventScroll: true });
  };
  const tellWidgets = () => {
    if (data.private) return;
    eventsKey = `${data.events.length} ${JSON.stringify(data.events)}`;
    const { city } = data,
      w = coming();
    if (data.widgets.includes('weather')) {
      const ok = city && w && !w.failed;
      face(
        'weather',
        glyph(ok ? w.code : 2, ok ? w.day : true, 34),
        ok ? `${degrees(w.temp)} ${skyWord(w.code)}` : city ? city.name : say('Weather'),
        ok ? `${city.name}, ${degrees(w.days[0][1])} / ${degrees(w.days[0][2])}` : say(!city ? 'Choose a city' : w ? 'Not available right now' : 'Asking…'),
      );
    }
    if (data.widgets.includes('calendar')) calendarFace();
    if (opened) {
      // L'agenda demandé est arrivé : son adresse quitte le champ.
      if (data.calendars.length > owned) sheets.get('calendar').querySelector('.ask')?.reset();
      furnishSheet();
      settleSheet();
    }
    owned = data.calendars.length;
  };
  const again = (focus) => {
    written.delete(sheets.get(opened));
    furnishSheet();
    settleSheet();
    if (focus) sheets.get(opened).querySelector(focus)?.focus({ preventScroll: true });
    wake();
  };
  for (const [id, sheet] of sheets) {
    sheet.addEventListener('click', (e) => {
      const b = e.target.closest('button, a');
      if (!b || b.matches('a')) return;
      const { do: act, city, drop: gone, turn: way, day: chosen } = b.dataset;
      if (act === 'manage' || act === 'back') {
        managing = act === 'manage';
        again(managing ? 'input' : '.quiet');
      } else if (act === 'discreet') {
        data.discreet = !data.discreet;
        save();
        tellWidgets();
        again('.switch');
      } else if (city) {
        const { name, lat, lon } = b.parentElement.found[city];
        data.city = { name, lat, lon };
        data.weather = null;
        managing = false;
        send('city', JSON.stringify(data.city));
        tellWidgets();
        again('.quiet');
      } else if (gone) {
        send('calendar-drop', gone);
        data.calendars = data.calendars.filter((c) => c.id !== +gone);
        again('input');
      } else if (way) {
        month = month.add({ months: +way });
        picked = null;
        again(`[data-turn="${way}"]:enabled, [data-turn="1"]`);
      } else if (chosen) {
        const d = Temporal.PlainDate.from(chosen);
        picked = picked?.equals(d) ? null : d;
        if (chosen >= earliest()) month = d.with({ day: 1 });
        again(`[data-day="${chosen}"]`);
      }
    });
    sheet.addEventListener('submit', (e) => {
      e.preventDefault();
      const [input, button] = e.target,
        value = input.value.trim();
      if (id === 'weather') {
        // La liste affichée peut être celle d'un nom encore incomplet.
        const list = sheet.querySelector('.found'),
          first = list.wanted === value && list.querySelector('[data-city]');
        clearTimeout(asking);
        if (first) first.click();
        else if (value.length > 1) seek(value);
      } else if (value) {
        sheet.querySelector('.wrong').textContent = '';
        button.disabled = true;
        send('calendar-add', value);
      }
    });
    // Les jours se parcourent aux flèches.
    sheet.addEventListener('keydown', (e) => {
      const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 }[e.key],
        from = e.target.dataset?.day;
      if (!step || !from) return;
      e.preventDefault();
      const d = Temporal.PlainDate.from(from).add({ days: step });
      if (!sheet.querySelector(`[data-day="${d}"]`)) {
        if (`${d}` < earliest()) return;
        month = d.with({ day: 1 });
        again();
      }
      sheet.querySelector(`[data-day="${d}"]`)?.focus({ preventScroll: true });
    });
  }

  // ------------------------------------------------------------------------ Une image

  // Personne ne touche à rien : le vent tombe, puis plus rien ne se calcule.
  const AWAKE = 180_000,
    FADE = 4_000;
  let frame = 0,
    last = 0,
    touched = 0,
    parked = false,
    seenAt = null,
    wheel = 0,
    notch = 0,
    course = 0,
    grip = null,
    slow = 0,
    mixed = 1, // où en était le fondu entre deux paysages
    inkTo = null;
  // `calm` : la caméra est posée, le paysage peut se peindre en avance.
  const draw = (calm, fast) => {
    if (!calm) turning = 0;
    const view = framing(s.cam.x + s.land.x * (1 - s.back.x), s.back.x, wind),
      blur = clamp((Math.abs(s.cam.v) * JOURNEY - 0.5) * 0.022, 0, 0.09) * (1 - s.back.x),
      { inks, veil: target } = inkAt(s.cam.x),
      k = turning ? smooth((performance.now() - turning) / 900) : clamp(s.tone.x);
    veil =
      k < 0.998
        ? Object.fromEntries(Object.entries(target).map(([part, v]) => [part, blend(veilFrom[part], v, k)]))
        : target;
    // Changer d'encre repeint tous les textes : en route, seulement pour passer du clair au foncé.
    const there = settled(s.cam),
      soon = still() || parked ? 1 : 0.16;
    inkTo = inks[0];
    faceInk = blend(faceInk ?? inkTo, inkTo, soon);
    glassTint = blend(glassTint, glassTo, soon);
    if (s.open.x > 0 || panes[3].on) unfold();
    if (s.ask.x || s.ask.to) stretch();
    // Dans un voyage tracé d'avance, l'encre change une fois, à mi-chemin (`half`).
    if (!trip?.anims) ['--ink-high', '--ink-low'].forEach((name, i) => {
      if (there || (put[name] === 'rgb(255 255 255)') !== (inks[i][0] === 255)) style(name, css(inks[i]));
    });
    if (scene && trip) {
      heights(scenery(view, 0));
      compose(view, 0, mixed);
    } else if (scene) {
      // D'abord une image à la fois, puis de loin en loin.
      if (calm && plates.length && (toPaint.length || stale())) {
        if (!toPaint.length) renew();
        if (!ready() || band === 0) paint();
      }
      const rest = calm && band === 0 && free() && !s.ask.x && !bare;
      const values = () => {
        retone();
        return scenery(view, s.back.x, { blur });
      };
      mixed = turning ? melt(values) : calm ? slice(values) : whole(values(), fast) ?? 1;
      if (rest) dress();
      if (rest && !rehearsal && ready()) rehearse(scenery(view, 0));
      compose(view, s.back.x, mixed);
      if (calm && band === bands) {
        scene.shots.push(scene.shots.shift()); // la prochaine devient celle où l'on va
        band = 0;
        alone = false;
        mixed = 0;
      }
    } else retone();
    if (trip) return; // les images et les textes ont leur trajet
    if (seenAt !== s.cam.x || !settled(s.back) || !settled(s.rise, 2e-3)) follow((seenAt = s.cam.x));
  };
  // Les tons du ciel qui change, au rythme des paysages.
  const retone = () => {
    if (tone === toneTo) return;
    if (settled(s.tone, 2e-3)) {
      tone = toneTo;
      lightFrom = null;
      redo();
    } else {
      tone = new Float32Array(toneTo.length);
      for (let i = 0; i < tone.length; i++) tone[i] = mix(toneFrom[i], toneTo[i], s.tone.x);
    }
    if (scene) pour(scene.maps[TONES], tone);
  };
  const away = (a, b, most) => !!a && !!b && a.some((x, i) => Math.abs(x - b[i]) > most);
  const loop = () => {
    frame ||= requestAnimationFrame(tick);
  };
  // Le temps qui passe : le vent, les nuages, ce qui tombe.
  const blow = (dt, quiet, t) => {
    const gale = breeze(),
      { rain, snow, storm } = outlook();
    // Un voyage tracé d'avance l'est aussi pour le balancement de la caméra, qui suit le vent.
    if (!trip?.anims) wind += dt * quiet * (0.15 + 1.7 * gale) * (1 + 3 * s.gust.x);
    drift += dt * quiet * heading() * (0.0009 + 0.0062 * gale) * (1 + 4 * s.gust.x);
    falls += dt;
    // Au réveil, l'averse revient peu à peu.
    falling = rain || snow || lightNow?.sky[1] || lightNow?.sky[2] ? Math.min(quiet, falling + dt / 1.5) : 1;
    pile = clamp(pile + (snow ? dt / 80 : -dt / 6), 0, 1);
    // L'orage : un éclair de temps en temps, jamais une suite.
    if (storm && quiet && t > bolt.next) bolt = { at: bolt.next && performance.now(), x: mix(-0.7, 0.9, Math.random()), next: t + 7_000 + 15_000 * Math.random() };
  };
  const tick = (t) => {
    frame = 0;
    const gone = last ? (t - last) / 1000 : 1 / 60,
      quiet = clamp((touched + AWAKE - performance.now()) / FADE);
    if (wheel && performance.now() - wheel > 130 && !grip) {
      wheel = 0;
      go(nearest(s.cam.to + course * 0.05));
    }
    const hand = wheel || grip?.x;
    if (hand && (trip || free())) trip ? seize() : open();
    if (bare || trip) {
      bare = clamp(bare + Math.min(0.05, gone) / (trip ? 0.12 : -0.26));
      if (!bare && !trip) road.classList.remove('on');
    }
    if (trip?.anims) {
      const dt = Math.min(0.05, gone);
      last = t;
      // Ce qui n'est pas dans le trajet continue.
      s.gust.to = Math.max(0, s.gust.to - dt * 1.6);
      for (const key of ['mist', 'gust']) advance(s[key], PACE[key], dt);
      blow(dt, quiet, t);
      [s.cam.x, s.cam.v, , , s.rise.x, s.rise.v, s.land.x, s.land.v] = at();
      draw();
      return loop();
    }
    // La caméra se déplace : chaque image demande un paysage entier. Suivre le pointeur, non.
    const moves = !settled(s.cam) || !settled(s.back) || !settled(s.rise, 2e-3) || !settled(s.dive, 1e-3) || !settled(s.land, 4e-4) || !!grip || !!wheel,
      busy =
        moves ||
        bare ||
        toRead.length ||
        toPaint.length ||
        !settled(s.tone, 1e-3) ||
        tone !== toneTo ||
        !settled(s.px, 2e-3) ||
        !settled(s.py, 2e-3) ||
        !settled(s.mist, 1e-3) ||
        !settled(s.open, 1e-3) ||
        !settled(s.ask, 0.2) ||
        // Le verre et l'heure n'ont pas fini de changer d'encre : les textes, eux, l'ont déjà fait.
        away(glassTint, glassTo, 0.004) ||
        away(faceInk, inkTo, 1) ||
        turning ||
        s.gust.x > 0.02;
    last = t;
    // Le rythme de l'écran : son image la plus courte, qu'une seule image en avance ne fausse pas.
    if (gone > 0.004 && gone < 0.05) beat = gone < beat ? mix(beat, gone, 0.2) : mix(beat, gone, 0.004);
    // Sans mesure de la carte graphique, ce sont les images en retard qui parlent.
    if (moves && !cost) {
      slow = gone > 1.5 * beat ? slow + 1 : Math.max(0, slow - 0.25);
      if (slow > 3) [quality, slow] = [Math.max(0.5, quality * 0.85), 0];
    }
    const dt = still() ? 9 : Math.min(0.05, gone);
    s.rise.to = still() ? 0 : clamp((Math.abs(s.cam.v) - 0.04) * 2.2); // on décolle, on survole, on se pose
    for (const key in s) advance(s[key], key === 'cam' && (grip || wheel) ? 6 : PACE[key], dt); // sous le doigt, le paysage suit sans retard
    if (s.dive.to && s.dive.x > 0.9) s.dive.to = 0;
    if (s.gust.to) s.gust.to = Math.max(0, s.gust.to - dt * 1.6);
    if (!still()) blow(dt, quiet, t);
    if (trip) {
      Object.assign(trip, lean()); // à la main, le pointeur bouge aussi
      pose();
      draw();
      return loop();
    }
    if (toRead.length) readNext();
    draw(!moves && !still() && (busy || quiet > 0), moves && !still());
    if (busy || (quiet && !still() && scene)) loop();
    else last = 0;
  };
  const wake = () => {
    touched = performance.now();
    if (!parked && !document.hidden) loop();
  };
  const size = () => {
    W = main.clientWidth || 1;
    H = main.clientHeight || 1;
    large = W / H;
    fit = Math.min(1, WIDE / large);
    ratio = Math.min(devicePixelRatio, 2) * (devicePixelRatio >= 2 ? 0.75 : 1);
    const [w, h] = [W, H].map((x) => Math.max(1, Math.round(x * ratio)));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
  };
  let resized = 0;
  const resize = () => {
    strip();
    size();
    measure();
    if (editing) arrange();
    draw();
    wake(); // tout de suite : une toile qui change de taille se vide
    clearTimeout(resized);
    resized = setTimeout(async () => {
      marks();
      tellSky();
      await layers(scene);
      lay();
      wake();
    }, 220);
  };

  // ------------------------------------------------------------------------ La personnalisation : la caméra recule, les dossiers pendent sous leur endroit

  const studio = make(
      `<div class="studio" inert><div class="settings" role="group"></div><div class="columns"></div><div class="below"><button class="new">${icon('folder')}<span></span></button><button class="new" hidden><span></span></button></div></div>`,
    ),
    [settings, columns, { children: below }] = studio.children,
    [fresh, regret] = below;
  const picker = make(
      '<div class="picker" popover><form><input autocomplete="off" spellcheck="false" maxlength="2048"><button></button></form><p class="wrong" role="alert"></p><div class="known"></div></div>',
    ),
    [asked, wrong, known] = picker.children;
  main.append(studio, picker);

  const brief = (url) => url.length <= 2048; // au-delà, un favori ne se range pas dans un dossier
  const save = () => {
    clearTimeout(noted);
    noted = 0;
    send(
      'home',
      `${data.turn} ` +
        JSON.stringify({
          places: data.places.map(({ id, name, at, sites }) => ({
            id,
            name,
            at,
            sites: sites.filter(brief),
          })),
          often: data.often,
          start: data.start,
          last: data.last,
          wind: data.wind,
          sky: data.sky,
          widgets: data.widgets,
          land: data.land,
          discreet: data.discreet,
        }),
    );
  };
  const keep = (places) => {
    data.places = places;
    save();
    refresh();
  };
  const change = (id, values) => keep(data.places.map((d) => (d.id === id ? { ...d, ...values } : d)));
  const place = (id) => data.places.find((d) => d.id === id);
  const refresh = () => {
    arrive();
    furnish();
    situate();
    lay();
    s.cam.to = stops[now].at;
    if (editing) s.cam.x = s.cam.to;
    marks();
    arrange();
    wake();
  };

  const group = (label, html, role = 'group') =>
    `<div><span>${esc(label)}</span><div class="set" role="${role}" aria-label="${esc(label)}">${html}</div></div>`;
  const choice = (key, options, value) =>
    `<div class="pick">${options.map(([v, name]) => `<button role="radio" aria-checked="${v === value}" data-${key}="${esc(v)}">${esc(name)}</button>`).join('')}</div>`;
  const furnishSettings = () => {
    const html = [
      group(
        say('Landscape'),
        [
          ['coast', say('Coast')],
          ['roofs', say('Rooftops')],
          ['forest', say('Forest')],
          ['peaks', say('Peaks')],
        ]
          .map(
            ([key, name]) =>
              `<button class="spot" role="radio" aria-checked="${key === data.land}" data-land="${key}"><img alt="" src="/${key}-vue.avif" width="84" height="50" draggable="false"><span>${esc(name)}</span></button>`,
          )
          .join(''),
        'radiogroup',
      ),
      group(
        say('Colour'),
        data.accents
          .map(
            ([hex, name, on]) =>
              `<button class="dot" role="radio" aria-checked="${on}" aria-label="${esc(say(name))}" data-accent="${esc(hex)}"></button>`,
          )
          .join(''),
        'radiogroup',
      ),
      group(
        say('Appearance'),
        choice(
          'look', // `data-theme` recolorerait le bouton lui-même
          [
            ['light', say('Light')],
            ['dark', say('Dark')],
            ['system', say('System')],
          ],
          data.theme,
        ),
        'radiogroup',
      ),
      group(
        say('Sky'),
        choice(
          'heaven',
          [
            ['time', say('Follows the time')],
            ['theme', say('Follows the appearance')],
          ],
          data.sky,
        ),
        'radiogroup',
      ),
      group(
        say('Widgets'),
        [
          ['weather', say('Weather')],
          ['calendar', say('Calendar')],
        ]
          .map(
            ([id, name]) =>
              `<button class="switch" role="switch" aria-checked="${data.widgets.includes(id)}" data-widget="${id}"><span>${esc(name)}</span><i></i></button>`,
          )
          .join(''),
      ),
      group(
        say('New tabs open'),
        choice(
          'start',
          [
            ['', say('Where you left off')],
            ['here', say('Always at the same place')],
          ],
          data.start ? 'here' : '',
        ),
        'radiogroup',
      ),
      `<label><span>${esc(say('Wind'))}</span><input type="range" min="0" max="100"></label>`,
      `<div><button class="switch" role="switch" aria-checked="${data.often}" data-often><span>${esc(say('Often-opened sites'))}</span><i></i></button>${data.hidden ? `<button class="again" data-unhide>${esc(say('Show the hidden sites again'))}</button>` : ''}</div>`,
    ].join('');
    const at = [...settings.querySelectorAll('button, input')].indexOf(document.activeElement);
    if (!write(settings, html)) return;
    settings.querySelectorAll('.dot').forEach((b) => b.style.setProperty('--dot', b.dataset.accent));
    const slider = settings.querySelector('input'),
      track = () => slider.style.setProperty('--at', `${slider.value}%`);
    slider.value = data.wind;
    track();
    slider.oninput = () => {
      data.wind = +slider.value;
      track();
      s.gust.to = 0.3;
      save();
      wake();
    };
    if (at >= 0) settings.querySelectorAll('button, input')[at]?.focus({ preventScroll: true });
  };
  settings.addEventListener('click', ({ target }) => {
    const b = target.closest('button');
    if (!b) return;
    const { accent, look, heaven, land, widget, start: open, often, unhide } = b.dataset;
    if (accent) send('accent', accent);
    else if (land) {
      if (land === data.land) return;
      data.land = land;
      save();
      furnishSettings();
      start().catch(give);
    } else if (heaven) {
      data.sky = heaven;
      save();
      recolour(true);
      marks();
      tellSky();
      furnishSettings();
      wake();
    } else if (widget) {
      data.widgets = data.widgets.includes(widget)
        ? data.widgets.filter((w) => w !== widget)
        : ['weather', 'calendar'].filter((w) => w === widget || data.widgets.includes(w));
      save();
      measure();
      tellWidgets();
      furnishSettings();
      wake();
    }
    else if (look) send('theme', look);
    else if (unhide !== undefined) send('unhide');
    else if (open !== undefined) {
      data.start = open && (data.start || stops[now].id);
      save();
      arrange();
    } else if (often !== undefined) {
      data.often = !data.often;
      save();
      furnishSettings();
    }
  });
  // Un choix se parcourt aux flèches.
  settings.addEventListener('keydown', (e) => {
    const all = [...(e.target.closest('[role=radiogroup]')?.querySelectorAll('[role=radio]') ?? [])],
      way = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!way || !all.length) return;
    e.preventDefault();
    const next = all[(all.indexOf(e.target) + way + all.length) % all.length];
    next.focus();
    next.click();
  });

  // De l'abscisse du voyage à celle de la page, caméra reculée.
  const across = (u) => (0.5 + ((u - 0.5) * JOURNEY) / (JOURNEY + 1.25)) * W,
    along = (x) => ((x / W - 0.5) * (JOURNEY + 1.25)) / JOURNEY + 0.5;
  const often = (d) => d.id === 'often',
    own = (d) => !often(d) && d.id !== 'favourites';
  const chip = (d, url) => {
    const { name, tile } = site(url),
      [does, sign, kind] = often(d)
        ? [say('Stop suggesting {}', name), 'eye-off', 'mute']
        : [say('Remove {}', name), 'x', 'drop'];
    return `<div class="chip" data-url="${esc(url)}"><button class="hold" aria-label="${esc(name)}" title="${esc(name)}">${tile}</button><button class="${kind}" aria-label="${esc(does)}" title="${esc(does)}">${icon(sign, 12, 2.25)}</button></div>`;
  };
  const columnOf = (id) => [...columns.children].find((e) => e.dataset.id === id);
  let naming = null, // termine la saisie d'un nom
    lost = null; // dernier dossier supprimé
  const arrange = () => {
    if (!editing) return;
    if (naming) return naming(true);
    furnishSettings();
    fresh.hidden = stops.length >= MOST;
    fresh.lastElementChild.textContent = say('New folder');
    regret.hidden = fresh.hidden || !lost;
    regret.lastElementChild.textContent = lost ? say('Bring back {}', lost.name) : '';
    const html = stops
      .map((d) => {
        const [add, here, off] = [
            say('Add a site to {}', d.name),
            say('Open new tabs here'),
            say('Remove this folder'),
          ].map(esc),
          plus =
            often(d) || d.sites.length >= limit(d.id)
              ? ''
              : `<button class="plus" aria-label="${add}" title="${add}">${icon('plus', 18, 2)}</button>`;
        return `<section class="column" data-id="${esc(d.id)}" aria-label="${esc(d.name)}"><button class="name" title="${esc(say('Drag to move, click to rename'))}">${esc(d.name)}</button><div class="chips${often(d) ? '' : ' sorts'}">${d.sites
          .slice(0, MOST_SITES)
          .map((url) => chip(d, url))
          .join(
            '',
          )}${plus}</div><div class="acts"><button class="tool home" aria-label="${here}" title="${here}">${icon('house')}</button>${own(d) ? `<button class="tool off" aria-label="${off}" title="${off}">${icon('x')}</button>` : ''}</div></section>`;
      })
      .join('');
    // Le clavier reste sur le même bouton, ou au plus près.
    const active = document.activeElement,
      from = columns.contains(active) && active.closest('.column'),
      rank = [...columns.children].indexOf(from),
      { url } = (from && active.closest('.chip')?.dataset) || {};
    if (write(columns, html) && from) {
      // D'un dossier supprimé, il passe au nom du suivant.
      const own = columnOf(from.dataset.id),
        column = own ?? columns.children[Math.min(rank, columns.children.length - 1)],
        chip = [...column.querySelectorAll('.chip')].find((e) => e.dataset.url === url),
        same = `.${[...active.classList].join('.')}`;
      (
        chip?.querySelector(same) ??
        (own && column.querySelector(url ? '.plus' : same)) ??
        column.querySelector('.name')
      ).focus({ preventScroll: true });
    }
    const step = Math.min(...stops.map((d, i) => (i ? across(d.at) - across(stops[i - 1].at) : W * 0.2))),
      wide = Math.min(184, step - 8),
      per = wide < 64 ? 1 : wide < 104 ? 2 : 3,
      gap = wide < 140 ? 6 : 10,
      air = Math.min(80, H * 0.1);
    far = Math.max(0.36, (settings.offsetHeight + air) / H);
    const top = Math.round(H * (far + 0.15 * Math.min(1, H / 720))),
      lines = Math.max(...stops.map((d) => Math.ceil((Math.min(d.sites.length, MOST_SITES) + 1) / per))),
      // Tient en largeur, et en hauteur tant que les pastilles restent assez grandes ; sinon, on défile.
      chipSize = Math.floor(
        clamp(Math.min(wide / per - gap, Math.max(34, (H - top - 168) / lines - gap)), 20, 46),
      );
    for (const [k, v] of Object.entries({
      column: `${wide}px`,
      s: `${chipSize}px`,
      gap: `${gap}px`,
      per,
      title: `${clamp(Math.round(wide * 0.105), 12, 20)}px`,
      top: `${top}px`,
    }))
      studio.style.setProperty(`--${k}`, v);
    for (const d of stops) {
      const e = columnOf(d.id);
      if (!e.classList.contains('held')) e.style.translate = `${across(d.at)}px 0`;
      e.querySelector('.home').setAttribute('aria-pressed', String(data.start === d.id));
    }
    studio.toggleAttribute('data-fixed', !!data.start);
    columns.classList.toggle(
      'long',
      Math.max(...[...columns.children].map((e) => e.offsetHeight)) > columns.clientHeight,
    );
  };

  // Glisser à la souris ou au doigt. `begin` peut rendre `false` ; un appui sans mouvement finit par `end(false)`.
  const drag = (el, { begin, move, end }) =>
    el.addEventListener('pointerdown', (e) => {
      if (e.button || begin(e) === false) return;
      let moved = false;
      const follows = (m) => {
        const dx = m.clientX - e.clientX,
          dy = m.clientY - e.clientY;
        if (!moved && Math.hypot(dx, dy) < 4) return;
        if (!moved) {
          moved = true;
          el.setPointerCapture(e.pointerId);
        }
        move(dx, m);
      };
      const stop = () => {
        for (const [type, f] of [
          ['pointermove', follows],
          ['pointerup', stop],
          ['pointercancel', stop],
        ])
          removeEventListener(type, f);
        end(moved);
        if (moved) {
          const mute = (c) => {
            c.stopPropagation();
            c.preventDefault();
          };
          addEventListener('click', mute, { capture: true, once: true });
          setTimeout(() => removeEventListener('click', mute, { capture: true }));
        }
        if (late && !sending) take();
      };
      for (const [type, f] of [
        ['pointermove', follows],
        ['pointerup', stop],
        ['pointercancel', stop],
      ])
        addEventListener(type, f);
    });

  // Un dossier change d'endroit : ses voisins lui font place.
  let held = null;
  drag(columns, {
    begin(e) {
      const name = e.target.closest('button.name');
      if (!name) return false;
      const column = name.parentElement;
      held = {
        column,
        id: column.dataset.id,
        x: across(stops.find((d) => d.id === column.dataset.id).at),
        list: null,
      };
    },
    move(dx) {
      const { column, id } = held,
        at = clamp(along(held.x + dx), -0.01, 1.01), // au-delà du bord : avant le premier, après le dernier
        list = stops.map((d) => (d.id === id ? { ...d, at } : d));
      column.classList.add('held');
      column.style.translate = `${across(clamp(at))}px 0`;
      held.list = spread(
        list,
        list.find((d) => d.id === id),
      );
      for (const d of held.list) if (d.id !== id) columnOf(d.id).style.translate = `${across(d.at)}px 0`;
    },
    end(moved) {
      const { column, id, list } = held;
      held = null;
      column.classList.remove('held');
      if (moved && list) settle(list);
      else if (!moved) rename(id);
    },
  });
  const settle = (list) =>
    keep(data.places.map((d) => ({ ...d, at: list.find((x) => x.id === d.id)?.at ?? d.at })));
  let pressed = false;
  for (const type of ['pointerdown', 'pointerup', 'pointercancel'])
    addEventListener(type, () => (pressed = type === 'pointerdown'), true);
  const rename = (id) => {
    naming?.(true);
    const input = make('<input class="name" maxlength="40">');
    input.value = place(id).name;
    input.setAttribute('aria-label', say('Name of the folder'));
    columnOf(id).querySelector('.name').replaceWith(input);
    input.focus();
    input.select();
    const finish = (naming = (ok) => {
      if (naming !== finish) return;
      naming = null;
      written.delete(columns);
      const name = input.value.replace(/\p{Cc}+/gu, ' ').trim();
      if (ok && name && name !== place(id)?.name) change(id, { name });
      else arrange();
      if (late && !sending) take();
    });
    // Le clic qui quitte le champ doit d'abord trouver sa cible : les colonnes sont ensuite réécrites.
    input.onblur = () => {
      if (!pressed) return finish(true);
      for (const type of ['pointerup', 'pointercancel'])
        addEventListener(type, () => setTimeout(finish, 0, true), { once: true });
    };
    input.onkeydown = (e) => {
      e.stopPropagation();
      if (e.key === 'Enter') finish(true);
      if (e.key === 'Escape') finish(false);
    };
  };
  const discard = (id) => {
    if (!own({ id })) return;
    lost = place(id);
    for (const key of ['start', 'last']) if (data[key] === id) data[key] = '';
    keep(data.places.filter((d) => d.id !== id));
  };
  regret.onclick = () => {
    const { id } = lost;
    keep([...data.places, lost]);
    lost = null;
    arrange();
    columnOf(id).querySelector('.name').focus({ preventScroll: true });
  };
  fresh.onclick = () => {
    const at = [0, ...stops.map((d) => d.at), 1],
      i = at.slice(1).reduce((m, u, j) => (u - at[j] > at[m + 1] - at[m] ? j : m), 0),
      id = `d${Date.now().toString(36)}`; // au plus large
    keep([...data.places, { id, name: say('New folder'), at: (at[i] + at[i + 1]) / 2, sites: [] }]);
    rename(id);
  };

  // Ranger les sites à la souris ou aux flèches, d'un dossier à l'autre.
  const boxes = () => [...columns.querySelectorAll('.sorts')],
    chips = (box) => [...box.querySelectorAll('.chip')],
    room = (box) => chips(box).length < limit(box.parentElement.dataset.id);
  const spot = (e) => {
    const p = e.offsetParent.getBoundingClientRect();
    return { x: p.x + e.offsetLeft, y: p.y + e.offsetTop, w: e.offsetWidth, h: e.offsetHeight };
  }; // sans ses animations en cours
  let carried = null,
    hand = null;
  const glide = (e, x, y, ms) =>
    e.animate([{ translate: `${x}px ${y}px` }, { translate: '0 0' }], {
      duration: still() ? 0 : ms,
      easing: 'cubic-bezier(.2,.8,.2,1)',
    });
  const shuffle = (act) => {
    const was = boxes()
      .flatMap(chips)
      .map((e) => [e, e.getBoundingClientRect()]);
    act();
    for (const [e, a] of was)
      if (e !== carried && e.isConnected) {
        const b = spot(e);
        if (Math.abs(a.x - b.x) + Math.abs(a.y - b.y) > 0.5) glide(e, a.x - b.x, a.y - b.y, 280);
      }
  };
  drag(columns, {
    begin(e) {
      const c = e.target.closest('.sorts .chip');
      if (!c || e.target.closest('.drop') || !brief(c.dataset.url)) return false;
      const p = spot(c);
      hand = { c, x: e.clientX - p.x, y: e.clientY - p.y };
    },
    move(_, e) {
      const c = (carried = hand.c);
      c.classList.add('held');
      const away = (b) => {
        const r = b.getBoundingClientRect();
        return Math.hypot(
          Math.max(r.x - e.clientX, 0, e.clientX - r.right),
          Math.max(r.y - e.clientY, 0, e.clientY - r.bottom),
        );
      };
      const into = boxes()
          .filter((b) => b.contains(c) || room(b))
          .sort((a, b) => away(a) - away(b))[0],
        rest = chips(into).filter((x) => x !== c),
        next =
          rest.find((x) => {
            const p = spot(x);
            return e.clientY < p.y || (e.clientY <= p.y + p.h && e.clientX < p.x + p.w / 2);
          }) ?? into.querySelector('.plus');
      if (c.nextElementSibling !== next || c.parentElement !== into)
        shuffle(() => into.insertBefore(c, next));
      const p = spot(c);
      c.style.translate = `${e.clientX - hand.x - p.x}px ${e.clientY - hand.y - p.y}px`;
    },
    end(moved) {
      if (!moved || !carried) return;
      const c = carried,
        from = c.getBoundingClientRect();
      c.style.translate = '';
      c.classList.remove('held');
      carried = null;
      const p = spot(c);
      glide(c, from.x - p.x, from.y - p.y, 300);
      sorted();
    },
  });
  // Relit l'ordre dans la page. Les favoris sont ceux de la barre latérale : AERO les range lui-même.
  const sorted = () => {
    const read = Object.fromEntries(
        [...columns.children].map((c) => [
          c.dataset.id,
          [
            ...new Set(
              [...c.querySelectorAll('.chip')]
                .map((e) => e.dataset.url)
                .concat(place(c.dataset.id).sites.slice(MOST_SITES)),
            ),
          ],
        ]),
      ),
      was = place('favourites').sites,
      fav = read.favourites;
    for (const url of was) if (!fav.includes(url)) send('unstar', url);
    const order = was.filter((url) => fav.includes(url));
    for (const url of fav)
      if (!was.includes(url)) {
        send('star', url);
        order.push(url);
      }
    fav.forEach((url, i) => {
      if (order[i] !== url) {
        order.splice(order.indexOf(url), 1);
        order.splice(i, 0, url);
        send('place', `${i} ${url}`);
      }
    });
    written.delete(columns);
    keep(data.places.map((d) => (often(d) ? d : { ...d, sites: read[d.id] ?? d.sites })));
  };
  // Avant de retirer un site : le clavier passe au voisin, sans quitter le dossier.
  const leave = (c) => {
    const near = [c.nextElementSibling, c.previousElementSibling].find((e) => e?.matches('.chip'));
    if (c.contains(document.activeElement))
      (
        near?.firstElementChild ??
        c.parentElement.querySelector('.plus') ??
        c.closest('.column').querySelector('.name')
      ).focus({ preventScroll: true });
  };
  const drop = (c) => {
    leave(c);
    shuffle(() => c.remove());
    sorted();
  };
  const mute = (c) => {
    const { url } = c.dataset;
    leave(c);
    send('hide', url);
    data.hidden++;
    data.places = data.places
      .map((d) => (often(d) ? { ...d, sites: d.sites.filter((x) => x !== url) } : d))
      .filter((d) => !often(d) || d.sites.length);
    refresh();
  };

  // Ajouter un site : une adresse, ou l'un de ceux qu'AERO connaît déjà.
  let into = '';
  const offer = () => {
    const words = asked[0].value.trim().toLowerCase(),
      taken = place(into)?.sites ?? [];
    known.innerHTML = data.known
      .filter(
        (url) =>
          !taken.includes(url) && (!words || `${site(url).name} ${host(url)}`.toLowerCase().includes(words)),
      )
      .map(
        (url) =>
          `<button data-url="${esc(url)}">${site(url).tile}<span>${esc(site(url).name)}</span></button>`,
      )
      .join('');
  };
  const propose = (button) => {
    into = button.closest('.column').dataset.id;
    asked.reset();
    wrong.textContent = '';
    picker.setAttribute('aria-label', button.title);
    asked[0].placeholder = say('Address of a site');
    asked[0].setAttribute('aria-label', say('Address of a site'));
    asked[1].textContent = say('Add');
    offer();
    picker.showPopover();
    const a = button.getBoundingClientRect(),
      p = picker.getBoundingClientRect(),
      under = a.bottom + 10 + p.height < H;
    picker.style.left = `${clamp(a.left + a.width / 2 - p.width / 2, 12, W - p.width - 12)}px`;
    picker.style.top = `${under ? a.bottom + 10 : Math.max(12, a.top - p.height - 10)}px`;
    asked[0].focus();
  };
  const add = (url) => {
    picker.hidePopover();
    take(); // un autre onglet a pu ranger l'accueil pendant ce choix
    const d = place(into);
    if (!d || d.sites.includes(url)) return;
    if (into === 'favourites') send('star', url);
    change(into, { sites: [...d.sites, url] });
  };
  asked[0].addEventListener('input', () => {
    wrong.textContent = '';
    offer();
  });
  asked.addEventListener('submit', (e) => {
    e.preventDefault();
    const typed = asked[0].value.trim(),
      only = known.children;
    if (only.length === 1 && !typed.includes('.')) return add(only[0].dataset.url);
    let url = null;
    try {
      url = new URL(/^https?:\/\//i.test(typed) ? typed : `https://${typed}`);
    } catch {}
    if (
      url &&
      /^https?:$/.test(url.protocol) &&
      host(url).includes('.') &&
      !/\s/.test(typed) &&
      brief(url.href)
    )
      add(url.href);
    else wrong.textContent = say('That address isn’t valid');
  });
  known.addEventListener('click', (e) => {
    const b = e.target.closest('button');
    if (b) add(b.dataset.url);
  });

  columns.addEventListener('click', (e) => {
    const b = e.target.closest('button'),
      id = b?.closest('.column').dataset.id,
      c = b?.closest('.chip');
    if (!b) return;
    if (b.matches('.drop')) drop(c);
    else if (b.matches('.mute')) mute(c);
    else if (b.matches('.plus')) propose(b);
    else if (b.matches('.off')) discard(id);
    else if (b.matches('.name') && !e.detail)
      rename(id); // un lecteur d'écran l'active sans pointeur
    else if (b.matches('.home')) {
      data.start = id;
      save();
      arrange();
    }
  });
  columns.addEventListener('keydown', (e) => {
    const c = e.target.closest('.chip'),
      way = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[e.key],
      gone = e.key === 'Delete' || e.key === 'Backspace';
    if (c) {
      if (gone) {
        e.preventDefault();
        return c.querySelector('.mute') ? mute(c) : drop(c);
      }
      if (!way || c.querySelector('.mute')) return;
      e.preventDefault();
      if (!brief(c.dataset.url)) return;
      const next = way < 0 ? c.previousElementSibling : c.nextElementSibling;
      let act = () => (way < 0 ? next.before(c) : next.after(c));
      if (!next?.matches('.chip')) {
        // Au bout du dossier : le suivant qui a de la place, par le côté d'où l'on vient.
        const list = boxes();
        let at = list.indexOf(c.parentElement) + way;
        while (list[at] && !room(list[at])) at += way;
        if (!list[at]) return;
        act = () => (way < 0 ? list[at].querySelector('.plus').before(c) : list[at].prepend(c));
      }
      shuffle(act);
      c.firstElementChild.focus({ preventScroll: true }); // déplacé, il l'a perdu
      sorted();
    } else if (e.target.matches('button.name')) {
      const { id } = e.target.closest('.column').dataset,
        i = stops.findIndex((d) => d.id === id),
        other = stops[i + (way ?? 0)];
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        rename(id);
      } else if (way && other) {
        e.preventDefault();
        settle(
          stops.map((d) =>
            d.id === id ? { ...d, at: other.at } : d.id === other.id ? { ...d, at: stops[i].at } : d,
          ),
        );
      }
    }
  });

  const edit = (on) => {
    if (on === editing) return;
    arrive();
    editing = on;
    s.back.to = +on;
    root.toggleAttribute('data-editing', on);
    day.inert = on;
    studio.inert = !on;
    label();
    lost = null;
    lay();
    if (on) {
      refine();
      arrange();
    } else if (picker.matches(':popover-open')) picker.hidePopover();
    plain();
    tellSky();
    wake();
    if (late) take();
  };
  const label = () => {
    tune.lastElementChild.textContent = tune.ariaLabel = say(editing ? 'Done' : 'Customise');
    glaze(); // il a changé de largeur
  };
  tune.onclick = () => edit(!editing);

  // ------------------------------------------------------------------------ Les gestes

  names.addEventListener('click', (e) => {
    const b = e.target.closest('.place');
    if (b) go(+b.dataset.i);
  });
  rows.addEventListener('click', (e) => {
    const link = e.target.closest('.site');
    if (!link || e.defaultPrevented) return;
    if (link.matches('.more')) {
      shelves[now].page++;
      measure();
      return wake();
    }
    if (e.ctrlKey || e.shiftKey || e.metaKey) return;
    if (noted) save();
    if (still()) return;
    s.dive.to = 1;
    link.firstElementChild.animate([{}, { scale: 1.16, offset: 0.4 }, {}], {
      duration: 620,
      easing: 'cubic-bezier(.3,.7,.3,1)',
    });
    wake();
  });
  addEventListener(
    'wheel',
    (e) => {
      if (e.ctrlKey || editing || s.ask.to || e.target.closest?.('.sheet')) return; // un panneau défile seul, et la recherche ouverte tient au paysage
      e.preventDefault();
      const d = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
      if (!d) return;
      if (still() || (!wheel && Math.abs(d) >= 90)) {
        if (performance.now() - notch > 70) {
          notch = performance.now();
          go(now + Math.sign(d));
        }
        return;
      } // un cran de molette : l'endroit suivant
      course = Math.sign(d);
      s.cam.to = clamp(s.cam.to + (d * 1.5) / (JOURNEY * H), -slack() * 0.6, 1 + slack() * 0.6);
      wheel = performance.now();
      wake();
    },
    { passive: false },
  );
  const slack = () => clamp((WIDE / 2 + 0.1 - Math.min(large, WIDE) / 2) / JOURNEY - 0.008, 0.004, 0.05); // au-delà, rien n'est peint
  drag(canvas, {
    begin() {
      if (editing) return false;
      grip = { cam: s.cam.to, x: 0, at: performance.now(), v: 0 };
    },
    move(dx, e) {
      canvas.classList.add('held');
      grip.v = mix(grip.v, (dx - grip.x) / Math.max(1, e.timeStamp - grip.at), 0.4);
      grip.x = dx;
      grip.at = e.timeStamp;
      s.cam.to = clamp(grip.cam - dx / (JOURNEY * H), -slack(), 1 + slack());
      wake();
    },
    end(moved) {
      const { cam, x, v } = grip;
      grip = null;
      canvas.classList.remove('held');
      if (!moved) return;
      const from = nearest(cam),
        to = nearest(clamp(s.cam.to - (v * 260) / (JOURNEY * H)));
      go(to === from && Math.abs(x) > 70 ? from - Math.sign(x) : to);
    },
  });
  addEventListener(
    'pointermove',
    (e) => {
      if (!still()) {
        s.px.to = (e.clientX / W) * 2 - 1;
        s.py.to = (e.clientY / H) * 2 - 1;
      }
      wake();
    },
    { passive: true },
  );
  root.addEventListener('pointerleave', () => {
    s.px.to = s.py.to = 0;
  });
  addEventListener('keydown', (e) => {
    wake();
    if (e.key === 'Escape') {
      if (document.querySelector(':popover-open')) return;
      if (editing) {
        edit(false);
        tune.focus();
      }
      return;
    }
    if (editing || e.target.closest?.('input, .sheet') || e.ctrlKey || e.metaKey || e.altKey) return;
    const to = {
        ArrowLeft: now - 1,
        ArrowRight: now + 1,
        PageUp: now - 1,
        PageDown: now + 1,
        Home: 0,
        End: stops.length,
      }[e.key],
      link = e.target.closest?.('.site'),
      row = () => [...shelves[now].e.querySelectorAll('.site:not([hidden])')],
      reach = (el) => el?.focus({ preventScroll: true });
    if (link && e.key === 'ArrowUp') reach(labels[now]);
    else if (!link && e.key === 'ArrowDown') reach(row()[0]);
    else if (link && (e.key === 'ArrowLeft' || e.key === 'ArrowRight'))
      reach(row()[row().indexOf(link) + (e.key === 'ArrowLeft' ? -1 : 1)]);
    else if (to != null) {
      go(to);
      if (e.target.closest?.('.place')) reach(labels[now]);
      else if (link) reach(row()[0] ?? labels[now]);
    } else if (e.key.length === 1 && e.key !== ' ') {
      send('type', e.key);
    } // écrire n'importe où, c'est chercher
    else return;
    e.preventDefault();
  });

  // ------------------------------------------------------------------------ Ce que dit AERO

  const sign = (d) =>
    JSON.stringify([
      d.places.map(({ id, name, at, sites }) => [id, name, at, sites]),
      d.sites,
      d.french,
      d.words,
    ]);
  // Pendant un geste, une saisie ou une suite de demandes, la mise à jour attend : elle déferait ce qu'on fait.
  const busy = () =>
    sending ||
    answering ||
    trip ||
    held ||
    carried ||
    grip ||
    columns.querySelector('input.name') ||
    picker.matches(':popover-open');
  const take = () => {
    if (!late || busy()) return;
    const next = late;
    late = null;
    home.update(next);
  };
  picker.addEventListener('toggle', (e) => {
    if (e.newState === 'closed') take();
  });
  // La page d'avance s'ouvrira où l'on s'est arrêté, dans un autre onglet peut-être.
  const park = () => {
    const there = stops.findIndex((d) => d.id === (data.start || data.last));
    if (there >= 0 && there !== now) {
      now = there;
      situate();
      s.cam.to = stops[now].at;
      marks();
      plain();
    }
    s.cam.x = s.cam.to;
    s.cam.v = 0;
    // Et déjà dans les bonnes couleurs.
    tone = toneTo;
    lightFrom = null;
    s.tone.x = 1;
    s.tone.v = 0;
    if (scene) pour(scene.maps[TONES], tone);
  };
  const home = (window.home = {
    update(next) {
      // D'avance, personne n'y touche encore.
      if (busy() && !parked) {
        late = next;
        return;
      }
      late = null; // plus ancienne que celle-ci
      const was = data;
      data = next;
      if (was.still !== next.still) lay();
      if (was.search !== next.search) {
        const at = make(next.search);
        search.replaceWith(at);
        search = at;
        measure();
      }
      if (sign(was) !== sign(next)) {
        tellTime();
        refresh();
      }
      // Une page cachée laisse finir celle où l'on choisit.
      if (was.land !== next.land) {
        clearTimeout(moving);
        moving = setTimeout(catchUp, parked || document.hidden ? 4000 : 0);
      }
      const looks = (d) => JSON.stringify([d.dark, d.colour, d.sky, d.city, d.weather?.code, Math.round((d.weather?.cover ?? 0) / 10)]);
      if (looks(was) !== looks(next)) {
        recolour(true);
        marks();
        tellSky();
      }
      if (`${was.widgets}` !== `${next.widgets}`) measure();
      tellWidgets();
      label();
      arrange();
      wake();
    },
    // La page d'avance attend sous le bord de la fenêtre, déjà peinte : elle ne calcule plus rien, et ne garde
    // qu'une image du paysage sur trois.
    rest() {
      arrive();
      parked = true;
      lay();
      alone = true;
      for (const one of scene ? [scene.shots[0], scene.shots[2]] : []) {
        // La toile d'abord : tant qu'elle tient l'image, sa mémoire n'est pas rendue.
        gl.deleteFramebuffer(one.frame);
        gl.deleteTexture(one.map ?? null);
        one.frame = gl.createFramebuffer();
        one.map = null;
        one.wide = 0;
      }
      layers(scene);
      cancelAnimationFrame(frame);
      frame = last = 0;
      park();
      tellSky(true);
      approach();
      readAll();
      draw();
    },
    // `at` : le dernier endroit et le tour, si seuls eux ont changé depuis.
    wake(at) {
      Object.assign(data, at);
      if (parked) park();
      parked = false;
      catchUp();
      layers(scene).then(() => {
        if (plates.length) renew(); // peintes d'après le demi-paysage de la page au repos
        turning || draw();
      });
      lay();
      minutes();
      tellSky(true);
      wake();
    },
    // La barre d'AERO s'ouvre à la place du champ, haute de `tall` px : son verre est celui d'ici.
    field(tall) {
      if (tall) {
        arrive();
        if (opened) sheets.get(opened).hidePopover();
        search.querySelector(':focus')?.blur(); // le clavier est dans la barre
      }
      s.mist.to = +(tall > 0);
      s.ask.to = tall ? tall - search.offsetHeight : 0;
      if (still()) s.ask.x = s.ask.to;
      search.classList.toggle('asked', tall > 0);
      sought = tall && search.offsetTop + tall > names.offsetTop - 6;
      yields();
      wake();
    },
    cities,
    calendar: refused,
    gust() {
      if (!still()) s.gust.to = Math.min(0.9, s.gust.to + 0.35);
      wake();
    }, // chaque frappe est un coup de vent
  });

  // ------------------------------------------------------------------------ Premier regard

  const approach = () => {
    s.land.x = still() ? 0 : now ? -0.055 : 0.055;
    s.land.v = 0;
  };
  size();
  tellTime();
  label();
  furnish();
  tellWidgets();
  frost();
  situate();
  s.cam.x = s.cam.to = stops[now].at;
  marks();
  plain();
  draw();
  shown = Math.floor(Date.now() / 60_000);
  setTimeout(everyMinute, 60_050 - (Date.now() % 60_000));
  if (gl) canvas.addEventListener('webglcontextrestored', () => start().catch(give));
  // Sans carte graphique, le dégradé reste : tout le reste de la page marche.
  const give = (error) => {
    console.warn('paysage', error);
    brewing = null;
    if (!scene) return tellSky();
    // L'ancien reste, et redevient le choix : sinon chaque nouvel onglet échouerait à son tour.
    if (country.key === data.land) return;
    data.land = country.key;
    save();
    furnishSettings();
  };
  if (gl) start().catch(give);
  else tellSky();
  calm.addEventListener('change', () => {
    lay();
    wake();
  });
  new ResizeObserver(resize).observe(main);
  // La fenêtre passe sur un écran plus fin, sans changer de taille.
  const sharpen = () =>
    matchMedia(`(resolution: ${devicePixelRatio}dppx)`).addEventListener('change', () => (resize(), sharpen()), { once: true });
  sharpen();
  document.addEventListener('visibilitychange', () => {
    clearTimeout(leaving);
    if (document.hidden) {
      arrive();
      cancelAnimationFrame(frame);
      frame = last = 0;
      leaving = setTimeout(release, REST);
    } else {
      regain();
      catchUp();
      minutes(true);
      tellSky(true);
      wake();
    }
  });
  // Retour en arrière depuis un site : la page n'a pas été quittée, seulement rangée.
  addEventListener('pageshow', (e) => {
    if (e.persisted) {
      s.dive.x = s.dive.to = 0;
      flush();
      minutes(true);
      tellSky(true);
      wake();
    }
  });
  requestAnimationFrame(() => requestAnimationFrame(() => day.classList.add('live')));
})();
