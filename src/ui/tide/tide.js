// La marée de l'accueil. Une seule image, de la première étape à la dernière : une encre coule sur du
// papier et enveloppe le logo, laissé en réserve. D'une étape à l'autre, le logo glisse et pousse
// vraiment le fluide ; l'axe du courant et la largeur de la bande tournent avec lui.
// `TIDE` (les passes de tide.glsl), `MARK` (le logo) et `SEAT` viennent de `pages::welcome`, l'encre,
// le grain et le vent de la feuille de style.
(() => {
  const root = document.documentElement, canvas = document.querySelector('.tide');
  const STEPS = ['hello', 'google', 'import', 'passwords', 'look', 'flight', 'ready'];
  const calm = matchMedia('(prefers-reduced-motion: reduce)');
  let frozen = calm.matches; // rien ne bouge, quelle que soit l'allure
  const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
  const mix = (a, b, t) => a + (b - a) * t;
  const io = (t) => { t = clamp(t); return t * t * t * (t * (6 * t - 15) + 10); };
  const lin = (hex) => [1, 3, 5].map((i) => { const c = parseInt(hex.slice(i, i + 2), 16) / 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; });
  // Une couleur, dite par la lumière que son encre retient.
  const absorb = (hex, force) => lin(hex).map((x) => -Math.log(Math.max(x, 0.0025)) * force);

  // Une composition par étape. `at` : place du logo dans la page (la première), ou dans ce que la
  // colonne laisse libre ; `size` : sa demi-taille au plus, en px, part de la hauteur, part de la
  // place libre. Puis le courant : vitesse, demi-largeur et décalage de la bande en tailles de logo,
  // angle d'arrivée, de combien il tourne en passant le logo.
  const POSES = {
    hello: { at: SEAT.slice(0, 2), size: SEAT.slice(2), jet: 400, half: 1.06, off: 0.42, angle: -0.42, bend: 0.55 },
    google: { at: [0.51, 0.45], size: [180, 0.225, 0.32], jet: 330, half: 1.00, off: 0.34, angle: -0.78, bend: 0.95 },
    import: { at: [0.50, 0.38], size: [170, 0.21, 0.30], jet: 420, half: 1.25, off: 0.28, angle: -1.30, bend: 1.15 },
    passwords: { at: [0.52, 0.49], size: [190, 0.24, 0.33], jet: 240, half: 0.85, off: 0.10, angle: -1.12, bend: 0.20 },
    look: { at: [0.50, 0.37], size: [190, 0.23, 0.33], jet: 380, half: 1.62, off: 0.80, angle: -1.04, bend: 0.75 },
    flight: { at: [0.46, 0.56], size: [210, 0.26, 0.38], jet: 620, half: 0.88, off: 0.12, angle: -0.10, bend: 0.06 },
    ready: { at: [0.50, 0.46], size: [230, 0.27, 0.40], jet: 400, half: 1.15, off: 0.84, angle: -0.60, bend: 0.72 },
  };
  // Du plus fin au plus léger : cellule du courant et point d'encre en px, tours de pression, points
  // par px à l'écran. Le premier est celui de la maquette ; la préparation se fait avec le dernier.
  const TIERS = [[3.9, 1.37, 30, 2], [4.6, 1.9, 20, 2], [6, 2.8, 14, 1.25]];
  const LAST = TIERS.length - 1;
  // Pression : de combien dépasser la correction des deux couleurs du damier, passe après passe. Avec
  // cette suite (Tchebychev), √n passes valent n tours simples ; la dernière étale ce qui reste.
  const over = (turns) => {
    const n = Math.ceil(Math.sqrt(turns)), r = 1 / (1 + (2 * n / turns) ** 2), w = [1, 1 / (1 - r / 2)];
    while (w.length < 2 * n - 2) w.push(1 / (1 - r * w.at(-1) / 4));
    return Array.from({ length: n }, (_, i) => (i < n - 1 ? w.slice(2 * i, 2 * i + 2) : [1, 0.5]));
  };
  const SLOW = 12; // ms par image au plus
  const SLICE = 8; // ms de carte d'affilée au plus, pendant la préparation
  const EDGE = [70, 75, 150, 130]; // ce que le calcul déborde de la page : gauche, haut, droite, bas
  const SURGE = 1.75; // durée d'une vague, en s

  const flat = () => root.dataset.flat !== undefined; // sans carte graphique
  const asked = () => { const s = new URLSearchParams(location.search).get('step'); return STEPS.includes(s) ? s : 'hello'; };
  const style = () => {
    const css = getComputedStyle(root), get = (name) => css.getPropertyValue(`--${name}`).trim(), force = +get('force');
    return { dyes: [...absorb(get('ink'), force), ...absorb(get('spark'), force), ...lin(get('flap'))], night: +(root.dataset.theme === 'dark'), grain: +get('grain'), wind: +get('wind'), done: +get('done') };
  };

  // ------------------------------------------------------------------------------- WebGL 2

  const gl = canvas.getContext('webgl2', { alpha: false, antialias: false, depth: false, powerPreference: 'high-performance' });
  // Une passe de tide.glsl. Les programmes se compilent tous en même temps ; chacun n'est attendu
  // qu'à son premier usage.
  const sections = Object.fromEntries(TIDE.split('//# ').slice(1).map((s) => { const at = s.indexOf('\n'), [name, outs = 1] = s.slice(0, at).split(' '); return [name, { outs, code: s.slice(at + 1) }]; }));
  const unfold = (name) => sections[name].code.replace(/^\/\/\+ (\w+)$/gm, (_, other) => unfold(other));
  // Une carte et ses passes. Chaque appel traverse jusqu'à un autre processus : on ne lui dit que ce
  // qui change d'une passe à la suivante. D'un tour de pression à l'autre, une cible et une texture.
  const press = (gl) => {
    const auto = {}, screen = { frame: null, size: [0, 0] }, bound = [];
    let using = null, drawn = null, wide = 0, tall = 0, unit = 0;
    const onto = (frame) => { if (drawn !== frame) gl.bindFramebuffer(gl.FRAMEBUFFER, drawn = frame); };
    const bind = (image) => { gl.bindTexture(gl.TEXTURE_2D, image); bound[unit] = image; };
    const pass = (name) => {
      const program = gl.createProgram(), head = `#version 300 es
precision highp float; precision highp int; precision highp sampler2D;
uniform float u_flip; vec2 frag; layout(location = 0) out vec4 o0; ${[1, 2].map((i) => (i < sections[name].outs ? `layout(location = ${i}) out vec4 o${i};` : '')).join('')}\n`;
      const tail = '\nvoid main() { frag = u_flip > 0. ? vec2(gl_FragCoord.x, u_flip - gl_FragCoord.y) : gl_FragCoord.xy; shade(); }';
      const full = '#version 300 es\nvoid main() { vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2); gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0); }';
      for (const [kind, source] of [[gl.VERTEX_SHADER, full], [gl.FRAGMENT_SHADER, head + unfold('common') + unfold(name) + tail]]) {
        const shader = gl.createShader(kind);
        gl.shaderSource(shader, source); gl.compileShader(shader); gl.attachShader(program, shader);
      }
      gl.linkProgram(program);
      let known = null;
      const use = () => { if (using !== program) gl.useProgram(using = program); };
      const read = () => {
        if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(`${name} : ${gl.getProgramInfoLog(program)} ${gl.getAttachedShaders(program).map((s) => gl.getShaderInfoLog(s))}`);
        use();
        let units = 0;
        known = Array.from({ length: gl.getProgramParameter(program, gl.ACTIVE_UNIFORMS) }, (_, i) => {
          const { name, type } = gl.getActiveUniform(program, i), at = gl.getUniformLocation(program, name), image = type === gl.SAMPLER_2D;
          const put = { [gl.FLOAT]: 'uniform1fv', [gl.FLOAT_VEC2]: 'uniform2fv', [gl.FLOAT_VEC3]: 'uniform3fv', [gl.FLOAT_VEC4]: 'uniform4fv' }[type];
          if (image) gl.uniform1i(at, units);
          return { name: name.replace('[0]', ''), at, put, unit: image ? units++ : -1, last: [] };
        });
      };
      // Dessine dans `target`, ou à l'écran si elle est nulle. Les valeurs de `own` passent avant
      // celles de `base`, communes à plusieurs passes, puis viennent celles de la carte.
      return (target, base, own = base) => {
        if (!known) read();
        const { frame, size } = target ?? screen;
        if (!target) [size[0], size[1]] = [gl.canvas.width, gl.canvas.height];
        const [w, h] = auto.u_res = size;
        auto.u_flip = target ? 0 : h;
        onto(frame);
        if (wide !== w || tall !== h) gl.viewport(0, 0, wide = w, tall = h);
        use();
        for (const one of known) {
          const { name, at, last } = one, value = own[name] ?? base[name] ?? auto[name];
          if (one.unit >= 0) {
            if (bound[one.unit] === (value ?? null)) continue;
            if (unit !== one.unit) gl.activeTexture(gl.TEXTURE0 + (unit = one.unit));
            bind(value ?? null);
          } else if (typeof value === 'number') {
            if (last[0] !== value) gl.uniform1f(at, last[0] = value);
          } else {
            let same = last.length;
            for (let i = 0; i < value.length; i++) if (last[i] !== value[i]) { last[i] = value[i]; same = 0; }
            if (!same) gl[one.put](at, value);
          }
        }
        // Tout est repeint : la carte n'a pas à recharger ce que la cible contenait.
        gl.invalidateFramebuffer(gl.FRAMEBUFFER, target?.points ?? [gl.COLOR]);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
      };
    };
    return { auto, onto, bind, pass };
  };
  const { auto, onto, bind, pass } = press(gl);
  const texture = (w, h, { full = false, sharp = false, slim = false } = {}, data = null) => {
    const made = gl.createTexture(), filter = sharp ? gl.NEAREST : gl.LINEAR;
    bind(made);
    gl.texImage2D(gl.TEXTURE_2D, 0, full ? gl.RGBA32F : slim ? gl.RG16F : gl.RGBA16F, w, h, 0, slim ? gl.RG : gl.RGBA, gl.FLOAT, data);
    for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, filter], [gl.TEXTURE_MAG_FILTER, filter], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
    return made;
  };
  const target = ([w, h], options = {}) => {
    const t = { w, h, size: [w, h], frame: gl.createFramebuffer(), images: Array.from({ length: options.count ?? 1 }, (_, i) => texture(w, h, { ...options, full: options.full?.[i] ?? options.full })) };
    onto(t.frame);
    t.images.forEach((image, i) => gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0 + i, gl.TEXTURE_2D, image, 0));
    gl.drawBuffers(t.points = t.images.map((_, i) => gl.COLOR_ATTACHMENT0 + i));
    [t.image, t.second] = t.images;
    return t;
  };
  const drop = (t) => { t.images.forEach((x) => gl.deleteTexture(x)); gl.deleteFramebuffer(t.frame); };
  // Deux cibles échangées à chaque usage : on lit `now`, on écrit `next`.
  const pair = (size, options) => ({ now: target(size, options), next: target(size, options), swap() { [this.now, this.next] = [this.next, this.now]; } });
  // La carte a fini ce qu'on lui a demandé. Attendre ne bloque rien, ni la page ni les autres programmes.
  const pause = () => scheduler.postTask(() => {});
  // Les minuteries d'une page cachée sont ralenties.
  const rest = async (ms) => {
    if (!document.hidden) return scheduler.postTask(() => {}, { delay: ms });
    for (const end = performance.now() + ms; performance.now() < end;) await pause();
  };
  const done = async (nap = pause) => {
    const sync = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
    gl.flush();
    do await nap(); while (!gl.isContextLost() && gl.getSyncParameter(sync, gl.SYNC_STATUS) !== gl.SIGNALED);
    gl.deleteSync(sync);
  };

  let run = null, fine = false, relief = null, spill = null;
  const cup = new OffscreenCanvas(1, 1); // les gouttes de l'étape « couleur »
  const prepare = () => {
    if (!gl?.getExtension('EXT_color_buffer_float')) throw new Error('WebGL 2');
    fine = !!gl.getExtension('OES_texture_float_linear');
    gl.bindVertexArray(gl.createVertexArray());
    run = Object.fromEntries(['walls', 'carry', 'push', 'diverge', 'relax', 'project', 'paths', 'haze', 'drift', 'settle', 'weave', 'light', 'shrink', 'absorbed', 'swell', 'breeze', 'wash', 'gloss', 'mark', 'remap', 'page'].map((name) => [name, pass(name)]));
    const small = cup.getContext('webgl2', { antialias: false, depth: false });
    if (small) spill = press(small).pass('drop');
    // Contour du logo en segments, ramené à une boîte de -1 à 1, puis son champ de distance.
    const count = [], ends = MARK.flatMap((path) => {
      const n = path.match(/-?[\d.]+/g).map((x, i) => (x - (i % 2 ? 11.8125 : 12)) / 8.25), line = [], STEP = 24;
      for (let i = 2; i < n.length; i += 6) for (let k = 0; k < STEP; k++) {
        const at = (t, j) => { const u = 1 - t; return u * u * u * n[i - 2 + j] + 3 * u * u * t * n[i + j] + 3 * u * t * t * n[i + 2 + j] + t * t * t * n[i + 4 + j]; };
        line.push(at(k / STEP, 0), at(k / STEP, 1), at((k + 1) / STEP, 0), at((k + 1) / STEP, 1));
      }
      count.push(line.length / 4);
      return line;
    });
    const mark = target([384, 384]);
    run.mark(mark, { u_line: texture(ends.length / 4, 1, { full: true, sharp: true }, new Float32Array(ends)), u_count: count });
    auto.u_mark = mark.image;
    relief = target([256, 256]);
    run.swell(relief, {});
  };

  // ------------------------------------------------------------------------------- L'état

  let look = style(), step = asked();
  let w = 0, h = 0, tier = LAST, best = tier, cost = 0, able = true, grid = null, dom = null; // la page, le palier, celui que tient la machine et ce qu'y coûte une image, les cibles et leur place
  // Le logo et sa vitesse, le courant, les places gardées sans encre.
  const now = { logo: null, speed: [0, 0, 0, 0, 0], jet: 400, half: 200, off: 0, angle: -0.42, bend: 0.55, path: 0, wind: [0, 0], pads: [0, 0, 0, 0, 0], places: Array(20).fill(0) };
  let time = 0, frame = 0, gust = -9, puff = -9, hush = -9, moved = -9; // horloge de l'encre ; dernière rafale, dernière bouffée, fin de la fonte des filets, dernier changement de taille
  let from = look.dyes, to = look.dyes, wave = -9, night = look.night, clock = 0; // vague en cours, à l'heure de la page
  let pace = look.wind && !frozen ? 1 : 0, gone = 0, before = 0, waiting = false, due = false, late = 0, turning = 0, parting = 0;
  const pointer = { x: 0, y: 0, vx: 0, vy: 0, at: 0 };

  const pose = () => {
    // Sans passage libre au-dessus des boutons, une bande couchée serait coupée : elle se redresse.
    const section = document.querySelector(`.step.${step}`), [, body, nav] = section.children;
    const p = POSES[step === 'flight' && nav.offsetTop - body.offsetTop - body.offsetHeight < 0.2 * h ? 'passwords' : step], [most, tall, wide] = p.size;
    const left = step === 'hello' ? 0 : section.getBoundingClientRect().right, room = w - left;
    return { ...p, logo: [left + p.at[0] * room, p.at[1] * h, Math.min(most, tall * h, wide * room)], section };
  };
  // Places gardées sans encre : le titre, le contenu, les boutons, là où ils sont vraiment. Après le
  // premier écran, elles vont jusqu'aux bords de la page : l'encre passe entre elles, sans coude.
  const places = ({ section, angle }) => {
    const rects = [...section.children].map((el) => el.getBoundingClientRect()), out = step === 'hello' ? 0 : 160, steep = angle < -0.7;
    // Une bande raide longe la colonne : le vide au-dessus des boutons reste du papier.
    const edges = rects.map((r, i) => [r.x - out, r.y - (i ? 0 : out), r.right - (out && 18), steep && i === 1 ? rects[2].y : r.bottom + (r.bottom > h - 1 ? out : 0)]);
    return [0, 1, 2, 3, 4].flatMap((i) => {
      const [x, y, right, bottom] = edges[i] ?? [];
      return right > x ? [(x + right) / 2, (y + bottom) / 2, (right - x) / 2, (bottom - y) / 2] : [0, 0, 0, 0];
    });
  };

  // Lire la page l'oblige à se remettre en place : on ne la relit que si elle a pu changer. Pendant que
  // ses textes glissent, l'encre les suit d'une image à l'autre.
  let aimed = null, restless = 0;
  const course = () => {
    if (!aimed || gone || performance.now() < restless) { aimed = pose(); aimed.places = places(aimed); }
    return aimed;
  };

  // La source est en amont du logo, dans l'axe : la bande tourne autour de lui.
  const source = () => {
    const [x, y, L] = now.logo, u_dir = [Math.cos(now.angle), Math.sin(now.angle)];
    return { u_dir, u_src: [x - u_dir[0] * 820, y - u_dir[1] * 820], u_band: [now.off * L, now.half, 1.4, now.path] };
  };

  // Taille des cibles pour cette page et ce palier. L'encre déjà là est reportée : le logo garde la
  // sienne, même s'il a changé de place ou de taille.
  const build = (next = tier, logo = now.logo) => {
    const [cell, dot] = TIERS[next], wide = w + EDGE[0] + EDGE[2], tall = h + EDGE[1] + EDGE[3], k = Math.max(1, Math.sqrt(wide * tall / 1.6e6));
    const size = [wide, tall].map((x) => 16 * Math.ceil(x / (cell * k) / 16)), area = [-EDGE[0], -EDGE[1], size[0] * cell * k, size[1] * cell * k];
    const at = (px) => [area[2] / px, area[3] / px].map((x) => Math.round(x)), old = grid, was = dom, last = now.logo;
    if (!old || next !== tier || String(size) !== String(old.size)) {
      const ink = { full: fine && next === 0 }, half = size.map((x) => x / 2);
      grid = { size, cell: cell * k, over: over(TIERS[next][2]), vel: pair(size, { slim: true }), hat: target(size, { count: 2 }), wall: target(size, { sharp: true }), div: target(half, { sharp: true }), prs: pair(half, { sharp: true }), way: target(size), ink: pair(at(dot * k), ink), ahead: target(at(dot * k), ink), matter: target(at(dot * k), { count: 2 }), lit: target(at(dot * k)), soft: pair(at(11 * k)), haze: pair(at(11 * k)) };
    } else if (String(area) === String(was) && String(logo) === String(last)) return;
    [tier, dom, now.logo] = [next, area, logo];
    if (!old) return;
    if (String(logo) !== String(last)) moved = time;
    const s = last[2] / logo[2];
    now.half /= s;
    const u_from = [(last[0] + (area[0] - logo[0]) * s - was[0]) / was[2], (last[1] + (area[1] - logo[1]) * s - was[1]) / was[3], area[2] * s / was[2], area[3] * s / was[3]];
    for (const key of ['vel', 'ink']) {
      run.remap(grid[key].next, { u_dir: source().u_dir, u_dom: dom, u_a: old[key].now.image, u_from, u_fill: +(key === 'ink') });
      grid[key].swap();
    }
    if (old !== grid) for (const t of Object.values(old).flatMap((x) => (x.now ? [x.now, x.next] : x.frame ? [x] : []))) drop(t);
  };

  // ------------------------------------------------------------------------------- Le courant

  // Avance de `dt` secondes. `fill` : toute la page reçoit l'encre d'amont, pour commencer.
  const advance = (dt, goal, fill = false) => {
    time += dt;
    // Le logo, l'axe et sa courbure suivent un même ressort, sans rebond : arrivés en 0,9 s.
    const was = [...now.logo, now.angle, now.bend], stiff = 7.3, ebb = Math.exp(-stiff * dt);
    const next = [...goal.logo, goal.angle, goal.bend].map((to, i) => {
      const d = was[i] - to, t = (now.speed[i] + stiff * d) * dt;
      now.speed[i] = (now.speed[i] - stiff * t) * ebb;
      return to + (d + t) * ebb;
    });
    now.logo = next.slice(0, 3); [now.angle, now.bend] = next.slice(3);
    const { logo } = now, L = logo[2], since = time - puff, breath = io(since / 0.3) * (1 - io((since - 0.6) / 0.9)), rush = 0.55 * (1 - io((time - gust - 0.35) / 1.0)), wide = now.half, mid = now.off * was[2];
    const blow = Math.max(rush, 0.7 * breath, gone), jet = goal.jet + 1200 * blow;
    const ease = (key, x, rate) => { now[key] += (x - now[key]) * (1 - Math.exp(-dt * rate)); };
    ease('jet', jet, 6); ease('half', goal.half * goal.logo[2] * (1 + 0.45 * breath), 4); ease('off', goal.off, 2.4);
    // Les réserves se relâchent quand la bande tourne : elle passe entière, au lieu d'être tranchée.
    const swept = clamp(Math.abs(now.speed[3]) / 1.2);
    now.pads = now.pads.map((x, i) => x + ((goal.places[4 * i + 2] ? 1 - swept : 0) - x) * (1 - Math.exp(-dt * (swept > x ? 30 : 7))));
    now.places = goal.places;
    now.path += dt * Math.max(now.jet, 60) / 300;
    const dir = [Math.cos(now.angle), Math.sin(now.angle)], flow = dir.map((x) => x * now.jet), wind = flow.map((x) => x * 0.74);
    const { vel, hat, wall, div, prs, way, ink, ahead, haze, size, cell } = grid;
    auto.u_time = time;
    const base = { u_dom: dom, u_n: size, u_h: cell, u_dt: dt, u_logo: logo, u_move: [(logo[0] - was[0]) / dt, (logo[1] - was[1]) / dt, (L - was[2]) / dt / L], u_dir: dir, u_bend: now.bend, u_pad: now.places, u_padon: now.pads, u_slope: 1.2 / Math.max(now.half, 130) * dom[2] / ink.now.w };
    const still = performance.now() - pointer.at > 60, fast = still ? 0 : Math.min(1, 900 / (Math.hypot(pointer.vx, pointer.vy) || 1));
    // Les bords du logo ne changent que s'il bouge.
    const seat = [...dom, ...logo];
    if (!grid.seat || seat.some((x, i) => Math.abs(x - grid.seat[i]) > 0.01)) { run.walls(wall, base); grid.seat = seat; }
    run.carry(hat, base, { u_v: vel.now.image });
    run.push(vel.next, base, { u_v: vel.now.image, u_hat: hat.image, u_path: hat.second, u_ink: ink.now.image, u_wind: wind, u_dwind: wind.map((x, i) => x - now.wind[i]), u_jet: flow, u_roll: [0.16, 0.10 * breath, logo[1] - 40], u_grip: [0.7, 2.4 + 5 * blow, 7], u_mouse: [pointer.x, pointer.y, 70, 0.12], u_mousev: [pointer.vx * fast, pointer.vy * fast] }); vel.swap();
    now.wind = wind;
    run.diverge(div, base, { u_v: vel.now.image, u_w: wall.image });
    for (const u_over of grid.over) { run.relax(prs.next, base, { u_p: prs.now.image, u_d: div.image, u_w: wall.image, u_over }); prs.swap(); }
    run.project(vel.next, base, { u_v: vel.now.image, u_p: prs.now.image, u_w: wall.image }); vel.swap();
    const u_spin = [now.angle - was[3], now.bend - was[4]].map((x) => x / dt), u_shift = [now.off * L, (now.off * L - mid) / dt, (now.half - wide) / dt / now.half];
    run.paths(way, base, { u_v: vel.now.image, u_spin, u_shift, u_swing: +(Math.hypot(...u_spin, ...base.u_move, u_shift[1], u_shift[2]) > 0.02) });
    const u_a = ink.now.image;
    run.haze(haze.next, base, { u_a, u_step: [2.2 / haze.now.w, 0] }); haze.swap();
    run.shrink(haze.next, { u_m: haze.now.image, u_step: [0, 1.1 / haze.now.h] }); haze.swap();
    run.drift(ahead, base, { u_way: way.image, u_a });
    run.settle(ink.next, base, { u_way: way.image, u_a, u_ha: ahead.image, u_haze: haze.now.image, ...source(), u_wet: 3.5, u_calm: 5 * Math.max(1, now.jet / 300), u_keen: 0.5 - 0.4 * blow, u_gate: fill ? 1e6 : -20, u_tap: fill || time - moved > 1.2 ? 1 : 1 - Math.exp(-dt * (2.5 + 40 * (time - moved) ** 2)), u_rest: [time < hush ? 14 : 0, 12, 5] }); ink.swap();
  };

  // La composition de l'étape ; `fill` : tout de suite, sans mouvement.
  const START = 130; // pas d'une encre établie
  const aim = (fill) => {
    const goal = course();
    if (fill) { Object.assign(now, { speed: [0, 0, 0, 0, 0], jet: goal.jet, half: goal.half * goal.logo[2], off: goal.off, angle: goal.angle, bend: goal.bend, wind: [0, 0], pads: goal.places.filter((_, i) => i % 4 === 2).map((x) => +(x > 0)) }); hush = time + START / 50; }
    return goal;
  };
  // Sans carte graphique, tout se calcule au processeur : l'attente est plus courte.
  const soft = /swiftshader|basic render|llvmpipe/i.test(gl?.getParameter(gl.getExtension('WEBGL_debug_renderer_info')?.UNMASKED_RENDERER_WEBGL ?? gl.RENDERER));
  // Pendant la préparation, l'installateur s'anime sur la même carte : le travail se fait tour après
  // tour, un toutes les `span` ms, ou par petits groupes s'il prend du retard. Rend les ms que coûte un
  // tour au mieux, ou rien si `go` l'arrête.
  const slices = async (count, span, work, go = () => true) => {
    const begin = performance.now();
    let least = Infinity;
    for (let i = 0, each = 1; i < count;) {
      const start = performance.now(), first = i;
      while (i < count && i < first + each) work(i++);
      await done();
      const at = performance.now();
      if (!go()) return null;
      least = Math.min(least, (at - start) / (i - first));
      each = clamp(Math.ceil((at - begin) / span) - i, 1, Math.max(1, Math.floor(SLICE / Math.min(least, span))));
      if (begin + i * span > at) await rest(Math.min(begin + i * span - at, span));
    }
    return least;
  };
  // Prépare une encre établie. Faux si la machine ne suit pas.
  const settle = async (steps, fill) => {
    const goal = aim(fill), limit = performance.now() + (soft ? 1500 : 4000);
    return (await slices(steps, 2, (i) => advance(1 / 50, goal, fill && i < 2), () => performance.now() < limit)) !== null;
  };

  // ------------------------------------------------------------------------------- L'image

  let swell = null; // cibles de la vague, le temps qu'elle passe
  const dry = () => { if (swell) [swell.air, swell.wash, swell.gloss].forEach(drop); swell = null; };
  const flood = () => {
    const k = Math.min(1, Math.sqrt(1.2e6 / (w * h))), screen = [Math.round(w * k), Math.round(h * k)];
    if (String(swell?.size) !== String(screen)) dry();
    // Les bruits, un point tous les 4 px et un peu au-delà des bords ; le relief et eux en 32 bits, sans marches.
    return swell ??= { size: screen, air: target([w, h].map((x) => Math.ceil(x / 4) + 3), { full: fine }), wash: target(screen, { count: 2, full: [false, fine] }), gloss: target(screen, { count: 3 }) };
  };
  const paint = () => {
    const { ink, matter, lit, soft, size, cell } = grid, [width, height] = [w, h].map((x) => Math.round(x * Math.min(devicePixelRatio, TIERS[tier][3])));
    if (canvas.width !== width || canvas.height !== height) { canvas.width = width; canvas.height = height; }
    const dir = [Math.cos(now.angle), Math.sin(now.angle)], since = clock - wave, surge = since < SURGE, front = clamp(since / SURGE);
    Object.assign(auto, { u_size: [w, h], u_time: time, u_frame: frame++ });
    const base = { u_dom: dom, u_n: size, u_h: cell, u_dt: 0, u_logo: now.logo, u_move: [0, 0, 0], u_dir: dir, u_bend: now.bend, u_pad: now.places, u_padon: now.pads, u_slope: 1.2 / Math.max(now.half, 130) * dom[2] / ink.now.w,
      u_main: [...from.slice(0, 3), ...to.slice(0, 3)], u_cold: [...from.slice(3, 6), ...to.slice(3, 6)], u_flaps: [...from.slice(6), ...to.slice(6)],
      u_wave: surge ? [mix(-160, w + Math.max(760, 0.72 * w), front * front * (3 - 2 * front) * 0.6 + front * 0.4), 1.16, 0, 0.5] : [1e5, 1, 0, 0] };
    run.weave(matter, base, { u_a: ink.now.image });
    run.light(lit, base, { u_m: matter.image, u_z: matter.second });
    run.absorbed(soft.next, { u_m: matter.image }); soft.swap();
    // Au pas de √2, un flou a la largeur de deux flous de suite au pas de 1.
    for (const u_step of [[1.41 / soft.now.w, 0], [0, 1.41 / soft.now.h]]) { run.shrink(soft.next, { u_m: soft.now.image, u_step }); soft.swap(); }
    if (surge) {
      const { air, wash, gloss } = flood(), u = { ...base, u_len: 0.30, u_ebb: 0, u_gone: 0, u_edge: [50, 120, 0.4, 0.75], u_win: [0, 0, w, h], u_rad: 0 };
      run.breeze(air, u);
      run.wash(wash, { ...u, u_air: air.image, u_few: [air.w, air.h] });
      run.gloss(gloss, { u_m: wash.image, u_z: wash.second });
    } else if (step !== 'look' || !pace) dry();
    else if (time - gust > 1.5) flood(); // une couleur se choisit ici : la vague n'attendra pas ses cibles
    const paper = (dark) => (dark ? [0.0037, 0.0044, 0.006, 0.0062, 0.0074, 0.011] : [1, 1, 1, 0.895, 0.915, 0.955]);
    // Au départ, tout le tableau file vers la droite en s'amincissant.
    const away = ([x, y, ...rest]) => [x + 0.40 * w * gone * gone, y - 0.10 * h * gone * gone, ...rest];
    run.page(null, base, { u_dom: away(dom), u_logo: away(now.logo), u_away: gone * gone * (3 - 2 * gone), u_l: lit.image, u_ink: [lit.w, lit.h], u_soft: soft.now.image, u_swell: relief.image, u_tl: swell?.gloss.image ?? null, u_ts: swell?.gloss.second ?? null, u_tb: swell?.gloss.images[2] ?? null, u_sheet: paper(0).map((x, i) => mix(x, paper(1)[i], night)), u_night: night, u_tide: +surge, u_grain: look.grain });
  };

  // Les gouttes de l'étape « couleur », tirées sur une petite toile à part : la grande garde sa taille.
  const pour = (now = step === 'look') => {
    if (!now) return;
    const all = [...document.querySelectorAll('.drop:not([width])')];
    if (flat() || !spill) { for (const c of all) c.style.background = c.dataset.ink?.split(' ')[0] || 'conic-gradient(in oklch longer hue, #f58 0 100%)'; return; }
    const side = Math.round(64 * Math.min(devicePixelRatio, 2));
    if (cup.width !== side) cup.width = cup.height = side;
    all.forEach((c, i) => {
      const [main, spark, force] = (c.dataset.ink || '#808080 #808080 1').split(' ');
      spill(null, { u_dye: absorb(main, force), u_spark: absorb(spark, force), u_seed: i * 1.7 + 0.4, u_any: +!c.dataset.ink, u_night: look.night });
      [c.width, c.height] = [side, side];
      c.getContext('bitmaprenderer').transferFromImageBitmap(cup.transferToImageBitmap());
    });
  };

  // Mesure de vraies images, du palier le plus fin au plus léger. Faux si aucun ne tient. La meilleure
  // de quatre : les autres ont pu attendre l'installateur.
  const tune = async () => {
    for (let next = 0; ; next++) {
      build(best = next); await done();
      await settle(8); paint(); await done();
      cost = await slices(4, 16, () => { advance(1 / 50, aim()); paint(); });
      if (cost < SLOW) return true;
      if (next === LAST) return cost < 3 * SLOW;
    }
  };
  // La même mesure pendant que l'image vit : ses cinq prochaines images, sans rien arrêter. De la
  // moins chère à la plus chère.
  let sampled = null, tries = 2, again = 0;
  const sample = () => new Promise((tell) => { sampled = { tell, spent: [], left: 5 }; });
  const noted = async (start, { tell, spent }) => {
    await done(() => rest(1)); // à un millième près, sans tenir le processeur
    if (spent.push(performance.now() - start) === 5) tell(spent.sort((a, b) => a - b));
  };
  // Trop d'images en retard : un palier plus léger. Un écran lent n'y est pour rien : seul le temps de
  // calcul compte. Deux fois au plus, le plus fin est réessayé : la carte a pu être prise ailleurs.
  const lighten = async () => {
    while ((cost = (await sample())[1]) > SLOW && best < LAST) { build(++best); if (tries-- > 0) setTimeout(retune, 12000); }
    again = clock + 8; // le retard vient d'ailleurs : inutile de mesurer sans cesse
  };
  // Pendant l'arrivée, l'installateur occupe encore la carte : ce qui a été mesuré alors ne vaut pas
  // pour la suite. Un palier plus fin s'essaie sur l'image en cours, qui le prend sans saut.
  const retune = async () => {
    if (soft || calm.matches || gone || flat()) return;
    // L'arrivée dure encore, ou le courant se remet à couler : plus tard.
    const slow = able && pace < 1, starting = 'wait' in root.dataset || (slow && look.wind && !frozen);
    if (starting || time - gust < 2 || clock - wave < SURGE) { setTimeout(retune, 1000); return; }
    if (slow) return;
    if (!able) { able = await tune(); frozen = !able; return wake(); }
    [cost] = await sample();
    while (best && cost < 0.8 * SLOW) {
      build(--best);
      [cost] = await sample();
      if (cost > SLOW) { build(++best); [cost] = await sample(); break; }
    }
  };

  // ------------------------------------------------------------------------------- Le temps

  // L'écran bat à son rythme : la médiane de ses derniers intervalles. L'image suit chaque battement,
  // ou exactement un sur deux s'il est trop rapide, ou la carte trop lente même au dernier palier. Son
  // temps avance d'un nombre entier de battements : le mouvement reste égal quand l'horloge tremble.
  const beats = [];
  let last = 0, turns = 0;
  // Rien ne tourne pour rien : la boucle s'arrête dès que l'encre est posée.
  const tick = (at) => {
    waiting = false;
    if (flat()) return;
    // Sous l'installateur : l'image se peint et ne bouge plus. Chromium ne donne rien à dessiner à une
    // fenêtre voilée : l'image d'après veut donc dire que celle-ci est à l'écran, et AERO l'apprend. Il
    // lève l'attente quand l'installateur s'efface, et l'encre se remet à couler en douceur.
    if ('wait' in root.dataset) {
      before = pace = 0;
      paint();
      requestAnimationFrame(() => console.debug('aero:painted'));
      return;
    }
    if (before) beats[turns++ % 31] = at - last;
    last = at;
    const beat = beats.toSorted((a, b) => a - b)[beats.length >> 1] || 16.7, slow = best === LAST && cost, every = Math.ceil(Math.max(9.5, slow) / beat - 0.05);
    const gap = before ? Math.max(1, Math.round((at - before) / beat)) : 1;
    if (before && gap < every) { if (due) paint(); due = false; return wake(); }
    const start = performance.now(), dt = Math.min(before ? gap * beat / 1000 : 0.0167, 1 / 30);
    late = before && mix(late, +(gap > every), 0.05);
    before = at; due = false;
    clock += dt;
    if (gone) gone = Math.min(gone + dt / 0.75, 1);
    const flowing = look.wind && !frozen;
    // Glide : le courant ralentit et se pose.
    pace = clamp(pace + (flowing ? dt / 0.5 : -dt / 1.2));
    night += clamp(look.night - night, -dt / 0.2, dt / 0.2);
    to = to.map((x, i) => mix(x, look.dyes[i], 1 - Math.exp(-dt * 12)));
    if (pace > 0) {
      const goal = course(), go = dt * io(pace), n = clamp(Math.ceil((now.jet + 700 * Math.abs(now.speed[3])) * go / 13), 1, 3);
      for (let i = 0; i < n; i++) advance(go / n, goal);
    }
    paint();
    if (sampled) { noted(start, sampled); if (!--sampled.left) sampled = null; }
    else if (clock > again && (late > 0.33 || slow > beat)) { late = 0; lighten(); }
    if (pace > 0 || clock - wave < SURGE || night !== look.night) return wake();
    before = 0; still();
    // Posée en chemin : la composition de l'étape se refait.
    const goal = course();
    if ([...goal.logo, goal.angle * 100].some((x, i) => Math.abs(x - [...now.logo, now.angle * 100][i]) > 2)) redo();
  };
  const wake = () => { if (!waiting && !flat()) { waiting = true; requestAnimationFrame(tick); } };
  const still = () => root.toggleAttribute('data-still', pace === 0);

  // Une autre étape sans mouvement : l'image s'efface, se refait par petits bouts pour ne rien bloquer,
  // revient.
  const redo = async () => {
    const turn = ++turning, here = () => turn === turning && !flat(), fade = (opacity, duration) => canvas.animate({ opacity }, { duration, fill: 'forwards' }).finished;
    await fade(0, 120);
    if (!here()) return;
    build(LAST, course().logo);
    const goal = aim(true), limit = performance.now() + 1500;
    await slices(START, 1, (i) => advance(1 / 50, goal, i < 2), () => here() && (able || performance.now() < limit));
    if (!here()) return;
    build(best);
    if (best < LAST) { await settle(8); if (!here()) return; }
    paint();
    fade(1, 200);
  };

  const show = (next) => {
    // Le texte d'avant sort pendant que l'autre entre. `patched` : la page ne vient plus d'être réécrite.
    const part = (left) => { for (const s of document.querySelectorAll('.step')) { s.classList.toggle('leaving', s.classList.contains(left)); s.inert = s.classList.contains(left); } };
    part(next === step ? '-' : step);
    clearTimeout(parting); parting = setTimeout(part, 180, '-');
    delete root.dataset.patched;
    Object.assign(root.dataset, { from: step, step: next, turned: pace ? 'flow' : 'still' });
    if ([step, next].includes('ready')) now.pads[2] = 0; // la barre déménage : sa réserve ne saute pas avec elle
    step = next; aimed = null; restless = performance.now() + 900; // le temps que ses textes arrivent
    document.querySelector(`.step.${next} h1`)?.focus({ preventScroll: true });
    fit();
    pour();
    if (flat()) return;
    if (pace > 0) { gust = time; hush = time + 2.2; wake(); } else redo();
  };
  const fit = () => { for (const r of document.querySelectorAll('[type=range]')) r.style.setProperty('--v', r.value / 100); };

  addEventListener('click', (event) => {
    const link = event.target.closest?.('a[data-step], a[data-leave]');
    if (!link || event.button || event.ctrlKey || event.shiftKey || event.metaKey) return;
    if (link.dataset.leave !== undefined) {
      if (!pace || gone || flat()) return;
      event.preventDefault();
      gone = 0.01;
      root.dataset.gone = '';
      wake();
      setTimeout(() => { location.href = link.href; }, 620);
      return;
    }
    event.preventDefault();
    history.pushState(null, '', link.href);
    show(link.dataset.step);
  });
  addEventListener('input', fit);
  // Un détail s'ouvre, un filtre cache des lignes, un texte finit d'arriver : la page est à relire.
  for (const kind of ['input', 'toggle', 'animationend']) addEventListener(kind, () => { aimed = null; }, true);
  addEventListener('pointermove', ({ clientX: x, clientY: y, timeStamp: at }) => {
    const dt = Math.max(at - pointer.at, 1) / 1000;
    Object.assign(pointer, dt > 0.1 ? { x, y, vx: 0, vy: 0, at } : { vx: mix(pointer.vx, (x - pointer.x) / dt, 0.4), vy: mix(pointer.vy, (y - pointer.y) / dt, 0.4), x, y, at });
  });

  root.dataset.step = step;
  fit();
  // Une toile perdue se peint en blanc : une toile neuve laisse voir le dégradé de repli.
  const fade = () => { canvas.replaceWith(canvas.cloneNode()); root.dataset.flat = ''; };
  canvas.addEventListener('webglcontextlost', () => {
    fade();
    for (const c of document.querySelectorAll('.drop')) c.removeAttribute('width'); // à refaire, sans la carte
    pour();
  });
  // Rien n'est montré avant d'être prêt. AERO, et l'installateur avec lui, attendent la fin du
  // chargement : un cadre laissé ouvert la retient sans bloquer personne, et la page se cache.
  const begin = async () => {
    // Le premier passage d'une étape à l'autre accroche : la carte compile alors le flou des textes. Des
    // copies des deux premiers écrans le jouent en boucle, à peine peintes, avant que rien se montre. Hors
    // de `main`, qu'AERO réécrit quand il a fini de chercher les autres navigateurs.
    const stand = calm.matches ? null : document.body.appendChild(document.createElement('div'));
    if (stand) {
      stand.className = 'warm'; stand.inert = true;
      stand.append(...['hello', 'google'].map((name) => document.querySelector(`.step.${name}`).cloneNode(true)));
      stand.firstChild.classList.add('leaving');
    }
    const since = performance.now();
    try {
      prepare();
      [w, h] = [innerWidth, innerHeight];
      build(LAST, course().logo);
      await done();
      able = await settle(START, true) && await tune();
      // Un tournant et une vague à blanc : les premiers ne doivent pas accrocher.
      if (able) { gust = time; now.speed[3] = 0.1; await settle(1); gust = -9; wave = clock; paint(); wave = -9; await done(); }
      else { frozen = true; pace = 0; }
      if (stand) await new Promise((go) => { setTimeout(go, since + 1100 - performance.now()); });
      // La page a pu changer entre-temps.
      aimed = null; fit();
      if (w !== innerWidth || h !== innerHeight) { [w, h] = [innerWidth, innerHeight]; build(tier, course().logo); }
      look = style(); from = to = look.dyes; night = look.night;
      paint();
    } catch (error) {
      console.warn(error);
      fade();
    }
    stand?.remove();
  };
  const listen = () => {
    addEventListener('popstate', () => show(asked()));
    calm.addEventListener('change', () => { frozen = calm.matches || !able; wake(); });
    let later = 0;
    addEventListener('resize', () => {
      [w, h] = [innerWidth, innerHeight];
      if (!w || !h || flat()) return;
      now.speed = [0, 0, 0, 0, 0]; aimed = null;
      build(tier, course().logo);
      if (!pace) { clearTimeout(later); later = setTimeout(redo, 200); }
      // En mouvement, l'image attendue par l'écran s'en charge.
      if (waiting) due = true; else paint();
    });
    // Une donnée, la couleur, l'allure ou le thème a changé : AERO a réécrit la page.
    const news = () => [...document.querySelectorAll('.google h1, .sources li p, .notice strong')].map((x) => x.textContent);
    let known = news();
    new MutationObserver(() => {
      const was = look, told = news(), fresh = told.filter((x, i) => x !== known[i]);
      look = style(); known = told; aimed = null;
      // Un lecteur d'écran apprend la fin d'un import, ou son échec.
      if (fresh.length) document.querySelector('.told').textContent = fresh.join('. ');
      fit();
      if (look.done > was.done) puff = time;
      if (String(look.dyes) !== String(was.dyes)) {
        // Pendant une vague, la couleur qu'elle porte change ; sinon, une nouvelle part de la gauche.
        if (pace > 0 && clock - wave >= SURGE) { [from, to, wave] = [to, look.dyes, clock]; }
        else if (!pace) from = to = look.dyes;
        document.querySelector('.inks [aria-current] .drop')?.animate({ scale: [0.68, 1.08, 1] }, { duration: pace ? 420 : 0, easing: 'ease-out' });
      }
      pour();
      wake();
    }).observe(root, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['data-theme', 'data-wait'] });
    if (asked() !== step) show(asked());
  };

  const hold = document.body.appendChild(document.createElement('iframe'));
  hold.hidden = true; hold.contentDocument?.open();
  root.style.visibility = 'hidden';
  begin().then(() => {
    hold.remove();
    root.style.visibility = '';
    still(); pour(true); listen();
    if (pace > 0) wake();
    setTimeout(retune, 4000);
  });
})();
