// La marée : une encre sur du papier, et le logo en réserve. Une seule source pour les deux images
// d'AERO : l'installateur (HLSL, traduit et compilé par build.rs) et l'accueil (WebGL 2, tide.js).
//
// `//# nom [sorties]` ouvre une section, `//+ nom` y recopie une autre. Chaque passe écrit `o0`
// (et `o1`) dans `shade()`, au point `frag`, en pixels, y vers le bas.
// Pour rester lisible par les deux langages : pas de constructeur à une seule valeur (`vec3(0.)`),
// seulement v2, v3, v4 ; uniformes en float, vecN et sampler2D ; textures lues par `texture` et
// `texelFetch(t, i, 0)`.

//# common
#define PI 3.14159265359
#define sat(x) clamp(x, 0.0, 1.0)
uniform vec2 u_res;   // taille de la cible, en pixels
uniform vec2 u_size;  // taille de la scène, en DIP
uniform float u_time; // secondes
uniform float u_frame;
uniform vec4 u_win;   // fenêtre : x, y, largeur, hauteur
uniform float u_rad;  // rayon de ses coins
uniform sampler2D u_mark; // distances à l'aile et au volet
vec2 v2(float x) { return vec2(x, x); }
vec3 v3(float x) { return vec3(x, x, x); }
vec4 v4(float x) { return vec4(x, x, x, x); }
// Position du pixel sur la scène, et lecture d'une cible à une position de la scène.
vec2 px() { return frag / u_res * u_size; }
vec2 at(vec2 p) { return p / u_size; }
vec4 mod289(vec4 x) { return x - floor(x * (1.0 / 289.0)) * 289.0; }
vec4 perm4(vec4 x) { return mod289(((x * 34.0) + 10.0) * x); }
// Bruit simplex 3D, de -1 à 1, dérivable.
float snoise(vec3 v) {
  vec2 C = vec2(1.0 / 6.0, 1.0 / 3.0);
  vec3 i = floor(v + dot(v, C.yyy)), x0 = v - i + dot(i, C.xxx);
  vec3 g = step(x0.yzx, x0.xyz), l = 1.0 - g, i1 = min(g, l.zxy), i2 = max(g, l.zxy);
  vec3 x1 = x0 - i1 + C.x, x2 = x0 - i2 + C.y, x3 = x0 - 0.5;
  i = i - floor(i * (1.0 / 289.0)) * 289.0;
  vec4 p = perm4(perm4(perm4(i.z + vec4(0.0, i1.z, i2.z, 1.0)) + i.y + vec4(0.0, i1.y, i2.y, 1.0)) + i.x + vec4(0.0, i1.x, i2.x, 1.0));
  vec4 j = p - 49.0 * floor(p * (1.0 / 49.0)), x_ = floor(j * (1.0 / 7.0)), y_ = floor(j - 7.0 * x_);
  vec4 x = x_ * (2.0 / 7.0) + 0.5 / 7.0 - 1.0, y = y_ * (2.0 / 7.0) + 0.5 / 7.0 - 1.0, h = 1.0 - abs(x) - abs(y);
  vec4 b0 = vec4(x.xy, y.xy), b1 = vec4(x.zw, y.zw), s0 = floor(b0) * 2.0 + 1.0, s1 = floor(b1) * 2.0 + 1.0, sh = -step(h, v4(0.0));
  vec4 a0 = b0.xzyw + s0.xzyw * sh.xxyy, a1 = b1.xzyw + s1.xzyw * sh.zzww;
  vec3 g0 = vec3(a0.xy, h.x), g1 = vec3(a0.zw, h.y), g2 = vec3(a1.xy, h.z), g3 = vec3(a1.zw, h.w);
  vec4 n = 1.79284291400159 - 0.85373472095314 * vec4(dot(g0, g0), dot(g1, g1), dot(g2, g2), dot(g3, g3));
  g0 *= n.x; g1 *= n.y; g2 *= n.z; g3 *= n.w;
  vec4 m = max(0.5 - vec4(dot(x0, x0), dot(x1, x1), dot(x2, x2), dot(x3, x3)), v4(0.0)); m = m * m;
  return 105.0 * dot(m * m, vec4(dot(g0, x0), dot(g1, x1), dot(g2, x2), dot(g3, x3)));
}
// Distances signées (négatives dedans) à l'aile (x) et au volet (y), en unités du logo : centre en
// 0, y vers le bas, sa boîte va de -1 à 1 ; la texture couvre de -1.5 à 1.5.
vec2 wingflap(vec2 p) { vec2 q = clamp(p, v2(-1.5), v2(1.5)); return texture(u_mark, q / 3.0 + 0.5).rg + length(p - q); }
float box(vec2 p, vec2 half_, float r) { vec2 q = abs(p) - half_ + r; return length(max(q, v2(0.0))) + min(max(q.x, q.y), 0.0) - r; }
float windowEdge(vec2 p) { return box(p - u_win.xy - 0.5 * u_win.zw, 0.5 * u_win.zw, u_rad); }
float cover(float d, float unit) { return sat(0.5 - d / unit); }
vec3 toLinear(vec3 c) { return mix(c / 12.92, pow((c + 0.055) / 1.055, v3(2.4)), step(v3(0.04045), c)); }
vec3 toSrgb(vec3 c) { c = sat(c); return mix(12.92 * c, 1.055 * pow(max(c, v3(1e-6)), v3(1.0 / 2.4)) - 0.055, step(v3(0.0031308), c)); }
vec3 unoklab(vec3 c) {
  vec3 l = vec3(c.x + .3963377774 * c.y + .2158037573 * c.z, c.x - .1055613458 * c.y - .0638541728 * c.z, c.x - .0894841775 * c.y - 1.2914855480 * c.z);
  l = l * l * l;
  return vec3(dot(l, vec3(4.0767416621, -3.3077115913, .2309699292)), dot(l, vec3(-1.2684380046, 2.6097574011, -.3413193965)), dot(l, vec3(-.0041960863, -.7034186147, 1.7076147010)));
}
// Tramage, en sRGB, juste avant l'écran : supprime les bandes des dégradés.
vec3 dither(vec3 c) {
  vec2 q = frag + (u_frame - 64.0 * floor(u_frame / 64.0)) * 5.588238;
  return c + (fract(52.9829189 * fract(dot(q, vec2(0.06711056, 0.00583715)))) - 0.5) / 255.0;
}

//# fluid
uniform vec4 u_dom;      // domaine simulé : x, y, l, h en DIP, y vers le bas
uniform vec2 u_n;        // cellules
uniform float u_dt, u_h; // pas de temps (s), taille d'une cellule (DIP)
uniform vec3 u_logo, u_move; // logo : centre, demi-taille ; sa vitesse : translation, dilatation
uniform vec2 u_dir;      // axe du courant, qui tourne de u_bend en passant le logo
uniform float u_bend;
float solid(vec2 p) { vec2 d = wingflap((p - u_logo.xy) / u_logo.z); return min(d.x, d.y) * u_logo.z; }
vec2 solidMove(vec2 p) { return u_move.xy + (p - u_logo.xy) * u_move.z; }
// Sillage des pointes du logo (1 au contact, étiré vers l'aval) : la matière s'y mélange davantage.
float tip1(vec2 l, vec2 c) { vec2 t = l - c; t /= vec2(t.x > 0.0 ? .95 : .14, .26); return exp(-dot(t, t)); }
float tips(vec2 p) {
  vec2 l = (p - u_logo.xy) / u_logo.z;
  return max(max(tip1(l, vec2(-.82, .85)), tip1(l, vec2(.83, .85))), max(tip1(l, vec2(.22, -.56)), tip1(l, vec2(-.1, -.8))));
}
vec2 pos(vec2 g) { return u_dom.xy + g * u_h; }
vec2 bent(vec2 p, vec2 v) { float a = u_bend * smoothstep(-1.2, 2.2, (p.x - u_logo.x) / u_logo.z); return vec2(v.x * cos(a) - v.y * sin(a), v.x * sin(a) + v.y * cos(a)); }
// Derrière le logo, dans l'axe du courant : 1 là où il ne doit rester qu'une nappe.
float wake(vec2 p) {
  vec2 dir = bent(p, u_dir), l = (p - u_logo.xy) / u_logo.z;
  return smoothstep(.2, 1., dot(l, dir)) * mix(1., .5, smoothstep(.7, 1.3, abs(dot(l, vec2(-dir.y, dir.x)))));
}
vec2 flow(sampler2D v, vec2 g) { return vec2(texture(v, (g + vec2(.5, 0.)) / u_n).x, texture(v, (g + vec2(0., .5)) / u_n).y); }
// Jamais de lecture dans le logo : on en ressort par le bord le plus proche.
vec2 ashore(vec2 b) {
  vec2 p = pos(b); float d = solid(p) - u_h;
  if (d < 0.) { vec2 n = vec2(solid(p + vec2(2., 0.)) - solid(p - vec2(2., 0.)), solid(p + vec2(0., 2.)) - solid(p - vec2(0., 2.))); b -= n / max(length(n), .01) * max(d, -9. * u_h) / u_h; }
  return b;
}
// D'où vient la matière qui se trouve en g (sens 1), ou où elle va (sens -1).
vec2 trace(sampler2D v, vec2 g, float way) { float k = way * u_dt / u_h; vec2 b = g - k * flow(v, g - .5 * k * flow(v, g)); return ashore(b); }
ivec2 lim(ivec2 i, ivec2 hi) { return clamp(i, ivec2(0, 0), hi); }

//# inlet
// Ce qui arrive d'amont : encre (quantité, étiquette de pli, relief) et part d'éclat.
uniform vec2 u_src;  // point de la source
uniform vec4 u_band; // décalage, demi-largeur, quantité, chemin parcouru
vec4 inlet(vec2 p) {
  vec2 r = p - u_src; float H = u_band.y, big = smoothstep(20.0, 80.0, H);
  float e = dot(r, vec2(-u_dir.y, u_dir.x)) - u_band.x, w = u_band.w - dot(r, u_dir) / 220.0;
  e += .10 * H * snoise(vec3(w * .30, 1.7, 0.0));
  float n = snoise(vec3(e / 620.0, w * .15, 4.0)), m = snoise(vec3(e / 420.0 + 9.0, w * .20, 8.0)), k = e / H;
  float edge = smoothstep(-1.05, -.75, k) * (1.0 - smoothstep(.20, 1.08, k));
  float q = edge * u_band.z * (1.0 + big * (.22 * n + .12 * m));
  return vec4(q, 1.2 * e / max(H, 130.0) + .24 * big * n, m, big * smoothstep(.25, .9, snoise(vec3(e / 260.0, w * .16, 21.0))));
}

//# crest
// La crête d'une vague qui traverse la scène ; négatif derrière elle.
uniform vec4 u_wave; // abscisse du front, demi-hauteur (1 = tout l'écran), retrait vers la fenêtre, épaisseur
float rough(vec2 p) { return 52. * snoise(vec3(p.y / 560., u_time * .8, 3.)) + 16. * snoise(vec3(p.y / 260., p.x / 900., u_time * 1.1 + 9.)); }
float crest(vec2 p, float rough_) {
  float k = u_size.x / 1440., y = 2. * p.y / u_size.y - 1.08, a = abs(y) / u_wave.y, fall = 520. * k;
  float x = u_wave.x - fall * a * a * a + rough_, s = fall * 3. * a * a * 2. / (u_size.y * u_wave.y);
  return (p.x - x) / sqrt(1. + s * s);
}
// 1 devant la crête, 0 derrière. Son relief (68 px au plus) ne se calcule que près d'elle.
float ahead(vec2 p) {
  if (u_wave.x > 5e4) return 0.; // rien ne passe
  float d = crest(p, 0.); if (abs(d) < 100.) d = crest(p, rough(p));
  return smoothstep(-30., 30., d);
}

//# tints
// Couleur d'avant, couleur d'après, en absorption : la crête les sépare.
uniform vec3 u_main[2], u_cold[2];
vec3 dyeAt(float old, float cold) { return mix(mix(u_main[1], u_cold[1], cold), mix(u_main[0], u_cold[0], cold), old); }

//# ink
// Lumière à travers une épaisseur d'encre.
vec3 dyed(vec3 k, float d) { float e = max(d - .85, 0.); return k * d + e * e / (1. + .5 * e) * (1. - k / max(max(k.r, max(k.g, k.b)), .01)) * (k.b <= min(k.r, k.g) ? 1. : .3); }

//# fold
float fold(float x, float w, float crisp) { x = fract(x); float s = max(crisp, w * 1.6); return smoothstep(0., 1. - s, x) * (1. - smoothstep(1. - s, 1., x)); }

//# cubic
// Lecture bicubique : l'encre, moins fine que l'écran, reste sans facettes.
vec4 cubic(sampler2D t, vec2 n, vec2 q) {
  vec2 p = q * n, c = floor(p - .5) + .5, f = p - c, w0 = f * (-.5 + f * (1. - .5 * f)), w1 = 1. + f * f * (-2.5 + 1.5 * f), w2 = f * (.5 + f * (2. - 1.5 * f)), w3 = f * f * (-.5 + .5 * f), w12 = w1 + w2;
  vec2 a = (c - 1.) / n, b = (c + w2 / w12) / n, d = (c + 2.) / n;
  vec4 s = texture(t, vec2(b.x, a.y)) * w12.x * w0.y + texture(t, vec2(a.x, b.y)) * w0.x * w12.y + texture(t, b) * w12.x * w12.y + texture(t, vec2(d.x, b.y)) * w3.x * w12.y + texture(t, vec2(b.x, d.y)) * w12.x * w3.y;
  return s / (w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y);
}

//# near
uniform sampler2D u_w;
vec4 W(ivec2 i) { return texelFetch(u_w, i, 0); }
// Loin du logo, tout est ouvert : inutile d'y lire les faces. Il ne touche jamais le bord du domaine.
bool open_(ivec2 i) { return W(i).z > 4. * u_h; }

// ------------------------------------------------------------------------------- Le courant

//# walls
//+ fluid
// Part ouverte de chaque face d'une cellule.
float gap(float a, float b) { return a > 0. ? (b > 0. ? 1. : a / (a - b)) : (b > 0. ? b / (b - a) : 0.); }
void shade() {
  vec2 g = frag - .5; float a = solid(pos(g)), b = solid(pos(g + vec2(1., 0.))), c = solid(pos(g + vec2(0., 1.)));
  vec2 w = vec2(gap(a, c), gap(a, b)); o0 = vec4(w * step(v2(.08), w), solid(pos(g + .5)), 1.);
}

//# carry 2
//+ fluid
// Le courant porté par lui-même, et le chemin de chaque face, que la correction reprend.
uniform sampler2D u_v;
void shade() {
  vec2 a = frag - vec2(.5, 0.), b = frag - vec2(0., .5), i = trace(u_v, a, 1.), j = trace(u_v, b, 1.);
  o0 = vec4(flow(u_v, i).x, flow(u_v, j).y, 0., 0.); o1 = vec4(i - a, j - b);
}

//# push
//+ fluid
// Correction de MacCormack, bornée par les voisins d'origine, puis les forces : vent, encre, pointeur.
uniform sampler2D u_v, u_hat, u_path, u_ink;
uniform vec2 u_wind, u_dwind, u_jet, u_mousev;
uniform vec3 u_grip, u_roll; // cisaillement, onde qui enroule le front, sa hauteur
uniform vec4 u_mouse;        // position, rayon, force
// Bornes d'une composante, là d'où elle vient.
vec2 span(int k, vec2 q) {
  ivec2 i = ivec2(floor(q)), hi = ivec2(u_n) - 1; float lo = 1e9, up = -1e9;
  for (int j = 0; j < 4; j++) { float x = texelFetch(u_v, lim(i + ivec2(j & 1, j >> 1), hi), 0)[k]; lo = min(lo, x); up = max(up, x); }
  return vec2(lo, up);
}
void shade() {
  ivec2 c = ivec2(frag), hi = ivec2(u_n) - 1; vec2 a = frag - vec2(.5, 0.), b = frag - vec2(0., .5), g = frag - .25, p = pos(g);
  vec4 from = texelFetch(u_path, c, 0); vec2 x = span(0, a + from.xy - vec2(0., .5)), y = span(1, b + from.zw - vec2(.5, 0.)), i = trace(u_v, a, -1.), j = trace(u_v, b, -1.);
  vec2 back = vec2(flow(u_hat, i).x, flow(u_hat, j).y), calm = .25 * (texelFetch(u_hat, lim(c + ivec2(-1, 0), hi), 0) + texelFetch(u_hat, lim(c + ivec2(1, 0), hi), 0) + texelFetch(u_hat, lim(c + ivec2(0, -1), hi), 0) + texelFetch(u_hat, lim(c + ivec2(0, 1), hi), 0)).xy;
  float tip = tips(p), keen = smoothstep(1.5, 5., solid(p) / u_h) * (1. - tip), ink = sat(texture(u_ink, g / u_n).r * 1.4);
  vec2 u = mix(clamp(texelFetch(u_hat, c, 0).xy + .5 * keen * (texelFetch(u_v, c, 0).xy - back), vec2(x.x, y.x), vec2(x.y, y.y)), calm, mix(mix(.3, .08, keen), .6, tip));
  // Les forces varient lentement : une seule fois pour les deux composantes.
  vec2 wind = bent(p, u_wind), jet = bent(p, u_jet);
  vec2 want = mix(wind, jet * (1. + u_roll.x * snoise(vec3(p / 260. - vec2(u_time * .5, 0.), u_time * .2)) + u_roll.y * cos((p.y - u_roll.z - (p.x - u_logo.x) * u_jet.y / max(u_jet.x, 1.)) / 86.)), ink); float rate = mix(u_grip.x, u_grip.y, ink);
  float by = 1. - smoothstep(.2, 2.1, length((p - u_logo.xy) / u_logo.z - vec2(.6, .1)) - .9); want = mix(want, jet, by); rate = mix(rate, u_grip.z, by);
  vec2 rim = min(g, u_n - g), m = (p - u_mouse.xy) / u_mouse.z; rate += 6. * (1. - smoothstep(0., 14., min(rim.x, rim.y)));
  o0 = vec4(mix(u + u_dwind, want, 1. - exp(-rate * u_dt)) + u_mousev * u_mouse.w * exp(-dot(m, m)), 0., 0.);
}

//# diverge
//+ fluid
//+ near
// Ce qui entre ou sort de chaque cellule. Comme la pression : quatre cellules par point.
uniform sampler2D u_v;
vec2 V(ivec2 i, bool far) {
  i = min(i, ivec2(u_n) - 1); vec2 v = texelFetch(u_v, i, 0).xy; if (far) return v;
  return mix(solidMove(pos(vec2(i) + .5)), v, W(i).xy);
}
void shade() {
  ivec2 i = ivec2(frag) * 2; bool far = open_(i);
  vec2 a = V(i, far), b = V(i + ivec2(1, 0), far), c = V(i + ivec2(0, 1), far), d = V(i + ivec2(1, 1), far);
  vec2 r = vec2(V(i + ivec2(2, 0), far).x, V(i + ivec2(2, 1), far).x), s = vec2(V(i + ivec2(0, 2), far).y, V(i + ivec2(1, 2), far).y);
  o0 = vec4(b.x - a.x + c.y - a.y, r.x - b.x + d.y - b.y, d.x - c.x + s.x - c.y, r.y - d.x + s.y - d.y);
}

//# relax
//+ fluid
//+ near
// Pression, quatre cellules par point, en damier : r et a, puis g et b. Une passe corrige les premières,
// celles des points voisins comprises, puis les secondes d'après elles, chacune un peu au-delà.
uniform sampler2D u_p, u_d;
uniform vec2 u_over;
vec4 P(ivec2 i) { ivec2 hi = ivec2(u_res) - 1; return i.x > hi.x || i.y > hi.y || i.x < 0 || i.y < 0 ? v4(0.) : texelFetch(u_p, i, 0); }
// `near` : à gauche, à droite, au-dessus, en dessous. Dehors, la pression est nulle.
float ease(ivec2 c, bool far, float old, vec4 near, float d, float over) {
  if (far) return mix(old, .25 * (dot(near, v4(1.)) - d), over);
  vec4 k = vec4(W(c).xy, W(c + ivec2(1, 0)).x, W(c + ivec2(0, 1)).y).xzyw; float s = dot(k, v4(1.));
  return s < .01 ? 0. : mix(old, (dot(k, near) - d) / s, over);
}
void shade() {
  ivec2 i = ivec2(frag), X = ivec2(1, 0), Y = ivec2(0, 1), hi = ivec2(u_res) - 1, c = i * 2; bool far = open_(c);
  vec4 p = P(i), l = P(i - X), r = P(i + X), t = P(i - Y), b = P(i + Y), m = P(i + X - Y), n = P(i - X + Y);
  vec4 d = texelFetch(u_d, i, 0), k = vec4(texelFetch(u_d, i - X, 0).a, texelFetch(u_d, i + X, 0).r, texelFetch(u_d, i - Y, 0).a, texelFetch(u_d, i + Y, 0).r); float o = u_over.x;
  float e = ease(c, far, p.r, vec4(l.g, p.g, t.b, p.b), d.r, o), f = ease(c + X + Y, far, p.a, vec4(p.b, r.b, p.g, b.g), d.a, o);
  float w = i.x > 0 ? ease(c - X + Y, far, l.a, vec4(l.b, p.b, l.g, n.g), k.x, o) : 0., q = i.x < hi.x ? ease(c + X + X, far, r.r, vec4(p.g, r.g, m.b, r.b), k.y, o) : 0.;
  float u = i.y > 0 ? ease(c + X - Y, far, t.a, vec4(t.b, m.b, t.g, p.g), k.z, o) : 0., v = i.y < hi.y ? ease(c + Y + Y, far, b.r, vec4(n.g, b.g, p.b, b.b), k.w, o) : 0.;
  o0 = vec4(e, ease(c + X, far, p.g, vec4(e, q, u, f), d.g, u_over.y), ease(c + Y, far, p.b, vec4(w, f, e, v), d.b, u_over.y), f);
}

//# project
//+ fluid
//+ near
// Retire au courant ce que la pression repousse. Dans le logo, la vitesse prolonge celle de ses
// abords : l'encre glisse le long de ses bords au lieu d'y coller.
uniform sampler2D u_v, u_p;
float P(ivec2 i) { return i.x < 0 || i.y < 0 ? 0. : texelFetch(u_p, i >> 1, 0)[(i.x & 1) + 2 * (i.y & 1)]; }
vec4 freed(ivec2 i) {
  float p = P(i); vec2 ok = step(v2(.01), W(i).xy);
  return vec4((texelFetch(u_v, i, 0).xy - vec2(p - P(i - ivec2(1, 0)), p - P(i - ivec2(0, 1)))) * ok, ok);
}
void shade() {
  ivec2 i = ivec2(frag); vec4 v = freed(i);
  if (v.z * v.w < .5) {
    vec4 s = v4(0.);
    for (int y = -2; y <= 2; y++) for (int x = -2; x <= 2; x++) { vec4 q = freed(i + ivec2(x, y)); s += q * exp(-1.2 * float(x * x + y * y)); }
    v.xy = mix(s.xy / max(s.zw, v2(1e-9)), v.xy, v.zw);
  }
  o0 = vec4(v.xy, 0., 0.);
}

// ------------------------------------------------------------------------------- L'encre

//# paths
//+ fluid
// Le pas de la matière, vers l'arrière puis vers l'avant, calculé une fois sur la grille du courant :
// l'encre, bien plus fine, n'a plus qu'à le lire. Quand la composition change, l'encre hors du logo est
// aussi portée par son glissement et par sa rotation, d'un bloc, comme une girouette, et s'ouvre, se
// serre ou se décale avec la bande. Sans cela, la source change plus vite que l'encre ne la suit.
uniform sampler2D u_v;
uniform vec2 u_spin;   // rotation de l'axe et de sa courbure, en radians par seconde
uniform vec3 u_shift;  // milieu de la bande en px, sa vitesse, et son élargissement en part par seconde
uniform float u_swing; // 1 quand la composition change
vec2 swung(vec2 g) {
  vec2 v = flow(u_v, g); if (u_swing < .5) return v;
  vec2 p = pos(g), r = p - u_logo.xy, dir = bent(p, u_dir), side = vec2(-dir.y, dir.x); float turn = u_spin.x + u_spin.y * smoothstep(-1.2, 2.2, r.x / u_logo.z);
  return v + (u_move.xy + turn * vec2(-r.y, r.x) + (u_shift.y + u_shift.z * (dot(r, side) - u_shift.x)) * side) * smoothstep(.9, 1.7, length(r) / u_logo.z);
}
void shade() {
  float k = u_dt / u_h; vec2 a = frag - vec2(.5, 0.), b = frag - vec2(0., .5), i = .5 * k * swung(a), j = .5 * k * swung(b);
  o0 = k * vec4(swung(a - i).x, swung(b - j).y, swung(a + i).x, swung(b + j).y);
}

//# way
uniform sampler2D u_way;
vec4 way(vec2 g) { return vec4(texture(u_way, (g + vec2(.5, 0.)) / u_n).xz, texture(u_way, (g + vec2(0., .5)) / u_n).yw).xzyw; }

//# drift
//+ fluid
//+ way
uniform sampler2D u_a;
void shade() { vec2 g = frag / u_res * u_n, b = g - way(g).xy; b = ashore(b) / u_n; o0 = texture(u_a, b); }

//# haze
//+ fluid
// L'encre alentour, en très flou, sans le logo : en largeur ici, puis en hauteur par `shrink`.
uniform sampler2D u_a; uniform vec2 u_step;
void shade() {
  vec4 s = v4(0.); float k = 0.;
  for (int i = -4; i <= 4; i++) {
    vec2 q = frag / u_res + u_step * float(i); float w = exp(-float(i * i) / 5.5), m = w * smoothstep(-1., 3., solid(u_dom.xy + q * u_dom.zw));
    s += vec4(texture(u_a, q).rgb * m, m); k += w;
  }
  o0 = s / k;
}

//# settle
//+ fluid
//+ inlet
//+ way
// Encre : quantité, étiquette de pli, relief, part d'éclat.
uniform sampler2D u_a, u_ha, u_haze;
uniform vec4 u_pad[5]; uniform float u_padon[5]; // places gardées sans encre, pour les textes
uniform float u_gate, u_wet, u_calm, u_keen, u_slope;
uniform float u_tap; // part de la source reprise à ce pas : 1, sauf quand elle vient de changer de place
uniform vec3 u_rest; // fonte partout, fonte autour du logo, encre au contact du logo ; par seconde
void shade() {
  ivec2 at_ = ivec2(frag), hi = ivec2(u_res) - 1; vec2 q = frag / u_res, g = q * u_n; vec4 to = way(g); vec2 b = ashore(g - to.xy) / u_n;
  ivec2 i = ivec2(floor(b * u_res - .5)); vec4 lo = v4(1e9), up = -lo;
  for (int j = 0; j < 4; j++) { vec4 x = texelFetch(u_a, lim(i + ivec2(j & 1, j >> 1), hi), 0); lo = min(lo, x); up = max(up, x); }
  vec2 p = u_dom.xy + q * u_dom.zw, t = 2.5 / u_res; vec4 calm = texture(u_haze, q); float d0 = solid(p), in_ = u_tap * max(1. - smoothstep(-24., 0., p.x - u_gate), u_dir.y < 0. ? 1. - smoothstep(6., 20., u_dom.y + u_dom.w - p.y) : 0.);
  // Loin de toute encre, il n'y a que l'étiquette à porter.
  o0 = texelFetch(u_ha, at_, 0);
  if (up.r + calm.r > 1e-3 || d0 < 300. || in_ > 0.) {
    vec2 f = ashore(g + to.zw) / u_n; float tip = tips(p), thin = max(.6 * tip, max(.7 * smoothstep(.035, .2, up.g - lo.g), .5 * (1. - smoothstep(4., 26., d0))));
    o0 = clamp(o0 + u_keen * smoothstep(2., 12., d0) * (texelFetch(u_a, at_, 0) - texture(u_ha, f)), lo, up);
    vec3 l = texture(u_ha, q - vec2(t.x, 0.)).rgb, r = texture(u_ha, q + vec2(t.x, 0.)).rgb, n = texture(u_ha, q - vec2(0., t.y)).rgb, s = texture(u_ha, q + vec2(0., t.y)).rgb;
    o0.rgb = mix(o0.rgb, .25 * (l + r + n + s), thin);
    // Derrière les pointes du logo, l'encre se lisse le long du courant : sinon chaque pas de temps y laisse une dent.
    vec2 along = (b - q) * .42; float comb = max(.05, .7 * tip);
    o0.rgb = mix(o0.rgb, .5 * (texture(u_ha, q + along) + texture(u_ha, q - along)).rgb, comb);
    // Aucun filet : dans le sillage, et partout où les plis se serrent trop, la matière se fond en une seule nappe.
    float slope = length(vec2(r.g - l.g, s.g - n.g)) / (5. * u_slope), hush = 1. - exp(-u_dt * (u_calm * max(wake(p), 1.5 * tip) + 9. * smoothstep(2.2, 5., slope)));
    calm.rgb /= max(calm.a, .001); calm.a = smoothstep(.02, .2, calm.a); o0.rgb = mix(o0.rgb, calm.rgb, hush * calm.a);
    o0.r += u_wet * u_dt * exp(-max(d0, 0.) / 26.) * max(.62 - o0.r, 0.);
    for (int k = 0; k < 5; k++) if (u_padon[k] > .01) o0.r *= exp(-u_dt * 5. * u_padon[k] * (1. - smoothstep(-30., 60., box(p - u_pad[k].xy, u_pad[k].zw, 40.))));
    if (in_ > 0.) o0 = mix(o0, inlet(p), in_);
    // Le courant serre ses couches en filets : autour du logo toujours, et partout quand la bande tourne.
    // Ils se fondent, les larges plis restent. L'encre tient aussi le contour du logo.
    if (u_rest.z > 0.) {
      float ring = 1. - smoothstep(.10, .45, max(d0, 0.) / u_logo.z); t *= 2.;
      o0.gb = mix(o0.gb, calm.gb, (1. - exp(-(u_rest.x + u_rest.y * ring) * u_dt)) * calm.a);
      if (ring > 0.) o0.a = mix(o0.a, .25 * (texture(u_ha, q + vec2(t.x, 0.)) + texture(u_ha, q - vec2(t.x, 0.)) + texture(u_ha, q + vec2(0., t.y)) + texture(u_ha, q - vec2(0., t.y))).a, .8 * ring);
      o0.r += (1. - exp(-u_rest.z * u_dt * exp(-max(d0, 0.) / 34.))) * max(1.05 - o0.r, 0.);
    }
  }
}

//# weave 2
//+ fluid
//+ crest
//+ tints
//+ fold
// Matière du courant : profondeur optique et hauteur, avec deux ou trois larges plis portés par l'étiquette.
uniform sampler2D u_a;
uniform vec4 u_pad[5]; uniform float u_padon[5];
uniform float u_slope;
float X(vec4 a) { return a.g * .9 + .25 * a.b; }
void shade() {
  vec2 q = frag / u_res, h = .5 / u_res, j = vec2(h.x, -h.y); vec4 a = .25 * (texture(u_a, q + h) + texture(u_a, q - h) + texture(u_a, q + j) + texture(u_a, q - j)); o0 = v4(0.); o1 = v4(0.);
  if (a.r <= 1e-4) return; // pas d'encre ici
  vec2 t = 1.5 / u_res; float x = X(a), w = length(vec2(X(texture(u_a, q + vec2(t.x, 0.))) - X(texture(u_a, q - vec2(t.x, 0.))), X(texture(u_a, q + vec2(0., t.y))) - X(texture(u_a, q - vec2(0., t.y))))) / 3.;
  vec2 p = u_dom.xy + q * u_dom.zw; float c = max(a.r, 0.), rad = length(p - u_logo.xy) / u_logo.z, behind = wake(p);
  float f = mix(fold(x, w, .26), .45, max(smoothstep(2., 5.5, w / u_slope), max(.2 * smoothstep(1.2, 3., rad), .6 * behind))), near = exp(-max(solid(p), 0.) / 13.);
  float pad = 0.; for (int k = 0; k < 5; k++) pad = max(pad, u_padon[k] * (1. - smoothstep(0., 110., box(p - u_pad[k].xy, u_pad[k].zw, 60.))));
  c *= 1. - .97 * smoothstep(0., 1., pad);
  float deep = c * (.55 + 1.0 * f) * (1. + .18 * near); deep /= 1. + .09 * deep;
  // L'éclat voisin s'éteint dans le sillage : il y ferait un filet.
  o0 = vec4(dyeAt(ahead(p), .75 * sat(a.a) * (1. - .92 * smoothstep(.05, .45, behind))), deep); o1 = vec4(1. - exp(-1.5 * c * (.6 + .8 * f)), 0., 0., 0.);
}

//# light
//+ ink
uniform sampler2D u_m, u_z;
float Z(vec2 q, vec2 e) { return texture(u_z, q + e / u_res).r; }
void shade() {
  vec2 q = frag / u_res; vec4 m = texture(u_m, q); float e = 1.5; o0 = vec4(1., 1., 1., 0.);
  if (m.a <= 0.) return;
  vec2 g = vec2(Z(q, vec2(e, 0.)) - Z(q, vec2(-e, 0.)), Z(q, vec2(0., e)) - Z(q, vec2(0., -e))) / (2. * e) * 26.;
  vec3 n = normalize(vec3(-g, 1.)), l = normalize(vec3(-.45, -.7, .62)), h = normalize(l + vec3(0., 0., 1.));
  float body = 1. - exp(-1.6 * m.a), dif = dot(n, l) / l.z, spec = max(dot(n, h), 0.);
  vec3 t = exp(-dyed(m.rgb, m.a * clamp(1.75 - .75 * dif, .4, 1.8)));
  // La lampe est tiède : la chaleur n'est qu'un long reflet sur la crête des plis.
  t += body * (pow(spec, 26.) * .24 * exp(-m.rgb * .30) + smoothstep(.97, 1., spec) * .10 * vec3(1., .62, .42));
  o0 = vec4(t, m.a);
}

//# shrink
uniform sampler2D u_m; uniform vec2 u_step;
void shade() {
  vec2 q = frag / u_res; vec4 s = v4(0.); float k = 0.;
  for (int i = -8; i <= 8; i++) { float w = exp(-float(i * i) / 22.); s += w * texture(u_m, q + u_step * float(i)); k += w; }
  o0 = s / k;
}

//# absorbed
uniform sampler2D u_m;
void shade() { vec4 m = texture(u_m, frag / u_res); o0 = vec4(m.rgb * min(m.a, 1.5), min(m.a, 1.5)); }

//# swell
// Galbe du logo : ses deux pièces floutées une fois pour toutes ; leur pente donne une porcelaine sans arête.
void shade() {
  vec2 p = (frag / u_res - .5) * 3., s = v2(0.); float k = 0.;
  for (int y = -9; y <= 9; y++) for (int x = -9; x <= 9; x++) { vec2 j = vec2(float(x), float(y)) * .022; float w = exp(-dot(j, j) / .0072); s += w * smoothstep(v2(.02), v2(-.02), wingflap(p + j)); k += w; }
  o0 = vec4(s / k, 0., 1.);
}

// ------------------------------------------------------------------------------- La vague

//# breeze
//+ crest
// Les bruits larges de la vague (relief de la crête, éclat, plis, reflux), un point tous les 4 px et un
// peu au-delà des bords : `wash` les relit en bicubique, au lieu de les refaire à chaque point.
void shade() {
  vec2 p = (frag - 1.5) * 4.;
  o0 = vec4(rough(p), snoise(vec3((p.x * .9 - p.y * .4) / 1500. - u_time * .15, (p.x * .4 + p.y * .9) / 560., 7.)),
    .40 * snoise(vec3(p / vec2(1100., 620.) + vec2(-u_time * .5, 0.), u_time * .25)) + .05 * snoise(vec3(p / 620. + vec2(-u_time * .35, 0.), u_time * .22)), snoise(vec3(p / 470., 2. + u_time * .55)));
}

//# wash 2
//+ crest
//+ tints
//+ fold
//+ cubic
// Une vague traverse la scène : couleur et profondeur, puis relief, distance, verre et part d'encre.
uniform vec4 u_edge; // ménisque : avance, largeur, début de la couleur, hauteur
uniform float u_len, u_ebb, u_gone; // longueur de la traîne, reflux vers la fenêtre, disparition
uniform sampler2D u_air; uniform vec2 u_few; // les bruits de `breeze`, et leur taille
float smin(float a, float b, float k) { float h = max(k - abs(a - b), 0.) / k; return min(a, b) - h * h * k * .25; }
void shade() {
  vec2 p = px(); vec4 air = cubic(u_air, u_few, (p / 4. + 1.5) / u_few); float d = crest(p, air.x), back = max(-d, 0.), old = smoothstep(-30., 30., d);
  float yy = (p.y / u_size.y - .52) * 2., L = (u_wave.x - p.x) / 760. - .34 * yy * yy + air.z;
  float far = back / (u_size.x * u_len), tail = mix(exp(-far * far), .92, u_ebb), thick = u_wave.w;
  if (u_ebb > 0.) {
    vec2 v = p - u_win.xy - .5 * u_win.zw; float w = .5 + .5 * dot(normalize(v + 1e-3), vec2(.93, .37)), reach = u_wave.z * (.04 + 1.36 * w * w + .60 * air.w);
    d = -smin(-d, -(windowEdge(p) - mix(reach, u_wave.z, sat(u_wave.z / 900.)) + 80. * u_gone), 90.);
  }
  // Un ménisque de verre clair précède l'encre ; la couleur ne commence qu'à l'intérieur.
  float G = u_edge.x, B = u_edge.y, k = sat((G - d) / B), hump = mix(k * k * (3. - 2. * k), k * (2. - k), .12) * u_edge.w, conc = 1. - smoothstep(-B * u_edge.z, G * .6, d);
  float c = conc * thick * tail, f = fold(L, 0., .24), deep = c * (.55 + f); deep /= 1. + .17 * deep;
  o0 = vec4(dyeAt(old, .55 * smoothstep(.05, .95, air.y)), deep);
  o1 = vec4((hump + conc * .62 * f * min(thick, 1.)) * tail, d, k * tail, conc * tail);
}

//# gloss 3
//+ ink
// Même lampe que le courant ; en plus, un liseré de verre. Puis la pente du liquide, qui déplace ce
// qu'on voit au travers, sa distance et son verre.
uniform sampler2D u_m, u_z;
float Z(vec2 q, vec2 e) { return texture(u_z, q + e / u_size).r; }
void shade() {
  vec2 q = frag / u_res; vec4 z = texture(u_z, q); float e = 4.;
  o0 = vec4(1., 1., 1., 0.); o1 = v4(0.); o2 = vec4(0., 0., z.g, 0.);
  if (z.g > 60.) return; // plus loin que le ménisque : rien
  o2 = vec4(vec2(Z(q, vec2(e, 0.)) - Z(q, vec2(-e, 0.)), Z(q, vec2(0., e)) - Z(q, vec2(0., -e))) / (2. * e) * 58., z.g, z.b);
  vec4 m = texture(u_m, q); e = 2.;
  vec2 g = vec2(Z(q, vec2(e, 0.)) - Z(q, vec2(-e, 0.)), Z(q, vec2(0., e)) - Z(q, vec2(0., -e))) / (2. * e) * 58.;
  vec3 n = normalize(vec3(-g, 1.)), l = normalize(vec3(-.45, -.7, .62)), h = normalize(l + vec3(0., 0., 1.)), l2 = normalize(vec3(.75, -.35, .5)), h2 = normalize(l2 + vec3(0., 0., 1.));
  float body = 1. - exp(-1.6 * m.a), dif = dot(n, l) / l.z, spec = max(dot(n, h), 0.), rim = max(dot(n, h2), 0.);
  vec3 t = exp(-dyed(m.rgb, m.a * clamp(1.5 - .5 * dif, .5, 1.3)));
  vec3 shine = body * (pow(spec, 22.) * .32 * exp(-m.rgb * .62) + smoothstep(.97, 1., spec) * .10 * vec3(1., .62, .42));
  shine += z.b * (1. - .6 * body) * (.55 * pow(spec, 40.) + .50 * pow(rim, 34.)) * smoothstep(.02, .3, 1. - n.z);
  o0 = vec4(t, m.a); o1 = vec4(shine, z.a);
}

// ------------------------------------------------------------------------------- L'accueil

//# mark
// Distances à l'aile et au volet, calculées une fois : `u_mark`.
uniform sampler2D u_line; // un segment du contour par point, en unités du logo : l'aile, puis le volet
uniform vec2 u_count;     // segments de l'aile, segments du volet
float contour(vec2 p, float from, float count) {
  float near = 1e9, side = 1.;
  for (float i = 0.; i < count; i += 1.) {
    vec4 s = texelFetch(u_line, ivec2(int(from + i), 0), 0); vec2 e = s.zw - s.xy, v = p - s.xy, d = v - e * sat(dot(v, e) / max(dot(e, e), 1e-9));
    near = min(near, dot(d, d));
    if ((s.y > p.y) != (s.w > p.y) && v.x < e.x * v.y / e.y) side = -side;
  }
  return side * sqrt(near) - 4. / 176.; // pointes arrondies
}
void shade() { vec2 p = (frag / u_res - .5) * 3.; o0 = vec4(contour(p, 0., u_count.x), contour(p, u_count.x, u_count.y), 0., 1.); }

//# remap
//+ fluid
// Reporte une cible sur un autre domaine : la fenêtre change de taille, l'encre reste. Ce qui s'ouvre à
// gauche et en bas prolonge l'encre du bord, le long du courant ; `u_tap` ramène ensuite la source.
uniform sampler2D u_a;
uniform vec4 u_from;  // dans l'ancienne cible, de 0 à 1 : origine, étendue
uniform float u_fill; // 1 pour l'encre, 0 pour le courant
void shade() {
  vec2 q = u_from.xy + frag / u_res * u_from.zw, k = u_dom.zw / u_from.zw, run = max(vec2(u_dir.x, -u_dir.y), v2(.01));
  float gap = max(max(24. - q.x * k.x, 0.) / run.x, step(u_dir.y, 0.) * max((q.y - 1.) * k.y + 24., 0.) / run.y);
  q += u_fill * gap * u_dir / k; o0 = texture(u_a, q);
}

//# page
//+ fluid
//+ cubic
// La page : le papier, l'encre, la vague, puis le logo en réserve. De jour, l'encre absorbe la lumière
// du papier ; de nuit, elle donne la sienne.
uniform sampler2D u_l, u_soft, u_swell, u_tl, u_ts, u_tb;
uniform vec2 u_ink;       // taille de u_l
uniform vec3 u_sheet[2];  // papier, en haut puis en bas
uniform vec3 u_flaps[2];  // volet, avant puis après la vague
uniform float u_night, u_tide, u_grain;
uniform float u_away; // départ, de 0 à 1 : le courant emporte l'image
uniform vec4 u_pad[5]; uniform float u_padon[5]; // places des textes : la vague y passe plus claire
// Une encre lumineuse garde sa couleur là où elle est mince : jamais de bord laiteux sur le noir.
vec3 lamp(vec3 t, float d) { return pow(max(t, v3(1e-3)), v3(max(1.05, 1. / max(d, .04)))) * 1.4; }
void shade() {
  vec2 p = px(), v = p / u_size, r = vec2(0., 0.); float unit = u_size.x / u_res.x;
  vec4 wave = vec4(0., 0., -1e4, 0.); if (u_tide > 0.) { wave = texture(u_tb, v); r = clamp(wave.xy, v2(-1.6), v2(1.6)) * 7.; }
  vec3 paper = mix(u_sheet[0], u_sheet[1], sat(.95 * smoothstep(.2, 1.1, v.y) - .3 * v.x * smoothstep(0., .3, v.y) * (1. - v.y)));
  vec2 q = (p + r - u_dom.xy) / u_dom.zw; vec4 soft = max(texture(u_soft, q + vec2(-4., -16.) / u_dom.zw), v4(0.)), ink = max(cubic(u_l, u_ink, q), v4(0.));
  // Au départ, l'encre s'amincit jusqu'au papier, de l'amont vers l'aval.
  float kept = 1.;
  if (u_away > 0.) {
    kept = smoothstep(-.30, .30, dot(v - .5, vec2(1., -.3)) + .10 * snoise(vec3(p / 460., u_time * .5)) + 1.05 - 2.1 * u_away);
    soft *= kept; ink = vec4(pow(max(ink.rgb, v3(1e-3)), v3(kept)), ink.a * kept);
  }
  vec3 c = v3(0.); // le jour et la nuit ne se calculent tous deux que le temps de passer de l'un à l'autre
  if (u_night < 1.) c = (1. - u_night) * mix(paper * exp(-soft.rgb * .10), max(ink.rgb, v3(1e-3)) * mix(paper, v3(1.), .5), 1. - exp(-6. * ink.a));
  if (u_night > 0.) {
    vec3 glow = exp(-soft.rgb / max(soft.a, .05) * 1.3) * (1. - exp(-.9 * soft.a));
    c += u_night * mix(paper + .10 * glow, lamp(ink.rgb, ink.a), 1. - exp(-2.6 * ink.a * ink.a / (ink.a + .12)));
  }
  if (u_tide > 0.) {
    vec4 t = max(texture(u_tl, v), v4(0.)), s = texture(u_ts, v);
    float text = 1.; for (int k = 0; k < 5; k++) text *= 1. - u_padon[k] * (1. - smoothstep(0., 70., box(p - u_pad[k].xy, u_pad[k].zw, 40.))); text = 1. - text;
    t.rgb = pow(max(t.rgb, v3(1e-3)), v3(mix(1., .42, text * (1. - u_night))));
    float body = max(1. - exp(-2.6 * t.a), .86 * smoothstep(0., .7, s.a) * sat(t.a * 3.2) * smoothstep(-340., -30., wave.z));
    c = mix(mix(c * t.rgb, t.rgb, body), mix(c, lamp(t.rgb, t.a), mix(mix(.12, .88, exp(min(wave.z, 0.) / 170.)) * (1. - .90 * text), .95, 1. - exp(-3. * ink.a)) * body), u_night) + s.rgb * mix(1., .55, u_night) * (1. - .85 * text);
  }
  // Le logo n'existe que dans l'encre : de la porcelaine, qui prend sur ses flancs la couleur voisine.
  vec2 l = (p - u_logo.xy) / u_logo.z, two = v2(1e4); if (max(abs(l.x), abs(l.y)) < 1.1) two = wingflap(l) * u_logo.z;
  float mark = cover(min(two.x, two.y), unit);
  if (mark > 0.) {
    vec2 here = (p - u_dom.xy) / u_dom.zw, z = l / 3. + .5, k = vec2(.007, 0.); float flap = step(two.y, two.x);
    vec2 a = texture(u_swell, z + k).rg - texture(u_swell, z - k).rg, b = texture(u_swell, z + k.yx).rg - texture(u_swell, z - k.yx).rg, g = mix(vec2(a.x, b.x), vec2(a.y, b.y), flap) / .042;
    vec3 n = normalize(vec3(-g * .16, 1.)); vec2 side = n.xy / max(length(n.xy), .001); float rim = 1. - n.z, away = dot(n.xy, normalize(vec2(.62, .78)));
    vec4 around = max(texture(u_soft, here + side * 30. / u_dom.zw), v4(0.)) * kept;
    vec3 near = exp(-around.rgb * .55); if (u_tide > 0.) { vec4 wet = texture(u_tl, at(p + side * 34.)); near = mix(near, pow(max(wet.rgb, v3(.02)), v3(.42)), sat(wet.a * 2.)); }
    vec3 white = mix(v3(1.), near, sat(rim * .5 + .95 * max(away, 0.))) * (1. - .10 * sat(away + .1));
    white *= mix(v3(1.), mix(u_flaps[1], u_flaps[0], smoothstep(-30., 30., wave.z)), flap * (.20 + .22 * exp(-max(two.x, 0.) / (.10 * u_logo.z))));
    c = mix(c, white, mark * sat(max(texture(u_soft, here).a, 0.) * 2.5 * kept));
  }
  // Le grain choisi pour la fenêtre, sur le papier aussi : un point noir ou blanc par pixel.
  o0 = vec4(dither(toSrgb(c)), 1.);
  if (u_grain > 0.) { vec3 h = fract(vec3(frag.x, frag.y, frag.x) * .1031); h += dot(h, h.yzx + 33.33); vec2 e = fract((h.xx + h.yz) * h.zy); o0.rgb = mix(o0.rgb, v3(step(.5, e.x)), .10 * u_grain * e.y); }
}

//# drop
//+ ink
// Une goutte d'encre, pour choisir une couleur : même matière et même lampe que le courant.
uniform vec3 u_dye, u_spark; // la couleur et son éclat, en absorption
uniform float u_seed, u_any, u_night; // forme de la goutte ; toutes les teintes à la fois
float dome(vec2 p) { float a = atan(p.y, p.x), r = length(p) / (.88 + .05 * snoise(vec3(cos(a) * .45, sin(a) * .45, u_seed))); return max(1. - r * r, 0.); }
void shade() {
  vec2 p = (frag / u_res - .5) * 2., e = vec2(.03, 0.); float d = dome(p), high = sqrt(d);
  vec2 g = vec2(sqrt(dome(p + e)) - sqrt(dome(p - e)), sqrt(dome(p + e.yx)) - sqrt(dome(p - e.yx))) / .06;
  vec3 n = normalize(vec3(-g * .62, 1.)), l = normalize(vec3(-.45, -.7, .62)), h = normalize(l + vec3(0., 0., 1.));
  float turn = snoise(vec3(p * .75, u_seed + 3.)), f = smoothstep(-.7, .8, p.y * .55 - p.x * .35 + .55 * turn), a = atan(p.y, p.x) + 2.1 * length(p) + 1.1 * turn, vivid = .20 * smoothstep(0., .4, length(p));
  vec3 wheel = max(unoklab(vec3(.70, vivid * cos(a), vivid * sin(a))), v3(.0025)), k = mix(mix(u_dye, u_spark, .8 * smoothstep(.1, .8, snoise(vec3(p * .9, u_seed + 8.)))), -log(wheel), u_any);
  float deep = 1.35 * pow(d, .6) * (.55 + .8 * f), dif = dot(n, l) / l.z, spec = max(dot(n, h), 0.);
  vec3 t = exp(-dyed(k, deep * clamp(1.45 - .45 * dif, .5, 1.3)));
  t = mix(t, pow(t, v3(.8 * max(1., .8 / max(deep, .04)))), u_night) + pow(spec, 24.) * .30 * exp(-k * .4) + smoothstep(.985, 1., spec) * .35;
  float body = smoothstep(0., .10, d) * mix(1. - exp(-7. * deep), 1., .5);
  o0 = vec4(toSrgb(t) * body, body);
}
