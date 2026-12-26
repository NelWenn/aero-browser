// Les passes propres à l'installateur, à la suite de `ui/tide/tide.glsl` (même langage) : la carte et
// son encre posées sur l'écran, puis l'envol, où la carte devient la fenêtre d'AERO.

// L'image finale, en deux passes d'un même texte : une carte graphique va d'autant plus vite que son
// programme est court, et ces moments n'ont presque rien en commun.

//# opening
// Les volets, la vague et ses ondes.
#define OPEN true
//+ scene

//# show
// La carte ouverte.
#define OPEN false
//+ scene

//# matter
// Ce que la carte et l'envol ont en commun : le papier, la porcelaine du logo, les bords de la fenêtre.
//+ fluid
//+ cubic
uniform sampler2D u_desk, u_l, u_soft, u_swell;
uniform vec3 u_seat, u_flap;
uniform vec2 u_inks; // taille de u_l, en pixels
// Le papier de la carte ; v va de 0 à 1 dans la feuille.
vec3 sheet(vec2 v) { return mix(v3(1.), vec3(.895, .915, .955), sat(.15 + .85 * smoothstep(.2, 1.1, v.y) - .3 * v.x * (1. - v.y))); }
// L'encre fine (rgb : lumière qui passe, a : épaisseur) posée sur lui, avec l'ombre de l'encre floue.
vec3 dyedSheet(vec3 room, vec4 soft, vec4 ink) { return mix(room * exp(-soft.rgb * .10), max(ink.rgb, v3(1e-3)) * mix(room, v3(1.), .5), 1. - exp(-6. * max(ink.a, 0.))); }
// Une encre fine reste bleue sur un bureau sombre, où sa seule transparence la rendrait grise.
vec3 blue(vec3 k) { return k * mix(u_flap, v3(1.), sat(1.6 - 1.6 * k.r)); }
// Le galbe du logo au point l (repère du logo) ; two : distances à l'aile et au volet.
vec3 curve(vec2 l, vec2 two) {
  vec2 z = l / 3. + .5, k = vec2(.007, 0.);
  vec2 a = texture(u_swell, z + k).rg - texture(u_swell, z - k).rg, b = texture(u_swell, z + k.yx).rg - texture(u_swell, z - k.yx).rg, g = mix(vec2(a.x, b.x), vec2(a.y, b.y), step(two.y, two.x)) / .042;
  return normalize(vec3(-g * .16, 1.));
}
// Sa porcelaine ; near : la lumière teintée par l'encre voisine, size : sa demi-taille.
vec3 china(vec3 n, vec2 two, float size, vec3 near) {
  float away = dot(n.xy, normalize(vec2(.62, .78)));
  return mix(v3(1.), near, sat((1. - n.z) * .5 + .95 * max(away, 0.))) * (1. - .10 * sat(away + .1)) * mix(v3(1.), u_flap, step(two.y, two.x) * (.20 + .22 * exp(-max(two.x, 0.) / (.10 * size))));
}
// Distance au bord de la feuille r, à coins ronds.
float rim(vec2 p, vec4 r, float round_) { vec2 h = .5 * r.zw; return box(p - r.xy - h, h, round_); }
// Là où l'image gardée du Bureau remplace l'écran : la place d'AERO (centre, demi-taille) et son ombre. La barre
// des tâches passe au-dessus de lui et vit pendant ce temps : elle reste telle quelle.
uniform vec4 u_work; // zone de travail : ses bords gauche, haut, droit et bas
float covered(vec2 p, vec2 at_, vec2 half_) {
  vec2 free = step(u_work.xy, p) * step(p, u_work.zw);
  return free.x * free.y * (1. - smoothstep(24., 72., box(p - at_, half_, 8.)));
}

//# scene
//+ matter
uniform sampler2D u_tl, u_ts, u_tb;
uniform vec4 u_slat[5], u_ring[6]; uniform vec2 u_joint, u_lean[5]; // u_lean : cosinus et sinus de chaque volet
uniform vec4 u_cover; // la place d'AERO (centre, demi-taille), cachée par l'image gardée pendant qu'il y paraît ; nulle sinon
uniform float u_tide, u_slats;
// Ce que Windows montrait avant la vague : il ne sert que là où l'image est déplacée ou teintée.
vec3 desk(vec2 p) { return toLinear(texture(u_desk, at(p)).rgb); }
float edge(vec2 p) { return rim(p, u_win, u_rad); }
vec2 drawn(vec2 p) { return (p - u_dom.xy) / u_dom.zw; }
float within(vec2 q) { vec2 r = min(q, 1. - q); return smoothstep(0., .03, min(r.x, r.y)) * (1. - smoothstep(1.3, 1.7, length(q - .5) * 2.)); }
// Ce qui se trouve à plat dans la fenêtre, à la position p.
vec3 wall(vec2 p) {
  vec2 v = (p - u_win.xy) / u_win.zw, q = drawn(p); float in_ = within(q);
  vec3 room = sheet(v);
  if (in_ <= 0.) return room;
  vec4 ink = cubic(u_l, u_inks, q); if (in_ < 1.) ink = vec4(pow(max(ink.rgb, v3(1e-3)), v3(in_)), ink.a * in_);
  return dyedSheet(room, texture(u_soft, q + vec2(-4., -16.) / u_dom.zw) * in_, ink);
}
// `c` est une couche posée sur l'écran : lumière déjà acquise et part cachée. `freeze` y prend l'image
// gardée de l'écran, à hauteur de `s`, avant de la teinter.
void freeze(inout vec4 c, vec2 p, float s) { s = sat(s) * (1. - c.a); if (s > 0.) { c.rgb += desk(p) * s; c.a += s; } }
void lay(inout vec4 c, vec3 w, float a) { c = vec4(mix(c.rgb, w, a), mix(c.a, 1., a)); }
void dim(inout vec4 c, vec3 k) { c.rgb *= k; c.a = 1. - (1. - c.a) * dot(k, vec3(.3, .5, .2)); }
// La vague en un point : lumière et épaisseur, éclat, et part qu'elle cache.
void sip(vec2 p, out vec4 t, out vec4 s, out float full) {
  vec2 q = at(p); t = max(texture(u_tl, q), v4(0.)); s = texture(u_ts, q);
  full = 1. - exp(-2.6 * t.a);
}
void pour(inout vec4 c, vec2 p, vec4 t, vec4 s, float full) {
  float some = max(t.a, max(s.r, s.b)); if (some <= 0.) return;
  freeze(c, p, u_tide * 40. * some);
  if (c.a >= 1e-4) c.rgb = mix(c.rgb, mix(c.rgb * t.rgb, blue(t.rgb), full) + s.rgb, u_tide);
}
float hinge(float a) { return max(a, 0.); }
// Le bureau : tout ce qui déplace ou assombrit l'image derrière la carte.
void behind(inout vec4 c, vec2 p, vec2 lens, vec4 slope) {
  // Ondes parties des chocs, pente du liquide.
  vec2 off = v2(0.); float glint = 0.;
  if (OPEN) for (int i = 0; i < 6; i++) if (u_ring[i].w != 0.) {
    vec2 v = p - u_ring[i].xy; float r = max(length(v), 1.), wide = 46. + .10 * u_ring[i].z, x = (r - u_ring[i].z) / wide, g = exp(-x * x);
    off -= v / r * u_ring[i].w * x * g * 2.2; glint += u_ring[i].w * g * (1. - 2. * x * x) * (.6 + .4 * dot(v / r, vec2(-.6, -.8)));
  }
  float moved = sat(length(off + lens) * 1.6 - .25 + abs(glint) * .5);
  if (moved > 0.) c = vec4(desk(p + off + lens) * (1. + .012 * glint) * moved, moved);
  float shadow = u_tide * .26 * (1. - sat(slope.w));
  if (OPEN && shadow > .002) { shadow *= exp(-hinge(texture(u_tb, at(p - vec2(0., 20.))).z) / 46.); if (shadow > .002) dim(c, 1. - shadow * vec3(1., .92, .75)); }
  if (OPEN && u_tide > 0.) { vec4 t, s; float full; sip(p + off, t, s, full); pour(c, p + off, t, s, full); }
}
// La carte et le bureau, sans le logo : `flat_`, part de carte à plat.
void set_(inout vec4 c, vec2 p, float unit, out float flat_) {
  vec2 lens = v2(0.); vec4 slope = vec4(0., 0., 1e4, 0.), top = v4(0.); vec3 shade_ = v3(1.); flat_ = 0.;
  if (OPEN && u_tide > 0.) { slope = texture(u_tb, at(p)); lens = clamp(slope.xy, v2(-1.6), v2(1.6)) * 34. * u_tide; }
  // La carte d'abord, à part (`top`), avec son ombre : ce qu'elle cache ne se calcule pas.
  if (OPEN && u_slats > .5) {
    // Cinq volets : chacun tourne sur sa charnière gauche, en vraie perspective.
    vec2 mid = u_win.xy + .5 * u_win.zw; float D = 1500., sx = (p.x - mid.x) / D, hush = 1.; int i;
    if (abs(p.x - mid.x) < .5 * u_win.z + 40. && abs(p.y - mid.y) < .62 * u_win.w) for (i = 0; i < 5; i++) if (u_slat[i].w > 0.) {
      vec4 s = u_slat[i]; float co = u_lean[i].x, si = u_lean[i].y, den = co + sx * si, u = (p.x - s.x) / max(den, .004);
      if (den >= .004 && (abs(u - .5 * s.y) - .5 * s.y - 4.) * den < unit) {
        float Y = (p.y - mid.y) * (1. - u * si / D) / mix(.80, 1., s.w), gap = u_joint.x;
        vec2 h = vec2(.5 * s.y + (i > 0 && i < 4 ? 0. : .25 * gap) - .5 * gap + .6, .5 * u_win.w), g = vec2(u - .5 * s.y + (i == 0 ? .25 : i == 4 ? -.25 : 0.) * gap, Y);
        float sd = max(box(g, h, u_joint.y), box(vec2(s.x + u, mid.y + Y) - mid, .5 * u_win.zw, 12.)), a = cover(sd * min(den, 1.), unit) * smoothstep(.02, .20, den);
        if (a > 0.) {
          vec3 w = wall(vec2(s.x + u, mid.y + Y)); float across = u / s.y - .5, tilt = s.z + across * .42 * sat(si * 3.), blink = (tilt - .42) / .20;
          // La porcelaine : à contre-jour elle prend le bleu de la vague, puis la lampe passe dessus.
          float clear = smoothstep(.05, 1., cos(tilt)), flash = exp(-blink * blink) * sat(si * 4.), flat1 = 1. - sat(co);
          w *= mix(u_flap * vec3(.62, .70, .92), v3(1.), .12 + .88 * clear);
          w += flash * .16 * w.r; w = mix(w, u_flap, .45 * flat1 * flat1 * sqrt(flat1));
          w *= 1. - .10 * exp(-hinge(-sd) / 5.) * u_joint.x / 5.;
          lay(top, w, a); flat_ = mix(flat_, smoothstep(.93, 1., co), a);
        }
      }
    }
    if (top.a < 1.) for (i = 0; i < 5; i++) if (u_slat[i].w > 0.) {
      vec4 s = u_slat[i]; float si = hinge(u_lean[i].y); vec2 half_ = vec2(.5 * s.y * max(u_lean[i].x, .02), .5 * u_win.w);
      hush *= 1. - s.w * s.w * .32 * exp(-hinge(box(p - vec2(s.x + half_.x + 46. * si, mid.y + 22. + 26. * si), half_, 12.)) / (34. + 70. * si));
    }
    shade_ = mix(vec3(.03, .04, .08), v3(1.), hush);
  } else {
    float d = edge(p); flat_ = cover(d, unit);
    if (flat_ < 1. && d < 128.) shade_ = mix(v3(1.), vec3(.05, .06, .09), (.30 * exp(-hinge(edge(p - vec2(0., 22.))) / 34.) + .10 * exp(-hinge(d) / 6.)) * (1. - smoothstep(80., 128., d)));
    if (flat_ > 0.) lay(top, wall(p), flat_);
  }
  if (top.a < 1.) { behind(c, p, lens, slope); dim(c, shade_); }
  c = vec4(c.rgb * (1. - top.a) + top.rgb, mix(c.a, 1., top.a));
}
void shade() {
  vec2 p = px(); float unit = u_size.x / u_res.x, flat_ = 0.; vec4 c = v4(0.);
  set_(c, p, unit, flat_);
  // Le logo, en porcelaine, par-dessus tout.
  vec2 l = (p - u_seat.xy) / u_seat.z, two = v2(1e4); if (max(abs(l.x), abs(l.y)) < 1.1) two = wingflap(l) * u_seat.z;
  float mark = cover(min(two.x, two.y), unit);
  if (mark > 0.) {
    vec2 sq = drawn(p); float in_ = within(sq); vec3 n = curve(l, two);
    vec4 soft = texture(u_soft, sq + n.xy / max(length(n.xy), .001) * 30. / u_dom.zw) * in_;
    lay(c, china(n, two, u_seat.z, exp(-soft.rgb * .55)), mark * sat(texture(u_soft, sq).a * in_ * 2.5) * flat_);
  }
  // Windows mélange en sRGB : la couche est convertie pour rendre exactement l'image voulue sur l'écran.
  float hide = u_cover.z > 0. ? covered(p, u_cover.xy, u_cover.zw) : 0.;
  o0 = v4(0.); if (c.a < .004 && hide <= 0.) return; // moins d'un demi-niveau : l'écran reste tel quel
  vec3 under = v3(0.); float A = 1.;
  if (c.a < 1.) { under = texture(u_desk, at(p)).rgb; A = 1. - pow(1. - c.a + 1e-6, 1. / 2.2); }
  o0 = vec4(clamp(dither(toSrgb(c.rgb + (1. - c.a) * toLinear(under))) - (1. - A) * under, v3(0.), v3(A)), A);
  o0 += (1. - A) * hide * vec4(under, 1.);
}

//# flight
// L'envol : la carte est la page d'AERO. Portée par une vague d'encre, elle glisse et s'ouvre jusqu'à sa
// place ; sur l'élan, la colonne sort de derrière elle comme le volet d'une aile, prend la lampe, et se pose.
//
// Tout se calcule dans le repère de la fenêtre posée (q) : une seule similitude, celle qui porte le logo de sa
// place dans la carte à sa place dans la page, emmène l'encre, la photo, la colonne et l'ombre. Rien ne se décale.
//+ matter
//+ ink
uniform sampler2D u_aero;         // AERO en place, photographié sans l'installateur
uniform vec4 u_glass, u_page, u_leaf; // sa fenêtre et sa page, posées ; la feuille, à cet instant
uniform vec3 u_home, u_fly;       // le logo : dans la page, à cet instant (dans la carte : u_seat)
uniform vec4 u_way;               // sens de la vague, et sa normale
uniform vec4 u_wave;              // front, longueur, échelle (celle de la page), creux
uniform vec4 u_turn;              // la colonne : cosinus, sinus, front de la lumière, éclat
uniform vec4 u_rest;              // cadre de verre, ombre, distance de l'ombre, part d'AERO en place
uniform float u_round, u_hold, u_inset, u_kept; // u_kept : 0 si la page n'a pas de logo, et la vague emporte alors le nôtre
uniform vec3 u_main, u_cold;
#define EYE 1150. // recul de l'œil ; une constante globale vaudrait zéro en HLSL
vec3 aero(vec2 p) { return toLinear(texture(u_aero, at(p)).rgb); }
vec3 lamp(vec3 t, float d) { return pow(max(t, v3(1e-3)), v3(max(1.05, 1. / max(d, .04)))) * 1.4; }
vec2 ofInk(vec2 q) { return (u_seat.xy + (q - u_home.xy) * u_seat.z / u_home.z - u_dom.xy) / u_dom.zw; }
// Distance derrière le front de la vague, à l'échelle de la page : son dos est bombé vers l'aval.
float behind(vec2 q) { vec2 d = (q - u_home.xy) / u_wave.z; float y = dot(d, u_way.zw) / 620.; return u_wave.x - dot(d, u_way.xy) - u_wave.w * y * y; }
// Épaisseur de la vague à k (0 : le front, 1 : la fin) : un flanc souple, un dos plein, un bord rond et net comme celui d'une goutte.
float body(float k) { float e = 1. - sat((1. - k) / .19); return (1. - exp(-pow(max(k, 0.) * 4.4, 1.9))) * sqrt(max(1. - e * e, 0.)); }
// Direction du bord le plus proche d'un rectangle à coins ronds.
vec2 outward(vec2 j, vec2 half_, float r) {
  vec2 e = abs(j) - half_ + r, o = max(e, v2(0.)); o = dot(o, o) > 0. ? o / length(o) : (e.x > e.y ? vec2(1., 0.) : vec2(0., 1.));
  return o * (step(v2(0.), j) * 2. - 1.);
}
// La feuille en un point : devant la vague, le papier de la carte ; derrière elle, la page d'AERO.
vec3 leaf(vec2 p, vec2 q, float x, vec3 photo, float unit) {
  vec2 z = ofInk(q); float len = u_wave.y; vec4 soft = v4(0.), ink = v4(0.);
  if (x < 1.4 * len) soft = max(texture(u_soft, z + vec2(-4., -16.) / u_dom.zw), v4(0.));
  x += 90. * (soft.a - .5); // elle court plus vite dans le courant que sur le papier
  float k = x / len, y = dot(q - u_home.xy, u_way.zw) / u_wave.z / 620., night = smoothstep(.22, .50, k), d = 0.;
  vec3 dark = photo * (1. - .45 * exp(-max(x - len, 0.) / 16.)), day = v3(1.), t = v3(1.), shine = v3(0.);
  if (k > 0. && k < 1.) {
    // Dense à l'avant, de plus en plus lumineuse vers la crête, qui prend la lampe ; le courant de la carte s'y devine.
    float h = body(k), slope = clamp((body(k + .004) - h) / .004, -30., 30.), glow = (k - .60) / .24, crest = (k - .90) / .075;
    vec3 sun = normalize(vec3(-.72, -.42, .62)); float dif = dot(normalize(vec3(u_way.xy * slope * .14 + u_way.zw * .10 * y, 1.)), sun) / sun.z;
    d = h * mix(1.62, 1., smoothstep(.12, .8, k)) * (.72 + .5 * soft.a);
    t = exp(-dyed(mix(u_main, u_cold, .62 * exp(-glow * glow) * smoothstep(-.35, .45, y)), d * clamp(1.75 - .75 * dif, .45, 1.8)));
    shine = u_flap * .55 * exp(-crest * crest) * smoothstep(.9, -.5, y) * h;
  }
  if (night < 1.) {
    ink = cubic(u_l, u_inks, z); day = dyedSheet(sheet((p - u_leaf.xy) / u_leaf.zw), soft, ink);
    day = mix(day * t, pow(t, v3(max(1., .9 / max(d, .05)))), smoothstep(.2, 1.1, d)) + shine;
  }
  if (night > 0. && d > 0.) dark = mix(dark, lamp(t, d) + shine, 1. - exp(-12. * d * d / (d + .10)));
  vec3 c = mix(day, dark, night);
  vec2 l = (p - u_fly.xy) / u_fly.z, two = v2(1e4); if (max(abs(l.x), abs(l.y)) < 1.1) two = wingflap(l) * u_fly.z;
  float gone = smoothstep(.75, 1.15, k), mark = cover(min(two.x, two.y), unit) * (1. - (1. - u_kept) * smoothstep(.02, .22, k));
  if (mark > 0. && gone < 1.) {
    vec3 n = curve(l, two), near = exp(-max(texture(u_soft, z + n.xy / max(length(n.xy), .001) * 30. / u_dom.zw).rgb, v3(0.)) * .55);
    near = mix(near, pow(max(t, v3(.02)), v3(.42)), sat(d * 2.));
    c = mix(c, mix(china(n, two, u_fly.z, near), photo, gone), mark * max(sat(texture(u_soft, z).a * 2.5), u_hold));
  }
  return c;
}
void shade() {
  vec2 p = px(), q = u_home.xy + (p - u_fly.xy) * u_home.z / u_fly.z; float unit = u_size.x / u_res.x, x = behind(q);
  float edge = rim(p, u_leaf, u_round), page = cover(edge, unit), keep = 1.;
  vec4 top = v4(0.); vec3 c = v3(0.), photo = v3(0.); o0 = v4(0.);
  if (page > 0.) {
    // Au bord de la feuille, la photo est lue un peu en dedans tant que tout n'est pas posé : son liseré ne voyage pas.
    vec2 j = q - u_page.xy - .5 * u_page.zw; photo = aero(q - outward(j, .5 * u_page.zw, 12.) * max(box(j, .5 * u_page.zw, 12.) + u_inset, 0.));
    c = leaf(p, q, x, photo, unit);
  }
  if (page < 1.) {
    // Le cadre de verre déborde peu à peu de la page ; la colonne est le même verre.
    vec2 mid = u_glass.xy + .5 * u_glass.zw; float R = u_fly.z / u_home.z, m = u_rest.x, near = 1e4, frame = 1e4;
    vec2 a = u_home.xy + (u_leaf.xy - u_fly.xy) / R + vec2(4., m * (u_glass.y - u_page.y)), b = u_home.xy + (u_leaf.xy + u_leaf.zw - u_fly.xy) / R + m * (u_glass.xy + u_glass.zw - u_page.xy - u_page.zw);
    if (m > 0.) { frame = (box(q - .5 * (a + b), .5 * (b - a), 10.) + 2. * (1. - m)) * R; float s = cover(frame, unit); if (s > 0.) top = vec4(aero(q), s); }
    // La colonne, en vraie perspective : elle tourne sur le bord gauche de la page, d'abord cachée derrière elle, puis à plat.
    float X0 = u_page.x + 14., wide = X0 - u_glass.x, den = u_turn.x + (q.x - mid.x) / EYE * u_turn.y;
    if (q.x < X0 && den > .05) {
      // Distance à la colonne dans son plan, ramenée à l'écran le long de sa normale : ses coins restent ronds en perspective.
      float u = (X0 - q.x) / den, far = 1. + min(u, 2. * wide) * u_turn.y / EYE, Y = (q.y - mid.y) * far;
      vec2 v = vec2(u - .5 * wide + 8., Y + mid.y - .5 * (a.y + b.y)), h = vec2(.5 * wide + 8., .5 * (b.y - a.y));
      near = box(v, h, 9.) * R / length(outward(v, h, 9.) * far / vec2(den, 1.)); float s = cover(near, unit);
      if (s > 0.) {
        // La lampe s'y reflète comme sur la porcelaine du volet ; son reflet glisse de la charnière vers le bout, et rend le verre.
        float across = u / wide, down = Y / u_glass.w + .5, f = u_turn.z - across - .30 * (down - .5), on = 1. - smoothstep(-.035, .035, f);
        vec3 pearl = mix(v3(1.), u_flap, sat(.16 + .62 * down + .55 * (1. - across))) * (1. - .30 * (1. - across) * (.4 + .6 * down));
        vec3 glass = aero(vec2(max(X0 - u, u_glass.x + min(2. * u_turn.w, 1.5)), mid.y + Y)) + .10 * u_turn.w * u_flap * exp(-max(f, 0.) * 9.);
        top = mix(top, vec4(mix(glass, pearl, on) * (1. - .55 * sat(1.4 * u_turn.y) * exp(-(u - 14.) / 34.)), 1.), s);
      }
    }
    if (top.a < 1.) {
      // Dessous : le Bureau. Dans la place d'AERO, c'est l'image gardée, car il y est déjà ; ailleurs, l'écran lui-même.
      float room = box(p - mid, .5 * u_glass.zw, 8.), kept = covered(p, mid, .5 * u_glass.zw), dark = 1.;
      if (room > -4. * smoothstep(.94, 1., u_rest.w)) kept *= 1. - u_rest.w;
      // L'ombre de l'ensemble.
      float e = max(min(edge, frame), 0.), low = max(rim(p - vec2(0., u_rest.z), u_leaf, u_round), 0.);
      if (near < 200.) { e = min(e, max(near, 0.)); low = min(low, max(near - u_rest.z * clamp((p.y - mid.y) / 300., -1., .6), 0.)); }
      if (e < 160.) { vec3 s = mix(v3(1.), vec3(.05, .06, .09), (.30 * exp(-low / (u_rest.z * 1.545)) + .10 * exp(-e / 6.)) * u_rest.y * (1. - smoothstep(80., 128., e))); dark = dot(s, vec3(.3, .5, .2)); }
      // Comme Windows, qui mélange en sRGB.
      float T = dark < .996 ? pow(dark + 1e-6, 1. / 2.2) : 1.; keep = (1. - page) * (1. - top.a) * T * (1. - kept);
      if (keep > .996) return; // l'écran reste tel quel
      vec3 live = texture(u_aero, at(p)).rgb, base = live; if (kept > 0.) base = mix(live, texture(u_desk, at(p)).rgb, kept);
      vec3 under = toLinear(base) * dark;
      c = mix(mix(under, top.rgb, top.a), c, page);
      o0 = vec4(clamp(dither(toSrgb(c)) - keep * live, v3(0.), v3(1. - keep)), 1. - keep); return;
    }
    c = mix(top.rgb, c, page);
  }
  o0 = vec4(dither(toSrgb(c)), 1.);
}
