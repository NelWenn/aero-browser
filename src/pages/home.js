// Page Nouvel onglet : un paysage plus large que l'écran, de la mer à l'aube aux hauts plateaux du
// soir. Chaque dossier de sites y a son endroit, et la caméra voyage de l'un à l'autre.
//
// `SCENE` (home.glsl) met en couleur cinq plans peints d'avance par `outils/panorama`. Les données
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

  // AERO intercepte l'adresse demandée (`actions`). Une demande à la fois : la suivante effacerait
  // la précédente. D'un même réglage, seul le dernier état compte.
  const queue = [],
    LATEST = ['home', 'sky', 'theme', 'accent'];
  let sending = 0,
    late = null;
  const send = (action, value = '') => {
    if (action !== 'sky') late = null; // elle ne sait rien de ce changement ; AERO va répondre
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
    if (next) location.href = `?do=${next[0]}&key=${data.key}&v=${encodeURIComponent(next[1])}`;
    sending = next ? setTimeout(flush, 90) : 0;
    if (!next && late) setTimeout(take, 60);
  };
  // Un site s'ouvre : toute demande interromprait son chargement.
  const hush = () => {
    clearTimeout(sending);
    sending = setTimeout(flush, 4000);
  };

  // ------------------------------------------------------------------------ Le paysage

  // Toutes ses longueurs sont en hauteurs de page : il ne change pas quand la fenêtre s'élargit.
  // `outils/panorama/peindre.mjs` a peint les plans avec les mêmes nombres.
  const JOURNEY = 5.2,
    HORIZON = 0.55,
    WIDE = 2.4;
  // Un plan : sa distance, son bas et son haut dans la page, la largeur de son image et sa finesse, en
  // points par hauteur de page.
  const LAYERS = [
    [6, 0, 0.6, 8190, 1050],
    [13, 0.28, 0.68, 6300, 1260],
    [25, 0.38, 0.76, 4848, 1260],
    [43, 0.44, 0.8, 4190, 1260],
    [86, 0.48, 0.84, 3733, 1260],
  ].map(([z, low, high, wide, dots], i) => {
    const f = 6 / z;
    return {
      name: `plan-${i}`,
      f,
      wide,
      dots,
      box: [-WIDE / 2 - 0.1, low, JOURNEY * f + WIDE + 0.2, high - low],
    };
  });

  // Les tons du voyage, en six étapes de la mer aux plateaux, de jour puis de nuit. `sky` : de
  // l'horizon vers le haut.
  const TONES = [
    {
      sky: [
        ['FFC79E', 'FFD0A6', 'FFD3A6', 'F6E4CE', 'DDE8F0', 'FFAE7C'],
        ['F5B2A6', 'F4C4B2', 'F4CAAC', 'DFE4E6', 'C0D6EA', 'E8857A'],
        ['B2A4D2', 'A8B8DE', 'ABC1DE', 'A0C2E4', '8FB7E3', '855A98'],
        ['5F86C8', '6092CE', '6699CE', '659BD5', '6096D3', '434D8C'],
      ],
      sun: ['FFC08C', 'FFDDB4', 'FFDFB4', 'FFEBD0', 'FFF3E2', 'FFBC92'],
      bright: [2.1, 2.3, 2.4, 2.4, 2.4, 2.7],
      shade: ['8E86BC', '8FA3D2', '9D90BC', '92A4CC', '84A4DC', '6A5EA6'],
      dim: 0.84,
      air: ['F5CAB6', 'F0CDBC', 'F1CFB4', 'DEE2E2', 'C9DBEC', 'DE8A7C'],
      sea: ['3F7898', '2C7E9C', '3A86A0', '4A8AA0', '4A8AA0', '5A5A90'],
      shoal: ['7CC4C4', '74CCC8', '7CCCC4', '7CCCC4', '7CCCC4', '9C90B0'],
      glow: ['FFEBCB', 'FFEFD4', 'FFEDCB', 'FFFAF0', 'FFFFFF', 'FFBE92'],
      disc: Array(6).fill('FFFCF4'),
      foam: ['FFF6F0', 'FFFFFF', 'FFFFFF', 'FFFFFF', 'FFFFFF', 'FFFFFF'],
      ground: ['23536E', '2F5569', '3E5663', '4B545E', '52505D', '57485C'],
    },
    {
      sky: [
        ['41558A', '3A5088', '404C7C', '38507E', '304A7E', '6A4C7E'],
        ['2A3D70', '263C70', '2E3A6A', '263C6A', '22386A', '40346C'],
        ['16264F', '152650', '1A2650', '162A50', '142850', '22214F'],
        ['0A122C', '0A142F', '0C132E', '0A152F', '0A1532', '0D112E'],
      ],
      sun: ['A9BEF0', 'A9C0F2', 'AEBEEC', 'A6C0F0', 'A4C2F4', 'B4B0E8'],
      bright: [0.62, 0.66, 0.68, 0.66, 0.66, 0.56],
      shade: ['2A3A72', '2A3E76', '2E3868', '2A3E70', '263E74', '3A3068'],
      dim: 0.72,
      air: ['33467C', '30467C', '343F6E', '2C426E', '283F70', '4A3C70'],
      sea: ['0A1A34', '0A2038', '0A2038', '0A2038', '0A2038', '141430'],
      shoal: ['1D4E74', '1E587A', '1E587A', '1E587A', '1E587A', '2A2E60'],
      glow: ['7E95CF', '7E95CF', '7F92C8', '7A92CC', '7690CC', 'B0809C'],
      disc: Array(6).fill('FBFAF2'),
      foam: ['8FB4DC', '9CC0E4', '9CC0E4', '9CC0E4', '9CC0E4', '9CC0E4'],
      ground: ['07142A', '0A1A30', '161C34', '121C2E', '0F1C2E', '15122C'],
    },
  ];
  // Du fond de l'eau à la neige : sable, herbe, lande, roche.
  const MATTER = [
    [0, '9C8A6C'],
    [0.1, 'A48A68'],
    [0.13, 'B4936C'],
    [0.2, 'E4B68A'],
    [0.34, 'F0CFA6'],
    [0.4, 'DCC78E'],
    [0.47, 'C6B473'],
    [0.58, '8E9A5C'],
    [0.7, '737552'],
    [0.78, '8E8174'],
    [0.88, 'AA9E96'],
    [0.95, 'C8CCD4'],
    [1, 'F4F7FC'],
  ];
  const COLS = 128,
    ROWS = 64,
    SIXTHS = [0, 0.2, 0.4, 0.6, 0.8, 1],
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
  // Le tableau des tons : une colonne par endroit du voyage, une rangée par usage (`home.glsl`).
  const palette = () => {
    const night = data.dark,
      T = TONES[+night],
      out = new Float32Array(COLS * ROWS * 4);
    const air = lab(linear(night ? data.colour.wing : data.colour.flap)),
      part = data.colour.blue ? 0.12 : 0.46,
      pull = night ? 0.55 : 0.8;
    // L'air prend la couleur choisie ; la clarté reste celle du lieu.
    const tinted = (c, k) => [c[0], mix(c[1], air[1] * pull, part * k), mix(c[2], air[2] * pull, part * k)];
    const lay = (row, col, c, force = 1) => {
      const v = unlab(c),
        n = (row * COLS + col) * 4;
      for (let j = 0; j < 3; j++) out[n + j] = v[j] * force;
      out[n + 3] = 1;
    };
    const read = (list) => list.map((hex) => lab(linear(`#${hex}`))),
      sky = T.sky.map(read),
      matter = read(MATTER.map(([, hex]) => hex)),
      at = MATTER.map(([x]) => x);
    const plain = [
      [40, 'sun', 0.35],
      [42, 'shade', 0.6],
      [44, 'air', 1],
      [46, 'sea', 0.7],
      [48, 'shoal', 0.5],
      [50, 'ground', 0.5],
      [54, 'glow', 0.45],
      [56, 'disc', 0],
      [58, 'foam', 0.2],
    ].map(([row, key, k]) => [row, key, read(T[key]), k]);
    for (let i = 0; i < COLS; i++) {
      const u = i / (COLS - 1),
        column = sky.map((e) => tinted(curve(SIXTHS, e, u), 1));
      for (let r = 0; r < 32; r++) lay(r, i, curve(HEIGHTS, column, 0.62 * (r / 31) ** (1 / 0.62)));
      for (const [row, key, c, k] of plain)
        for (const r of [row, row + 1])
          lay(
            r,
            i,
            tinted(curve(SIXTHS, c, u), k),
            key === 'sun'
              ? curve(
                  SIXTHS,
                  T.bright.map((x) => [x]),
                  u,
                )[0]
              : key === 'shade'
                ? T.dim
                : 1,
          );
      for (const r of [52, 53]) lay(r, i, curve(at, matter, u));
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
  // la hauteur en voyageant ; `mist` : la brume se lève derrière la recherche ; `gust` : une bourrasque ;
  // `dive` : elle plonge vers le site qu'on ouvre ; `land` : à l'ouverture, elle finit sa course sous
  // les yeux ; `px`, `py` : le regard suit le pointeur.
  const s = {
    cam: spring(),
    back: spring(),
    tone: spring(1),
    night: spring(+data.dark),
    px: spring(),
    py: spring(),
    mist: spring(),
    gust: spring(),
    dive: spring(),
    rise: spring(),
    land: spring(),
  };
  const PACE = {
    cam: 1.06,
    rise: 1.5,
    back: 0.85,
    tone: 0.7,
    night: 0.7,
    px: 0.8,
    py: 0.8,
    mist: 1.2,
    gust: 0.6,
    dive: 1.6,
    land: 0.62,
  };

  let W = 1,
    H = 1,
    large = 1.5,
    fit = 1; // page en px, sa largeur en hauteurs ; `fit` : ce qu'un écran très large recadre
  let far = 0.36; // horizon quand la caméra a reculé, depuis le haut
  // Ce que chaque plan montre, de près comme de loin : son abscisse au centre et sa largeur vue.
  const framing = (cam, back, t = 0) => {
    const sway = 0.012 * Math.sin(t * 0.19) + 0.007 * Math.sin(t * 0.11 + 1) - s.px.x * 0.02,
      dive = s.dive.x * (1 - back),
      z = (1 - 0.09 * dive) * fit ** (1 - back);
    const layer = (f) => {
      const full = (JOURNEY * f + (f === 1 ? 1.25 : Math.min(large, WIDE))) / large,
        k = full ** back,
        m = full === 1 ? back : (k - 1) / (full - 1);
      return [mix((cam * JOURNEY + sway) * f, (JOURNEY * f) / 2, m), k * z * (1 - 0.1 * dive * f)];
    };
    return {
      views: [...LAYERS.map((l) => layer(l.f)), layer(0.45)],
      hz: mix(HORIZON - s.py.x * 0.006, 1 - far, smooth(back)),
      zoom: z * 2.5 ** back,
    };
  };

  // ------------------------------------------------------------------------ La carte graphique

  const gl = canvas.getContext('webgl2', {
    alpha: false,
    antialias: false,
    depth: false,
    powerPreference: 'high-performance',
  });
  const SMALL = [150, 100]; // le même paysage en petit, où se lit la couleur des textes
  let scene = null,
    ratio = 1,
    quality = 1,
    density = 0;
  let tone = palette(),
    toneFrom = tone,
    toneTo = tone,
    wind = 0;
  const zones = { corner: [0, 0, 0, 0], foot: [0.4, 0.2] }; // où sont les textes : voiles et lecture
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
  const fill = (t, bitmap, small) => {
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, bitmap);
    bitmap.close();
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, small ? gl.LINEAR_MIPMAP_LINEAR : gl.LINEAR);
    if (small) gl.generateMipmap(gl.TEXTURE_2D);
  };
  const pour = (t, values) => {
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, COLS, ROWS, 0, gl.RGBA, gl.FLOAT, values);
  };
  const compile = async () => {
    const program = gl.createProgram(),
      later = gl.getExtension('KHR_parallel_shader_compile');
    for (const [kind, code] of [
      [
        gl.VERTEX_SHADER,
        '#version 300 es\nvoid main() { gl_Position = vec4(vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4. - 1., 0, 1); }',
      ],
      [gl.FRAGMENT_SHADER, SCENE],
    ]) {
      const shader = gl.createShader(kind);
      gl.shaderSource(shader, code);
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
    return program;
  };

  // Les plans à la finesse de cette fenêtre : plus grands, ils coûteraient de la mémoire pour rien.
  const layers = async (next) => {
    const wanted = canvas.height / fit;
    if (!next || Math.abs(wanted / density - 1) < 0.12) return;
    density = wanted;
    const most = gl.getParameter(gl.MAX_TEXTURE_SIZE);
    await Promise.all(
      LAYERS.map(async (l, i) => {
        const wide = Math.round(Math.min(l.wide, (l.wide * wanted) / l.dots, most)),
          bitmap = await image(l.name, wide < l.wide && wide);
        if (density !== wanted || next.lost) return bitmap.close();
        fill(next.maps[i], bitmap, i > 2 || editing); // l'eau reflète les deux derniers, flous
        next.fine[i] = i > 2 || editing;
      }),
    );
  };
  const refine = () =>
    scene?.fine.forEach((fine, i) => {
      if (fine) return;
      gl.bindTexture(gl.TEXTURE_2D, scene.maps[i]);
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      scene.fine[i] = true;
    });

  const start = async () => {
    if (!gl) return;
    const next = {
      maps: Array.from({ length: 8 }, (_, i) => texture(i > 4 && i < 7)),
      tones: texture(),
      fine: Array(5).fill(false),
      lost: false,
    };
    canvas.addEventListener(
      'webglcontextlost',
      (e) => {
        e.preventDefault();
        next.lost = true;
        scene = null;
        density = 0;
        root.classList.remove('seen');
        marks();
        wake();
      },
      { once: true },
    );
    pour(next.maps[7], tone);
    pour(next.tones, toneTo);
    const [program] = await Promise.all([
      compile(),
      layers(next),
      ...['bruit', 'nuages'].map(async (name, i) => fill(next.maps[5 + i], await image(name), true)),
    ]);
    if (next.lost) return;
    gl.useProgram(program);
    next.set = {};
    const PUT = {
      [gl.FLOAT]: 'uniform1fv',
      [gl.FLOAT_VEC2]: 'uniform2fv',
      [gl.FLOAT_VEC3]: 'uniform3fv',
      [gl.FLOAT_VEC4]: 'uniform4fv',
    };
    for (let i = 0; i < gl.getProgramParameter(program, gl.ACTIVE_UNIFORMS); i++) {
      const { name, type } = gl.getActiveUniform(program, i),
        at = gl.getUniformLocation(program, name),
        id = name.replace('[0]', '');
      if (type === gl.SAMPLER_2D)
        gl.uniform1i(
          at,
          ['u_p0', 'u_p1', 'u_p2', 'u_p3', 'u_p4', 'u_noise', 'u_clouds', 'u_tones'].indexOf(id),
        );
      else next.set[id] = (v) => gl[PUT[type]](at, typeof v === 'number' ? [v] : v);
    }
    next.set.u_box(LAYERS.flatMap((l) => l.box));
    next.small = { frame: gl.createFramebuffer(), map: texture() };
    gl.bindTexture(gl.TEXTURE_2D, next.small.map);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, ...SMALL, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.bindFramebuffer(gl.FRAMEBUFFER, next.small.frame);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, next.small.map, 0);
    scene = next;
    layers(next).then(draw); // la fenêtre a pu changer de taille entre-temps
    approach();
    marks();
    if (parked) readAll();
    draw();
    tellSky();
    root.classList.add('seen');
    wake();
  };

  // Peint dans la page, ou en petit pour y lire une couleur : `small` prend les tons où l'on va.
  const paint = (small, view, back, veil = { high: CLEAR, low: CLEAR }, t = 0, blur = 0) => {
    const { set, maps, tones } = scene,
      [w, h] = small ? SMALL : [canvas.width, canvas.height];
    gl.bindFramebuffer(gl.FRAMEBUFFER, small ? scene.small.frame : null);
    gl.viewport(0, 0, w, h);
    maps.forEach((map, i) => {
      gl.activeTexture(gl.TEXTURE0 + i);
      gl.bindTexture(gl.TEXTURE_2D, small && i === 7 ? tones : map);
    });
    gl.activeTexture(gl.TEXTURE0);
    const values = {
      u_res: [w, h],
      u_view: view.views.flat(),
      u_fine: scene.fine[0] ? Math.max(0, Math.log2(view.zoom * 1.25)) : 0,
      u_large: large,
      u_hz: view.hz,
      u_zoom: view.zoom,
      u_time: t,
      u_night: small ? s.night.to : s.night.x,
      u_mist: small ? 0 : s.mist.x,
      u_rise: small ? 0 : 0.085 * s.rise.x * (1 - back),
      u_blur: blur,
      u_back: back,
      u_wind: (0.25 + data.wind / 133) * !still() + s.gust.x,
      u_low: veil.low,
      u_high: veil.high,
      u_corner: zones.corner,
      u_foot: zones.foot,
    };
    for (const name in values) scene.set[name]?.(values[name]);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };

  // ------------------------------------------------------------------------ L'encre des textes

  const light = (p) =>
    0.2126 * toLinear(p[0] / 255) + 0.7152 * toLinear(p[1] / 255) + 0.0722 * toLinear(p[2] / 255);
  const css = (p) => `rgb(${p.map(Math.round).join(' ')})`;
  const contrast = (a, b) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
  // Encre claire ou foncée, et le voile le plus léger qui la rend nette. `favour` : ce qu'on accepte de
  // voile en plus pour garder le blanc.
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
      { ink: [255, 255, 255], veil: deep(0.8, 64), rank: 0.97 },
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
    return white.a <= dark.a + favour ? white : dark;
  };

  // Lue dans l'image à chaque endroit et entre eux, puis suivie pendant le voyage.
  let notes = [],
    toRead = [],
    veil = { high: CLEAR, low: CLEAR },
    veilFrom = veil;
  const box = (e) => {
    const r = e.getBoundingClientRect();
    return [r.left / W, r.top / H, r.right / W, r.bottom / H];
  };
  const note = (u) => {
    const [w, h] = SMALL;
    let at;
    if (scene) {
      const px = new Uint8Array(w * h * 4);
      paint(true, framing(u, 0), 0);
      gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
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
      high: ink(
        [
          [dots(zones.date), 4.7],
          [dots(zones.clock), 4.6],
        ],
        0.46,
      ),
      low: ink(
        [
          [dots(zones.names), 5],
          [dots(zones.labels), 5.2],
        ],
        0.22,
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
  };
  const readOne = () => {
    notes.push(note(toRead.pop()));
    notes.sort((a, b) => a.u - b.u);
  };
  const readAll = () => {
    while (toRead.length) readOne();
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
    return { inks: [close.high.ink, close.low.ink], veil: { high: mixed('high'), low: mixed('low') } };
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
    const line = back ? far : 1 - HORIZON;
    return (
      y < line
        ? tint(toneTo, climb((1 - HORIZON) * (1 - y / line)), u)
        : blend(tint(toneTo, 44, u), tint(toneTo, 50, u), smooth((y - line) / (back ? 0.1 : 0.3)))
    ).map(toSrgb);
  };
  const plain = () => {
    const steps = editing
      ? [0, far / 3, far * 0.7, far, far + 0.03, far + 0.06, far + 0.1, 1]
      : [0, 0.12, 0.24, 0.34, 0.41, 0.445, 0.455, 0.5, 0.6, 0.7, 0.8, 1];
    style(
      '--plain',
      `linear-gradient(${steps.map((y) => `${css(plainAt(s.cam.to, y))} ${y * 100}%`).join(',')})`,
    );
  };

  // La barre du haut prolonge le ciel de l'endroit où l'on va : même calcul que dans l'image.
  let told = '';
  const tellSky = (again) => {
    const back = s.back.to,
      view = framing(s.cam.to, back),
      e = (1 - view.hz) * view.zoom,
      [cx, cs] = view.views[0],
      [ax, as] = view.views[5],
      night = +data.dark,
      read = notes.find((n) => n.u === s.cam.to),
      note = read?.high,
      map = toneTo;
    const tones = Array.from({ length: 9 }, (_, i) => {
      const p = (i / 8 - 0.5) * large,
        u = clamp((cx + p * cs * mix(0.4, 1, back)) / JOURNEY),
        a = ax + p * as,
        dawn = Math.hypot(a - 0.34, (e - 0.1) * 1.15),
        dusk = Math.hypot((a - JOURNEY * 0.45 - 0.2) * 0.55, (e + 0.02) * 1.5);
      let c = scene
        ? tint(map, climb(e), mix(mix(u, smooth(u), back), 0.45, 0.75 * back * smooth((e - 0.08) / 0.42)))
        : tint(map, climb(1 - HORIZON), s.cam.to);
      if (scene)
        c = blend(
          blend(
            c,
            tint(map, 54, u),
            0.95 * (0.6 * Math.exp(-9 * dawn) + 0.4 * Math.exp(-3.2 * dawn)) * mix(1, 0.75, night),
          ),
          tint(map, 54, 1),
          mix(0.62, 0.26, night) * Math.exp(-2.6 * dusk),
        );
      c = c.map((x) => toSrgb(x * mix(1, 0.4, back)));
      const [x, y, dx, dy] = zones.corner; // le voile sous l'heure continue dans la barre
      return note && !back
        ? blend(
            c,
            note.veil,
            note.a *
              smooth(
                1 -
                  Math.hypot(Math.max(0, Math.abs((i / 8) * large - x) - dx), Math.max(0, 1 - y - dy)) / 0.55,
              ),
          )
        : c;
    });
    const l = tones.map(light),
      white = contrast(1, Math.max(...l)) > contrast(0.006, Math.min(...l));
    // Et les deux coins du bas, avec le voile qui y passe.
    let feet = [0, 1].map(() => plainAt(s.cam.to, 1));
    if (scene && read && !back) feet = read.feet.map((c) => blend(c, read.low.veil, read.low.a));
    else if (scene) {
      paint(true, view, back);
      feet = [0, SMALL[0] - 1].map((x) => {
        const px = new Uint8Array(4);
        gl.readPixels(x, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
        return [...px.subarray(0, 3)];
      });
    }
    const value = `${[...tones, ...feet].map((c) => c.map((x) => Math.round(x).toString(16).padStart(2, '0')).join('')).join('')}-${+white}`;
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
  main.append(day, tune);
  day.append(time, search, names, rows);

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
    const empty = (d) =>
      `<p class="none">${esc(say(d.id === 'favourites' ? 'Your favourite sites will appear here. Add some with Customise.' : 'This folder is empty. Add sites to it with Customise.'))}</p>`;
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

  // Place du champ : `pages::home::field` fait le même calcul, car la vraie barre s'ouvre dessus.
  const field = () => {
    const margin = clamp(W * 0.048, 24, 72),
      size = Math.round(clamp(H * 0.205, 96, 190)),
      top = clamp(H * 0.05, 20, 48);
    const tall = clamp(H * 0.025, 16, 21) * 0.7 + clamp(H * 0.022, 12, 20) + size * 0.7,
      room = W - 2 * margin - size * 2.4 - 48;
    const [x, y, w] =
      room >= 480
        ? [W - margin - Math.min(room, 640), top + tall / 2 - 28, Math.min(room, 640)]
        : [margin, top + tall + clamp(H * 0.045, 22, 40), Math.min(W - 2 * margin, 700)];
    return { x: Math.round(x), y: Math.round(y), w: Math.round(w), margin, size };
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
    for (const [k, v] of Object.entries({
      size,
      foot,
      tile,
      margin,
      deep,
      name: Math.round(clamp(Math.min(H * 0.086, W * 0.062), 38, 84)),
    }))
      style(`--${k}`, `${v}px`);
    Object.assign(search.style, { left: `${x}px`, top: `${y}px`, width: `${w}px` });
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
    const [x0, y0, x1, y1] = box(time),
      high = box(names);
    Object.assign(zones, {
      date: box(date),
      clock: box(clock),
      names: [0.04, high[1], 0.96, high[3]],
      labels: [0.12, 1 - (foot + deep - tile - 15) / H, 0.88, 1 - foot / H],
      corner: [((x0 + x1) / 2) * large, 1 - (y0 + y1) / 2, ((x1 - x0) / 2) * large, (y1 - y0) / 2],
      foot: [1 - high[1] + 0.13, 1 - (high[1] + high[3]) / 2 + 0.01],
    });
    seenAt = null;
  };
  // Les noms et les rangées suivent la caméra ; plus près que le sol, les sites filent plus vite.
  const follow = (cam) => {
    let i = stops.findIndex((d) => d.at > cam);
    if (i < 0) i = stops.length;
    i = clamp(i, 1, Math.max(1, stops.length - 1));
    const a = stops[i - 1],
      b = stops[i],
      step = b ? (axis[i] - axis[i - 1]) / (b.at - a.at) : W,
      where = (a ? axis[i - 1] : 0) + (cam - (a?.at ?? 0)) * step;
    const shown = 1 - smooth((s.back.x - 0.5) * 4),
      ground = (JOURNEY * H) / fit; // les textes du bas attendent que le sol soit revenu sous eux
    labels.forEach((n, j) => {
      const x = axis[j] - where,
        beside =
          Math.abs(x) /
          Math.max(1, x < 0 ? axis[j + 1] - axis[j] || W * 0.4 : axis[j] - axis[j - 1] || W * 0.4),
        k = mix(1, 0.42, smooth(beside)) * n.part;
      n.style.visibility = j !== now && Math.abs(x) - n.half * k > W / 2 ? 'hidden' : '';
      n.style.transform = `translate(${(x - n.half * k).toFixed(2)}px, 0) scale(${k.toFixed(4)})`;
      n.style.opacity = mix(1, 0.88, smooth(beside)).toFixed(3);
    });
    names.style.opacity = shown;
    const gap = Math.min(1, ...stops.slice(1).map((d, j) => d.at - stops[j].at)) * ground;
    shelves.forEach(({ e, all }, j) => {
      const x = (stops[j].at - cam) * ground,
        rest = Math.abs(x) < 0.3;
      e.style.visibility = j !== now && Math.abs(x) * 1.2 > W ? 'hidden' : '';
      if (e.style.visibility) return;
      e.style.transform = rest
        ? ''
        : `translate(${(x * 1.2).toFixed(2)}px, ${(s.rise.x * H * 0.05).toFixed(2)}px)`;
      e.style.opacity = (shown * (1 - smooth((Math.abs(x) / gap - 0.4) * 2))).toFixed(3);
      all.forEach((b, i) => {
        const r = i / Math.max(1, all.length - 1);
        b.style.transform = rest ? '' : `translate(${(x * 0.34 * (x > 0 ? r : 1 - r)).toFixed(2)}px, 0)`;
      });
    });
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
        save();
      }
    }
    tellSky();
    plain();
    wake();
  };
  const tellTime = () => {
    const d = new Date(),
      lang = data.french ? 'fr-FR' : 'en-GB',
      [h, m] = [d.getHours(), d.getMinutes()].map((n) => String(n).padStart(2, '0'));
    if (clock.dateTime !== `${h}:${m}`) {
      clock.dateTime = `${h}:${m}`;
      clock.innerHTML = `${h}<i>:</i>${m}`;
    }
    date.textContent = d
      .toLocaleDateString(lang, { weekday: 'long', day: 'numeric', month: 'long' })
      .replace(/^./, (c) => c.toUpperCase());
  };
  const minutes = () => {
    tellTime();
    setTimeout(minutes, 60_050 - (Date.now() % 60_000));
  };

  // ------------------------------------------------------------------------ Une image

  // Personne ne touche à rien : le vent tombe, puis plus rien ne se calcule.
  const AWAKE = 45_000,
    FADE = 4_000;
  let frame = 0,
    last = 0,
    touched = 0,
    drawn = 0,
    parked = false,
    seenAt = null,
    wheel = 0,
    notch = 0,
    course = 0,
    grip = null,
    slow = 0,
    lag = 0,
    first = 0,
    vain = false,
    due = false;
  const draw = () => {
    const view = framing(s.cam.x + s.land.x * (1 - s.back.x), s.back.x, wind),
      blur = clamp((Math.abs(s.cam.v) * JOURNEY - 0.5) * 0.022, 0, 0.09) * (1 - s.back.x),
      { inks, veil: target } = inkAt(s.cam.x),
      k = clamp(s.tone.x);
    veil =
      k < 0.998
        ? { high: blend(veilFrom.high, target.high, k), low: blend(veilFrom.low, target.low, k) }
        : target;
    // Changer d'encre repeint tous les textes : en route, seulement pour passer du clair au foncé.
    const there = settled(s.cam);
    ['--ink-high', '--ink-low'].forEach((name, i) => {
      if (there || (put[name] === 'rgb(255 255 255)') !== (inks[i][0] === 255)) style(name, css(inks[i]));
    });
    if (scene) paint(false, view, s.back.x, veil, wind, blur);
    if (seenAt !== s.cam.x || !settled(s.back) || !settled(s.rise, 2e-3)) follow((seenAt = s.cam.x));
  };
  const tick = (t) => {
    frame = 0;
    const gone = last ? (t - last) / 1000 : 1 / 60,
      quiet = clamp((touched + AWAKE - performance.now()) / FADE);
    const moves = !settled(s.cam) || !settled(s.back) || !settled(s.rise, 2e-3),
      busy =
        moves ||
        grip ||
        wheel ||
        toRead.length ||
        !settled(s.tone, 1e-3) ||
        !settled(s.px, 2e-3) ||
        !settled(s.py, 2e-3) ||
        !settled(s.dive, 1e-3) ||
        !settled(s.mist, 1e-3) ||
        !settled(s.land) ||
        s.gust.x > 0.02;
    if (!busy && t - drawn < 30 && !still()) {
      frame = requestAnimationFrame(tick);
      return;
    } // au repos, le vent se contente de trente images par seconde
    last = drawn = t;
    // L'ordinateur ne suit pas : moins de points, plutôt que des saccades.
    if (due && !moves) {
      due = false;
      size(); // une toile neuve retarde une image : pas en route
    }
    if (moves && scene && !due) {
      const late = gone > 0.024 && gone < 0.2;
      slow = late ? slow + 1 : Math.max(0, slow - 0.5);
      if (late) lag = mix(lag || gone, gone, 0.2);
      if (slow > 12 && !vain) {
        first ||= lag;
        if (quality > 0.5) quality *= 0.8;
        else if (lag > first * 0.9) {
          // Rien de gagné : c'est l'écran qui est lent, pas la carte.
          quality = 1;
          vain = true;
        }
        slow = 0;
        due = true;
      }
    }
    const dt = still() ? 9 : Math.min(0.05, gone);
    if (wheel && performance.now() - wheel > 130 && !grip) {
      wheel = 0;
      go(nearest(s.cam.to + course * 0.05));
    }
    s.rise.to = still() ? 0 : clamp((Math.abs(s.cam.v) - 0.04) * 2.2); // on décolle, on survole, on se pose
    for (const key in s) advance(s[key], key === 'cam' && (grip || wheel) ? 6 : PACE[key], dt); // sous le doigt, le paysage suit sans retard
    if (s.dive.to && s.dive.x > 0.9) s.dive.to = 0;
    if (s.gust.to) s.gust.to = Math.max(0, s.gust.to - dt * 1.6);
    if (!still()) wind += dt * quiet * (0.15 + 0.017 * data.wind) * (1 + 3 * s.gust.x);
    if (toRead.length) readOne();
    if (tone !== toneTo) {
      if (settled(s.tone, 2e-3)) tone = toneTo;
      else {
        tone = new Float32Array(toneTo.length);
        for (let i = 0; i < tone.length; i++) tone[i] = mix(toneFrom[i], toneTo[i], s.tone.x);
      }
      if (scene) pour(scene.maps[7], tone);
    }
    draw();
    if (busy || (quiet && !still() && scene)) frame = requestAnimationFrame(tick);
    else last = 0;
  };
  const wake = () => {
    touched = performance.now();
    if (!frame && !parked && !document.hidden) frame = requestAnimationFrame(tick);
  };
  const size = () => {
    W = main.clientWidth || 1;
    H = main.clientHeight || 1;
    large = W / H;
    fit = Math.min(1, WIDE / large);
    ratio = Math.min(devicePixelRatio, 2) * (devicePixelRatio >= 2 ? 0.75 : 1) * quality;
    const [w, h] = [W, H].map((x) => Math.max(1, Math.round(x * ratio)));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
  };
  let resized = 0;
  const resize = () => {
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
  const save = () =>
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
        }),
    );
  const keep = (places) => {
    data.places = places;
    save();
    refresh();
  };
  const change = (id, values) => keep(data.places.map((d) => (d.id === id ? { ...d, ...values } : d)));
  const place = (id) => data.places.find((d) => d.id === id);
  const refresh = () => {
    furnish();
    situate();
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
    const { accent, look, start: open, often, unhide } = b.dataset;
    if (accent) send('accent', accent);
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
    editing = on;
    s.back.to = +on;
    root.toggleAttribute('data-editing', on);
    day.inert = on;
    studio.inert = !on;
    label();
    lost = null;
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
    hush();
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
      if (e.ctrlKey || editing) return;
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
      if (picker.matches(':popover-open')) return;
      if (editing) {
        edit(false);
        tune.focus();
      }
      return;
    }
    if (editing || e.target.matches?.('input') || e.ctrlKey || e.metaKey || e.altKey) return;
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
    s.tone.x = 1;
    s.tone.v = 0;
    s.night.x = s.night.to;
    if (scene) pour(scene.maps[7], tone);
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
      if (was.dark !== next.dark || JSON.stringify(was.colour) !== JSON.stringify(next.colour)) {
        veilFrom = veil;
        toneFrom = tone;
        toneTo = palette();
        if (scene) pour(scene.tones, toneTo);
        tone = toneFrom.slice();
        s.tone.x = s.tone.v = 0;
        s.night.to = +next.dark;
        marks();
        plain();
        tellSky();
      }
      label();
      arrange();
      wake();
    },
    // La page d'avance attend sous le bord de la fenêtre, déjà peinte : elle ne calcule plus rien.
    rest() {
      parked = true;
      cancelAnimationFrame(frame);
      frame = last = 0;
      park();
      tellSky(true);
      approach();
      readAll();
      draw();
    },
    wake() {
      if (parked) park();
      parked = false;
      tellTime();
      tellSky(true);
      wake();
    },
    // La vraie barre s'ouvre ou se ferme sur le champ.
    field(open) {
      s.mist.to = +open;
      // La liste de suggestions la plus longue descend de 400 px sous le haut du champ.
      day.classList.toggle('yields', open && search.offsetTop + 400 > names.offsetTop);
      wake();
    },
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
  minutes();
  label();
  furnish();
  situate();
  s.cam.x = s.cam.to = stops[now].at;
  marks();
  plain();
  draw();
  if (gl) canvas.addEventListener('webglcontextrestored', () => start().catch(give));
  // Sans carte graphique, le dégradé reste : tout le reste de la page marche.
  const give = (error) => {
    console.warn('paysage', error);
    scene = null;
    tellSky();
  };
  if (gl) start().catch(give);
  else tellSky();
  new ResizeObserver(resize).observe(main);
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) {
      cancelAnimationFrame(frame);
      frame = last = 0;
    } else {
      tellTime();
      tellSky(true);
      wake();
    }
  });
  // Retour en arrière depuis un site : la page n'a pas été quittée, seulement rangée.
  addEventListener('pageshow', (e) => {
    if (e.persisted) {
      s.dive.x = s.dive.to = 0;
      clearTimeout(sending);
      flush();
      tellTime();
      tellSky(true);
      wake();
    }
  });
  requestAnimationFrame(() => requestAnimationFrame(() => day.classList.add('live')));
})();
