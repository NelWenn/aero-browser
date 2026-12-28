#version 300 es
// Le paysage de la page Nouvel onglet, en trois dessins que `home.js` sépare aux lignes `////`, tous précédés
// de cette première partie :
//  - le paysage : met en couleur cinq plans peints d'avance (`outils/panorama`) et calcule le ciel ; chaque
//    lieu (`lands/*.js`) y ajoute ses matières, son eau, ses brumes. C'est le seul qui coûte : au repos, il se
//    peint par tranches, en avance. Pour le voyage, il peint aussi chaque plan à part, d'un bout à l'autre, dans
//    une image que l'écran n'aura qu'à déplacer ;
//  - la vitre : fond une image du paysage dans la suivante, à chaque image de l'écran, et pose dessus
//    l'heure, la recherche et les widgets en verre, les rideaux de pluie ;
//  - ce qui tombe : gouttes, éclaboussures et flocons, un petit rectangle chacun.
precision highp float; precision highp int; precision highp sampler2D;
#define sat(x) clamp(x, 0.0, 1.0)
#define AT(s, q, n) textureLod(s, q, n)
// Longueur du voyage et horizon en hauteurs de page, premier plan, focale, hauteur du regard.
const float D = 5.2, Y0 = 0.55, Z0 = 6.0, F = 1.15, EYE = 1.9;
float hash12(vec2 p) { vec3 q = fract(vec3(p.xyx) * .1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
vec2 hash22(vec2 p) { vec3 q = fract(vec3(p.xyx) * vec3(.1031, .1030, .0973)); q += dot(q, q.yzx + 33.33); return fract((q.xx + q.yz) * q.zy); }
vec3 toSrgb(vec3 c) { c = sat(c); return mix(12.92 * c, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, step(0.0031308, c)); }
uniform vec2 u_res;
uniform sampler2D u_noise, u_tones;
uniform vec2 u_view[6]; // pour chaque plan et le ciel : abscisse au centre, largeur vue
uniform float u_large, u_hz, u_zoom, u_dark, u_back;
uniform vec4 u_sun; // abscisse, hauteur, lueur, disque
uniform vec4 u_moon; // abscisse, hauteur, éclat, phase
uniform vec4 u_sky; // nuages, pluie, neige, brouillard
uniform vec2 u_foot; // place du voile sous les textes du bas
uniform vec4 u_glass[5], u_pane[5]; // plaques de verre : centre et demi-côtés ; rayon, présence, neige posée dessus
vec3 tone(float r, float u) { return textureLod(u_tones, vec2(u, (r + .5) / 64.), 0.).rgb; }
#define SUN 40.
#define SHADE 42.
#define AIR 44.
#define SEA 46.
#define SHOAL 48.
#define GROUND 50.
#define MATTER 52.
#define GLOW 54.
#define FOAM 58.
#define WAYS 60.
const vec3 MOON = vec3(.90, .93, 1.);
float climb(float e) { return 31. * pow(sat(e / .62), .62); }
vec3 sky(float e, float u) { return textureLod(u_tones, vec2(u, (climb(e) + .5) / 64.), 0.).rgb; }
// Distance au bord d'une plaque, négative dedans.
float rim(int i, vec2 c) { float r = u_pane[i].x; vec2 d = abs(c) - u_glass[i].zw + r; return length(max(d, 0.)) + min(max(d.x, d.y), 0.) - r; }
// Tramage : aucune bande dans les dégradés.
float grain(vec2 at) { return (fract(52.9829189 * fract(dot(at, vec2(.06711056, .00583715)))) - .5) / 255.; }

//// le paysage
out vec4 o; // la couleur ; puis les nuages au-dessus de l'horizon, l'eau en dessous
uniform sampler2D u_p0, u_p1, u_p2, u_p3, u_p4, u_j0, u_j1, u_j2, u_j3, u_j4, u_clouds;
uniform vec4 u_box[5]; // cadre de chaque plan
uniform sampler2D u_night; uniform vec4 u_nook[5]; // les lampes d'un lieu habité, et la place de chaque plan dans leur image
uniform sampler2D u_own; // une image à soi (`own`), qui se répète en largeur
uniform vec3 u_lamps; // ce qui en est allumé : la rue, les fenêtres du soir, celles des couche-tard
uniform float u_fine; // finesse de lecture des plans quand la caméra recule
uniform float u_rise; // la caméra prend de la hauteur : le sol descend d'autant plus qu'il est proche
uniform float u_time, u_drift, u_mist, u_blur, u_wind; // `u_drift` : le chemin qu'ont fait les nuages
uniform vec2 u_free; // soleil et lune hors des chiffres
uniform float u_white; // la neige tombée au sol
uniform float u_year; // la saison : 0 au 1er janvier, 1 au 31 décembre
uniform vec2 u_at; // d'où part l'image dans la page, en points
uniform int u_only; // tout (-1), un seul plan (0 à 3), le dernier avec l'eau (4), ou le ciel (5)
vec2 orb; float u;
vec3 sun, shade, ways, lit, air; // les tons d'ici : soleil, ciel, d'où vient le jour, lueur, air
float left, wet; // ce que les plans plus proches laissent voir ; ce qui est de l'eau
// Le ciel et la lueur des astres, pour l'œil comme pour le reflet.
vec3 heaven(float e, vec2 a) {
  vec3 c = sky(e, mix(mix(u, u * u * (3. - 2. * u), u_back), .45, .75 * u_back * smoothstep(.08, .5, e))); // de loin, les ciels se fondent plus largement
  vec2 d = vec2(a.x, e) - u_sun.xy; float r = length(d * vec2(1, 1.15)), m = length(vec2(a.x, e) - u_moon.xy);
  c = mix(c, tone(GLOW, u), sat(u_sun.z * (.60 * exp(-8. * r) + .40 * exp(-2.4 * r) + .34 * exp(-1.5 * abs(d.x) - 9. * max(e, 0.)))));
  return c + vec3(.52, .66, 1.) * u_moon.z * (.13 * exp(-11. * m) + .035 * exp(-3.2 * m)); }
vec2 spot(int k, vec2 p) { vec4 b = u_box[k]; vec2 q = (vec2(u_view[k].x + p.x * u_view[k].y, p.y) - b.xy) / b.zw; return vec2(q.x, max(q.y, .002)); }
vec4 layer(sampler2D s, int k, vec2 q, float blur) {
  if (blur < .0004) return AT(s, q, u_fine);
  vec4 c = vec4(0); float n = hash12(gl_FragCoord.xy) - .5; for (int i = 0; i < 6; i++) c += AT(s, q + vec2(blur * (float(i) + n - 2.5) / 6. / u_box[k].z, 0), u_fine); return c / 6.; }
// Un plan, et la lumière qu'il reçoit (`outils/panorama`).
vec4 plan(int k, vec2 q) { return k == 0 ? layer(u_p0, 0, q, u_blur) : k == 1 ? layer(u_p1, 1, q, u_blur * .46) : k == 2 ? AT(u_p2, q, u_fine) : k == 3 ? AT(u_p3, q, u_fine) : AT(u_p4, q, u_fine); }
vec4 light(int k, vec2 q) { return k == 0 ? AT(u_j0, q, u_fine) : k == 1 ? AT(u_j1, q, u_fine) : k == 2 ? AT(u_j2, q, u_fine) : k == 3 ? AT(u_j3, q, u_fine) : AT(u_j4, q, u_fine); }
// L'ombre des nuages passe sur les pentes. `x` : l'abscisse dans le monde.
float clouded(float x, float y) { return 1. - (.50 + .3 * u_sky.x) * (1. - u_dark) * smoothstep(.50, .62, AT(u_noise, vec2(x * .011 - u_drift * .6, y), 0.).g + .12 * u_sky.x); }
vec3 moonlit(vec3 m) { return mix(m, dot(m, vec3(.3, .6, .1)) * vec3(.62, .80, 1.18), .6 * u_dark); } // la lune éteint les couleurs
// Sous un ciel couvert, la terre perd ses couleurs.
vec3 dull(vec3 s) { return mix(s, vec3(dot(s, vec3(.2126, .7152, .0722))), .6 * u_sky.x); }
// Un plan de lancer de rayons (`outils/panorama/lieux`) : sa teinte `m` sous la lumière `j` (matin, midi, soir, ciel).
vec3 relit(vec3 m, vec4 j, vec3 lamps) { return 1. - exp(-1.25 * (m * (sun * dot(j.rgb, ways) + shade * j.a) + lamps)); }
// Les lampes d'un plan : celles de la rue, puis deux heures de fenêtres. Rien dans l'image hors de sa place.
vec3 lamps(int k, vec2 q) { vec4 b = u_nook[k]; if (b.z <= 0. || u_lamps.x <= 0.) return vec3(0); vec2 a = q * b.zw + b.xy; vec3 l = AT(u_night, a, 0.).rgb; return l * l * u_lamps; }

// Ce que la neige couvre : ce qui voit le ciel, par plaques. `n` : un bruit, `s` : la part du ciel reçue.
float snowed(float s, float n) { return u_white > 0. ? smoothstep(.62, .22, 1.25 - u_white - .55 * smoothstep(.45, .95, s) + .5 * (n - .5)) : 0.; }
// L'air entre l'œil et le plan `k`, plus épais vers son pied. `haze` : son épaisseur par beau temps.
vec3 aired(int k, vec3 s, float x, float e, float haze) {
  float fk = float(k), h = haze + u_sky.y * .035 * fk + u_sky.z * .040 * fk;
  float fog = k == 0 ? 0. : smoothstep(k == 1 ? .02 : .06, k == 1 ? -.26 : k == 2 ? -.15 : -.07, e + .05 * (AT(u_noise, vec2(x * .16 + fk * .31 - u_drift, e * .5 + fk * .2), 0.).g - .5));
  return mix(s, air, sat(max(h, fog * h * 1.6) + u_mist * (.10 + .12 * fk) + u_sky.w * (k == 0 ? .10 + .30 * smoothstep(-.42, -.08, e) : .52 + .14 * fk))); }

//// le lieu, avant sa mise en place
// Il vient de `lands/*.js`, qui définit :
//  - `vec3 paint(int k, vec2 q, vec2 p, float e, out vec4 t)` : la couleur du plan `k` au point `q` de son image,
//    `p` dans la page (sol soulevé compris), `e` au-dessus de l'horizon ; `t.a` : ce qu'il couvre ;
//  - `vec3 below(vec2 p, float e)` : ce qu'on voit sous l'horizon là où il n'y a aucun plan ;
//  - `vec4 veil(int k, vec2 p, float e)` : une brume devant le plan `k` (5 : devant le ciel), couleur et force.
// Les étoiles, d'éclats inégaux, qui scintillent à peine ; et la traînée laiteuse d'un ciel pur.
vec3 stars(vec2 a) {
  vec3 c = vec3(0); float px = 1. / (u_res.y * u_zoom);
  for (int i = 0; i < 2; i++) { float k = i == 0 ? 34. : 71.; vec2 g = a * k + float(i) * 17.3, n = floor(g), h = hash22(n), j = hash22(n + 41.); float d = length(g - n - .15 - .7 * h) / k, w = pow(j.x, i == 0 ? 9. : 7.) * (i == 0 ? 1.15 : .6), s = max(px * .8, .0008 + .0006 * w * float(1 - i));
    c += w * exp(-d * d / (s * s)) * (.82 + .18 * sin(u_time * (.8 + 2.4 * j.y) + 40. * h.x)) * mix(vec3(.72, .82, 1.), vec3(1., .90, .78), j.y * j.y); }
  float band = a.y - .20 - .34 * a.x, v = AT(u_noise, a * vec2(.55, .8), 0.).g + .5 * AT(u_noise, a * 1.7, 0.).a;
  return c * mix(.35, 1.2, smoothstep(.36, .66, AT(u_noise, a * .8 + .2, 0.).g)) + vec3(.30, .38, .66) * .13 * exp(-26. * band * band) * smoothstep(.45, 1.1, v); }
// La lune : sa phase, penchée comme elle l'est à cette heure, et ses mers.
vec4 moon(vec2 a) {
  vec2 d = (a - u_moon.xy) / .025; float r = length(d); if (r > 1.1) return vec4(0);
  float t = -1.1 * u_moon.x, c = cos(t), s = sin(t); d = vec2(c * d.x + s * d.y, c * d.y - s * d.x);
  float w = sqrt(max(0., 1. - d.y * d.y)), lit = smoothstep(-.10, .10, (u_moon.w < 3.1416 ? d.x : -d.x) - cos(u_moon.w) * w), mers = AT(u_noise, d * .055 + .31, 1.).g + .5 * AT(u_noise, d * .13 + .2, 1.).r;
  return vec4(MOON * mix(.62, 1.12, smoothstep(.52, .98, mers)) * (1. - .18 * r * r), smoothstep(1.03, .97, r) * mix(.045, 1., lit)); }

void main() {
  vec2 page = (gl_FragCoord.xy + u_at) / u_res, p = page; float ys = p.y; page.x = (page.x - .5) * u_large; p = vec2(page.x, Y0 + (p.y - u_hz) * u_zoom);
  u = sat((u_view[0].x + p.x * u_view[0].y * mix(.4, 1., u_back)) / D);
  float e = p.y - Y0; if (u_only == 5) e = max(e, 1e-4); orb = vec2(u_view[5].x + p.x * u_view[5].y, e);
  sun = tone(SUN, u); shade = tone(SHADE, u); ways = tone(WAYS, u); lit = tone(GLOW, u); vec3 c = vec3(0); left = 1.; wet = 0.; float mist = 0.;
  // L'air se réchauffe du côté du soleil bas.
  air = mix(tone(AIR, u), tone(GLOW, u), .55 * u_sun.z * exp(-1.7 * abs(orb.x - u_sun.x)) * smoothstep(.55, .05, u_sun.y));

  for (int k = u_only < 0 ? 0 : u_only; k < (u_only < 0 ? 5 : min(u_only + 1, 5)) && left > .01; k++) {
    vec4 b = u_box[k]; float lift = u_rise * float[5](1., .46, .24, .14, .07)[k], ground = p.y + lift;
    vec4 v = veil(k, vec2(p.x, ground), e); c += left * v.a * v.rgb; left *= 1. - v.a;
    if (ground > b.y + b.w) continue;
    vec2 q = spot(k, vec2(p.x, ground)); if (q.y > .998) continue;
    vec4 t; vec3 s = paint(k, q, vec2(p.x, ground), e, t); if (t.a < .004) continue;
    c += left * t.a * s; left *= 1. - t.a; }
  if (u_only >= 0 && (u_only < 4 || u_only == 4 && e > 0.)) { float a = 1. - left; o = vec4(toSrgb(c / max(a, .001)) * a, a); return; }
  if (left > .01) { vec4 v = veil(5, p, e); c += left * v.a * v.rgb; left *= 1. - v.a; }
  if (left > .01) {
    vec3 f;
    if (e > 0.) {
      f = heaven(e, orb);
      vec2 a = vec2(orb.x, e); float r = length(a - u_sun.xy), clear = 1. - .85 * u_sky.x, open = smoothstep(.85, .30, u_sky.x);
      if (u_moon.z > 0.) { vec4 m = moon(a); f = mix(f, m.rgb, m.a * u_free.y * sat(u_moon.z * 3.) * smoothstep(-.01, .06, e) * open); }
      // Le soleil fond dans la brume : pas de bord, un cœur blanc que l'horizon éteint.
      f = mix(f, mix(tone(GLOW, u), vec3(1), .6) * 1.2, u_sun.w * clear * sat(u_free.x * smoothstep(.032, .004, r) * mix(.5, 1., smoothstep(-.02, .06, e)) + .74 * exp(-r * 14.)));
      // Les voiles hauts, puis les nuages, en volume : leur flanc prend la lumière, et leur bord s'allume près du soleil.
      vec2 w = vec2(orb.x * .30 - u_drift, (e - .035) / .50); vec4 n = AT(u_clouds, w, u_fine); float cirrus = AT(u_clouds, vec2(orb.x * .17 - u_drift * .25 + .3, e * 1.5), u_fine).b;
      f = mix(f, mix(f, lit, .72), cirrus * smoothstep(.06, .24, e) * (.42 + .4 * u_sky.x) * mix(1., .35, u_dark));
      // Sous la pluie et la neige, un plafond bas, presque sans bord.
      float roof = smoothstep(0., .45, max(u_sky.y, u_sky.z)), cover = AT(u_noise, vec2(orb.x * .11 - u_drift * .7, e * .5), 0.).g, body = sat(n.r * mix(1., .7, u_dark) + u_sky.x * smoothstep(1.12 - u_sky.x, .55, cover) * .9 + .5 * roof);
      float veil = body * smoothstep(.02, .10, e) * mix(smoothstep(.46, .26, e), 1., u_sky.x);
      mist = veil; vec3 grey = mix(mix(f, shade, .30), tone(AIR, u), .35 * u_sky.x); f = mix(f, mix(grey, lit, sat(.16 + .10 * roof + 1.05 * n.g * mix(1., .45, u_sky.x) * (1. - .55 * roof) * sat(n.r / max(body, .001)) + .5 * u_sun.w * exp(-7. * r) * (1. - n.r))), veil * mix(.86, .94, u_sky.x));
      // Les étoiles, que les nuages éteignent. Aucune dans l'image réduite du verre : grande comme un de ses
      // points, elle y ferait une tache.
      if (u_dark > 0.) { float m = length(a - u_moon.xy); f += stars(a) * u_dark * open * smoothstep(2.5, 1.5, u_fine) * smoothstep(.03, .34, e) * smoothstep(.26, .02, veil) * (1. - .7 * u_moon.z * exp(-4. * m)) * (u_moon.z > 0. ? smoothstep(.025, .029, m) : 1.); }
    } else f = below(p, e);
    f = mix(f, air, (e > 0. ? mix(.98, .88, smoothstep(.10, .5, e)) : .72) * u_sky.w); // rien de lointain n'y est plus clair que le ciel
    c += left * f; }
  // Caméra reculée : le sol se prolonge sous les dossiers, le ciel s'assombrit sous la barre.
  if (u_back > 0.) c = mix(c, tone(GROUND, smoothstep(-.12, 1.12, (u_view[0].x + p.x * u_view[0].y) / D)), smoothstep(mix(.02, .30, u_back), mix(-.02, .04, u_back), p.y)) * mix(1., .4, u_back * smoothstep(.72, 1., ys)); // il se retire avec elle
  o = vec4(toSrgb(c) + grain(gl_FragCoord.xy), u_only >= 0 ? 1. : e > 0. ? mist * left : wet);
}

//// la vitre
out vec4 o;
uniform sampler2D u_from, u_to, u_digits, u_soft;
uniform float u_mix, u_bare; uniform vec4 u_part; // où l'on en est d'une image à l'autre, et ce que chacune occupe de sa toile
uniform vec4 u_low; // le voile sous les textes du bas : couleur et force
uniform vec4 u_face, u_ink, u_high, u_shade; uniform float u_split; // la date et l'heure : leur cadre dans la page, leur encre, l'ombre de chacune, et ce qui les sépare
// Les chiffres flous. Une seule lecture d'une image si réduite en montrerait les cases : quatre, à un demi-point, les fondent.
float halo(vec2 t, float n) { vec2 d = .5 * exp2(n) / vec2(textureSize(u_digits, 0)), k = vec2(d.x, -d.y); return .25 * (AT(u_digits, t + d, n).r + AT(u_digits, t - d, n).r + AT(u_digits, t + k, n).r + AT(u_digits, t - k, n).r); }
uniform vec4 u_tint, u_fall; // teinte du verre ; temps qui passe, penchant de la pluie, éclair et sa place
// `u_bare` : le paysage s'efface, jusqu'à ne laisser que ce qui se pose dessus (le voyage, où des images le
// remplacent). Chaque couleur est donc à quatre voix, déjà multipliée par sa force.
// Le petit paysage, lu en courbe : aucune marche dans le flou.
vec3 soft(vec2 q) {
  const vec2 N = vec2(150, 100); q = q * N - .5; vec2 f = fract(q), i = floor(q), f2 = f * f, f3 = f2 * f, w0 = (1. - f) * (1. - f) * (1. - f) / 6., w1 = (4. - 6. * f2 + 3. * f3) / 6., w2 = (1. + 3. * f + 3. * f2 - 3. * f3) / 6., w3 = f3 / 6., g0 = w0 + w1, g1 = w2 + w3, h0 = (i - .5 + w1 / g0) / N, h1 = (i + 1.5 + w3 / g1) / N;
  return (AT(u_soft, h0, 0.).rgb * g0.x + AT(u_soft, vec2(h1.x, h0.y), 0.).rgb * g1.x) * g0.y + (AT(u_soft, vec2(h0.x, h1.y), 0.).rgb * g0.x + AT(u_soft, h1, 0.).rgb * g1.x) * g1.y; }
// La neige se pose sur le haut des plaques, en bourrelet inégal que les coins ne retiennent pas.
vec4 heap(vec4 g, vec2 c, int i, float px) {
  float r = u_pane[i].x, x = abs(c.x) - u_glass[i].z + r, y = c.y - u_glass[i].w + (x > 0. ? r - sqrt(max(r * r - x * x, 0.)) : 0.);
  float n = AT(u_noise, vec2(c.x * .9 + float(i) * .37, .21), 1.).r, h = u_pane[i].z * u_pane[i].y * (.0050 + .0135 * n) * smoothstep(.95 * r, .25 * r, x), foot = -.22 * h - .0006 * sin(c.x * 60. + 9. * n);
  float a = smoothstep(h + px, h - px, y) * smoothstep(foot - px, foot + px, y) * smoothstep(0., 2. * px, h);
  return mix(g, vec4(mix(vec3(.86, .90, .96), vec3(1), smoothstep(foot, .55 * h, y)) * mix(1., .72, u_dark), 1), a); }
// Une plaque de verre : ce qui est derrière, flou, que le bord courbe ; un filet de lumière du côté du soleil.
vec4 glass(vec4 g, vec2 q, float px) {
  for (int i = 0; i < 5; i++) { vec4 b = u_glass[i]; float on = u_pane[i].y, r = u_pane[i].x; if (on < .004) continue;
    vec2 c = q - b.xy; float s = rim(i, c);
    if (s > .09) continue;
    if (s > 0.) g = mix(g, vec4(0, 0, 0, 1), .20 * on * exp(-max(rim(i, c + vec2(0, .012)), 0.) * 46.));
    float in_ = smoothstep(.75 * px, -.75 * px, s) * on;
    if (in_ > 0.) {
      vec2 d = abs(c) - b.zw + r, n = d.x > 0. && d.y > 0. ? normalize(d) : d.x > d.y ? vec2(1, 0) : vec2(0, 1); n *= sign(c);
      float edge = smoothstep(-.020, 0., s), side = dot(n, normalize(vec2(u_sun.x * (1. - u_dark) + u_moon.x * u_dark - b.x, .42)));
      vec4 v = vec4(0); if (u_bare < 1.) { v.rgb = soft((q - n * edge * edge * .050) / vec2(u_large, 1) + vec2(.5, 0)); v = vec4(mix(vec3(dot(v.rgb, vec3(.3, .6, .1))), v.rgb, 1.28), 1) * (1. - u_bare); }
      v = mix(v, vec4(u_tint.rgb, 1), u_tint.a) + .05 * edge * edge;
      v += smoothstep(1.6 * px, 0., abs(s + .9 * px)) * (.10 + .42 * sat(side) + .12 * sat(-side)) * mix(1., .62, u_dark);
      g = mix(g, v, in_); }
    if (u_pane[i].z > 0.) g = heap(g, c, i, px); }
  return g; }

void main() {
  vec2 uv = gl_FragCoord.xy / u_res, page = vec2((uv.x - .5) * u_large, uv.y); float ys = uv.y;
  vec4 land = AT(u_to, min(uv * u_part.zw, u_part.zw - .5 / u_res), 0.); if (u_mix < 1.) land = mix(AT(u_from, min(uv * u_part.xy, u_part.xy - .5 / u_res), 0.), land, u_mix);
  land *= 1. - u_bare; vec4 g = vec4(land.rgb, 1. - u_bare); float x = page.x, e = (ys - u_hz) * u_zoom, u = sat((u_view[0].x + x * u_view[0].y * mix(.4, 1., u_back)) / D);
  vec2 orb = vec2(u_view[5].x + x * u_view[5].y, e);
  // Au loin, la pluie et la neige ne sont plus que des rideaux qui passent.
  float far = u_sky.y + .7 * u_sky.z; if (far > 0.) {
    float t = u_fall.x, lean = x + ys * u_fall.y; vec4 fine = u_sky.y > u_sky.z ? vec4(5.2, .30, .62, 1.) : vec4(1.7, 1.5, .10, .7); // des fils, ou un poudroiement
    float veil = AT(u_noise, vec2(lean * .34 - t * .021, ys * .10 + t * .05 * fine.w), 0.).g, thread = AT(u_noise, vec2(lean, ys) * fine.xy + vec2(0, t * fine.z), 0.).r * AT(u_noise, vec2(lean, ys) * fine.xy * vec2(.6, .73) + vec2(.4, t * fine.z * .73), 0.).a;
    g = mix(g, vec4(toSrgb(mix(tone(AIR, u), vec3(1), .30)), 1), sat(far * smoothstep(.30, .78, veil) * (.05 + .62 * thread)) * mix(1., .55, smoothstep(u_foot.x, u_foot.y, ys)) * (1. - u_back)); }
  // Des bancs de brouillard, devant la terre comme devant l'eau.
  if (u_sky.w > 0.) { float t = u_fall.x, a = AT(u_noise, vec2(x * .16 - t * .0075, e * .55 + .3), 0.).g, b = AT(u_noise, vec2(x * .29 - t * .0130 + .5, e * .9), 0.).a;
    g = mix(g, vec4(toSrgb(mix(tone(AIR, u), vec3(1), .18)), 1), u_sky.w * (1. - u_back) * smoothstep(.40, .80, .62 * a + .55 * b) * smoothstep(.36, .0, abs(e + .06)) * .92); }
  // L'éclair : il éclaire les nuages de l'intérieur, autour de l'endroit où il tombe.
  if (u_fall.z > 0.) { float d = orb.x - u_fall.w; g = mix(g, vec4(.93, .97, 1, 1), .86 * u_fall.z * (step(0., e) * (.20 + .80 * land.a + .40 * u_bare) * exp(-3.2 * d * d - 1.2 * e) + .10)); }
  g = mix(g, vec4(u_low.rgb, 1), u_low.a * smoothstep(u_foot.x, u_foot.y, ys));
  // L'heure est dans le ciel : une ombre douce l'en détache, l'air prend son pied, les nuages passent devant.
  vec2 t = (page - u_face.xy) / u_face.zw;
  if (u_ink.a > 0. && t.x > 0. && t.x < 1. && t.y > 0. && t.y < 1.) { float n = log2(u_face.w * u_res.y), top = smoothstep(u_split - .07, u_split + .05, t.y);
    // L'ombre de l'heure monte en s'éteignant derrière la date, qui a la sienne, plus serrée.
    vec2 rim = smoothstep(vec2(0), vec2(.12), min(t, vec2(1. - t.x, 1))); float edge = u_ink.a * rim.x * rim.y;
    g = mix(g, vec4(u_shade.rgb, 1), u_shade.a * edge * smoothstep(u_split + .28, u_split - .06, t.y) * sat(1.05 * halo(t + vec2(0, .008), n - 4.2) + .75 * halo(t + vec2(0, .02), n - 2.8)));
    g = mix(g, vec4(u_high.rgb, 1), u_high.a * edge * top * sat(1.9 * halo(t + vec2(0, .012), n - 5.) + .7 * halo(t, n - 3.8)));
    float foot = smoothstep(u_split, .16, t.y) * (1. - top); vec3 k = mix(u_ink.rgb, toSrgb(tone(AIR, u)), .20 * foot); k = mix(k, toSrgb(tone(GLOW, u)), foot * sat(.42 * land.a + .30 * u_sun.z * exp(-3. * length(orb - u_sun.xy)))); g = mix(g, vec4(k, 1), AT(u_digits, t, 0.).r * u_ink.a); }
  g = glass(g, page, 1. / u_res.y); o = sat(vec4(g.rgb + grain(gl_FragCoord.xy + 17.) * g.a, g.a));
}

//// ce qui tombe
// Aucune donnée : le numéro d'une goutte dit tout d'elle. `u_kind` : pluie, éclaboussures au sol, embruns sur
// les plaques, neige. Les longueurs sont en hauteurs de page.
uniform int u_kind; uniform float u_most; uniform vec4 u_fall; uniform float u_pan;
flat out float v_near; out vec2 v_at; out float v_seen;
void main() {
  float i = float(gl_InstanceID), t = u_fall.x, rank = i / u_most, k = 0., wide = u_large + .3; vec2 q = vec2(gl_VertexID & 1, gl_VertexID >> 1), h = hash22(vec2(i, 3.7)), j = hash22(vec2(i, 91.3)), at, half_, up = vec2(0, 1);
  float px = 1. / u_res.y, d, seen = smoothstep(rank, rank + .10, u_kind == 3 ? u_sky.z : u_sky.y); v_at = q * 2. - 1.;
  if (u_kind == 0) { // une goutte : un trait que sa vitesse étire, plus long et plus net de près
    d = pow(h.x, 1.5); float speed = mix(.95, 2.5, d), len = speed * .034, foot = mix(u_hz - .05, -.10, sqrt(d)), way = 1.06 - foot, c = t * speed / way + h.y, n = floor(c), y = 1.04 - fract(c) * way;
    up = normalize(vec2(u_fall.y * mix(.7, 1.1, d), 1.));
    at = vec2((fract(hash12(vec2(i, n)) + (up.x * (y - .5) - u_pan * mix(.12, .9, d)) / wide) - .5) * wide, y); at += up * len * .5;
    float w = mix(.50, 1.35, d * d) * .00125; half_ = vec2(max(w, px), len * .5); seen *= mix(.20, .46, d) * min(1., w / px) * smoothstep(.0, .05, y - foot); }
  else if (u_kind == 1) { // là où elle touche : un rond dans l'eau, une couronne sur le sol
    float life = mix(.30, .52, j.x), c = t / (life * mix(1.3, 2.2, j.y)) + h.x, n = floor(c); k = fract(c) * mix(1.3, 2.2, j.y); vec2 g = hash22(vec2(i, n)); d = pow(g.y, 1.4);
    at = vec2((fract(g.x - u_pan / wide) - .5) * wide, mix(u_hz - .035, .015, d)); float r = mix(.0025, .017, d); half_ = vec2(r, r * .8); at.y += r * .5; seen *= step(k, 1.) * mix(.35, .75, d); }
  else if (u_kind == 2) { // elle rebondit sur le haut du verre
    int p = gl_InstanceID % 5; vec4 b = u_glass[p]; float life = mix(.20, .34, j.x), c = t / (life * 1.7) + h.x, n = floor(c); k = fract(c) * 1.7; vec2 g = hash22(vec2(i, n)); d = .8; float x = (g.x * 2. - 1.) * (b.z - .4 * u_pane[p].x), s = k * life;
    at = b.xy + vec2(x + (g.y - .5) * .30 * s, b.w + mix(.10, .24, hash12(vec2(n, i))) * s - .62 * s * s); half_ = vec2(max(mix(.0012, .0021, h.y), px)); seen *= step(k, 1.) * (1. - k * k) * step(.5, u_pane[p].y); }
  else { // un flocon : il hésite, il dérive ; tout près, il est flou
    d = pow(h.x, 2.6); float speed = mix(.040, .150, d) * mix(.8, 1.2, j.x), foot = mix(u_hz - .04, -.05, sqrt(d)), way = 1.05 - foot, c = t * speed / way + h.y, n = floor(c), y = 1.02 - fract(c) * way;
    at = vec2((fract(hash12(vec2(i, n)) + (u_fall.y * (y - .5) * 2.2 - u_pan * mix(.12, .9, d)) / wide) - .5) * wide + sin(t * mix(.5, 1.5, j.y) + i) * mix(.004, .020, d) + sin(t * mix(1.7, 2.9, j.x) + 2. * i) * .003, y);
    half_ = vec2(max(mix(.0011, .0100, d), px)); seen *= mix(.95, .42, smoothstep(.25, .9, d)) * smoothstep(.0, .06, y - foot); }
  v_near = u_kind == 1 ? k : d; v_seen = seen * (1. - u_back);
  at += half_.x * v_at.x * vec2(up.y, -up.x) + half_.y * v_at.y * up;
  gl_Position = v_seen > .003 ? vec4(at.x / u_large * 2., at.y * 2. - 1., 0, 1) : vec4(2, 2, 2, 1);
}

//// sa couleur
out vec4 o;
uniform int u_kind; uniform sampler2D u_to; uniform vec4 u_part; uniform float u_bare;
flat in float v_near; in vec2 v_at; in float v_seen;
void main() {
  vec2 uv = gl_FragCoord.xy / u_res, page = vec2((uv.x - .5) * u_large, uv.y); float a, r = length(v_at), u = sat((u_view[0].x + page.x * u_view[0].y * .4) / D);
  // Ce qui passe derrière une plaque s'y perd.
  if (u_kind != 2) for (int i = 0; i < 5; i++) if (u_pane[i].y > .5 && rim(i, page - u_glass[i].xy) < 0.) discard;
  if (u_kind == 0) a = smoothstep(1., .25, abs(v_at.x)) * smoothstep(-1., -.86, v_at.y) * pow(.5 - .5 * v_at.y, 1.3);
  else if (u_kind == 1) { float k = v_near, w = .16;
    float ring = smoothstep(w, 0., abs(length(vec2(v_at.x, (v_at.y + .6) / .34)) - .15 - .8 * k)) * (1. - k) * (1. - k), y = -.6 + 3.4 * k * (1. - k);
    a = mix(.7 * (1. - k) * smoothstep(.20, .06, length(vec2(abs(v_at.x) - .10 - .62 * k, v_at.y - y))), ring, smoothstep(.3, .7, AT(u_to, uv * u_part.zw, 0.).a * (1. - u_bare))); }
  else if (u_kind == 2) a = smoothstep(1., .5, r);
  else a = smoothstep(1., mix(.55, 0., smoothstep(.15, .7, v_near)), r);
  o = vec4(toSrgb(mix(tone(AIR, u), vec3(1), u_kind == 3 ? .74 : .52)) * (u_kind == 3 ? mix(1., .86, u_dark) : 1.), a * v_seen);
}
