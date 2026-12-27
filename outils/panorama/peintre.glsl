// Le paysage de la page d'accueil, peint une fois pour toutes par `peindre.mjs`.
//# commun
out vec4 o;
uniform vec2 u_res; // taille de l'image, en points
#define PI 3.14159265359
#define sat(x) clamp(x, 0.0, 1.0)
const float D = 5.2, Y0 = 0.55, Z0 = 6.0, F = 1.15, OEIL = 1.9; // longueur du voyage et horizon en hauteurs de page, premier plan, focale, regard
#define N(p, s) snoise(vec3(p, s))
float hash12(vec2 p) { vec3 q = fract(vec3(p.xyx) * .1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
vec2 hash22(vec2 p) { vec3 q = fract(vec3(p.xyx) * vec3(.1031, .1030, .0973)); q += dot(q, q.yzx + 33.33); return fract((q.xx + q.yz) * q.zy); }
float hash13(vec3 p) { p = fract(p * .1031); p += dot(p, p.zyx + 31.32); return fract((p.x + p.y) * p.z); }
vec4 perm4(vec4 x) { return mod(((x * 34.0) + 10.0) * x, 289.0); }
// Bruit simplex 3D, de -1 à 1, dérivable : préférez-le au bruit de valeur pour tout ce qui coule.
float snoise(vec3 v) {
  const vec2 C = vec2(1.0 / 6.0, 1.0 / 3.0);
  vec3 i = floor(v + dot(v, C.yyy)), x0 = v - i + dot(i, C.xxx);
  vec3 g = step(x0.yzx, x0.xyz), l = 1.0 - g, i1 = min(g, l.zxy), i2 = max(g, l.zxy);
  vec3 x1 = x0 - i1 + C.x, x2 = x0 - i2 + C.y, x3 = x0 - 0.5;
  i = mod(i, 289.0);
  vec4 p = perm4(perm4(perm4(i.z + vec4(0., i1.z, i2.z, 1.)) + i.y + vec4(0., i1.y, i2.y, 1.)) + i.x + vec4(0., i1.x, i2.x, 1.));
  vec4 j = p - 49.0 * floor(p * (1.0 / 49.0)), x_ = floor(j * (1.0 / 7.0)), y_ = floor(j - 7.0 * x_);
  vec4 x = x_ * (2.0 / 7.0) + 0.5 / 7.0 - 1.0, y = y_ * (2.0 / 7.0) + 0.5 / 7.0 - 1.0, h = 1.0 - abs(x) - abs(y);
  vec4 b0 = vec4(x.xy, y.xy), b1 = vec4(x.zw, y.zw), s0 = floor(b0) * 2.0 + 1.0, s1 = floor(b1) * 2.0 + 1.0, sh = -step(h, vec4(0.0));
  vec4 a0 = b0.xzyw + s0.xzyw * sh.xxyy, a1 = b1.xzyw + s1.xzyw * sh.zzww;
  vec3 g0 = vec3(a0.xy, h.x), g1 = vec3(a0.zw, h.y), g2 = vec3(a1.xy, h.z), g3 = vec3(a1.zw, h.w);
  vec4 n = 1.79284291400159 - 0.85373472095314 * vec4(dot(g0, g0), dot(g1, g1), dot(g2, g2), dot(g3, g3));
  g0 *= n.x; g1 *= n.y; g2 *= n.z; g3 *= n.w;
  vec4 m = max(0.5 - vec4(dot(x0, x0), dot(x1, x1), dot(x2, x2), dot(x3, x3)), 0.0); m = m * m;
  return 105.0 * dot(m * m, vec4(dot(g0, x0), dot(g1, x1), dot(g2, x2), dot(g3, x3)));
}
//# plans
// Un plan. Rien n'y est encore coloré : racine de la lumière reçue, ciel reçu (ou hauteur au-dessus de
// l'eau, sur la plage), matière, couverture. `src/pages/home.glsl` y met la couleur.
uniform int u_n; // regards par point
uniform vec4 u_cadre, u_tranche; // cadre : gauche, bas, largeur, hauteur ; tranche : profondeur, début, fin, relief
vec3 nd(vec2 p) { vec2 i = floor(p), f = p - i, u = f * f * f * (f * (f * 6. - 15.) + 10.), d = 30. * f * f * (f * (f - 2.) + 1.);
  float a = hash12(i), b = hash12(i + vec2(1, 0)), c = hash12(i + vec2(0, 1)), e = hash12(i + 1.), k = a - b - c + e;
  return vec3(a + (b - a) * u.x + (c - a) * u.y + k * u.x * u.y, d * (vec2(b - a, c - a) + k * u.yx)); }
// Montagne : un bruit que ses propres pentes adoucissent, comme l'érosion.
float mont(vec2 p, int fin) { float a = 0., b = 1.; vec2 d = vec2(0); for (int i = 0; i < fin; i++) { vec3 n = nd(p); d += n.yz; a += b * n.x / (1. + dot(d, d)); b *= .5; p = mat2(.8, -.6, .6, .8) * p * 2.; } return a; }
float bosses(vec2 p) { float a = 0., b = .5; for (int i = 0; i < 5; i++) { a += b * nd(p).x; b *= .5; p = mat2(.8, -.6, .6, .8) * p * 2.03 + 7.; } return a; }
// Une dune : une pente au vent qui monte doucement, une arête vive, puis le sable qui s'éboule d'un trait.
float profil(float s) { s = fract(s); float a = s / .66, b = (1. - s) / .34; return s < .66 ? a * a * (1.6 - .6 * a) : b * b / (b + .12 * (1. - b)); }
float dunes(vec2 p) {
  vec2 q = p + vec2(1.3 * sin(p.y * .21 + .6) + .5 * sin(p.y * .57 + p.x * .2), .8 * sin(p.x * .31) + .4 * sin(p.x * .83 + 1.7));
  return 1.7 * profil(q.x * .115 + q.y * .03 + .42) * (.62 + .38 * sin(q.y * .19 + p.x * .11 + .4)) + .18 * profil(q.x * .31 - q.y * .09 + .3) * (.5 + .5 * sin(p.y * .27 + p.x * .33)); }
// La grande dune du premier plan : une arête qui serpente et s'éloigne, le versant du soleil, puis celui de l'ombre. Rend la distance à l'arête.
float arete(vec2 p) { float z = p.y - 7.3; return .62 * (p.x - 9.7 - .85 * z - .08 * z * z - .62 * sin(p.y * 1.7 + .2)); }
float dune(vec2 p) { float d = arete(p), h = 1.15 * smoothstep(5.4, 9.2, p.y), b = h - .72 * d; return (d < 0. ? h * pow(max(0., 1. + d / 4.5), 1.7) : .5 * (b + sqrt(b * b + .02 * h * h))) + .16 * nd(p * .45).x; }
// La côte part de nos pieds, fuit vers la droite, puis referme la baie au loin. Chaque plan y finit en pointe, dans l'eau.
float cote(float z) { float l = max(z - 20., 0.); return 5.9 + .55 * (z - 4.) - .0082 * l * l + .5 * sin(z * .55 + 1.) + .035 * z * sin(z * .11 + 2.); }
float smin(float a, float b, float k) { float h = max(k - abs(a - b), 0.) / k; return min(a, b) - h * h * k * .25; }
float dedans(vec2 p) { return smoothstep(4., 11., p.x - cote(p.y) + .55 * (p.y - 6.)); } // loin de l'eau, le plan ne finit plus en plage
float terre(vec2 p) { float z = u_tranche.x, d = smin(p.x - cote(p.y), .9 * (u_tranche.z - p.y) + 3. * z * dedans(p), .5 * z); return z < 7. ? d : smin(d, 1.2 * (p.y - 1.18 * u_tranche.y) + 3. * z * dedans(p), .3 * z); }
// Ce qu'est le sol en un point : dunes, montagnes, hauts plateaux.
vec3 pays(vec2 p) {
  float v = p.x + .22 * (p.y - 6.) + 1.6 * (nd(p * .22 + 3.).x - .5) * (1. + p.y * .02), w = p.x + (p.y < 14. ? .5 : .02) * (p.y - 7.5) + 3.4 * (nd(p * .30 + 9.).x - .5);
  float pl = smoothstep(22.6, 26.6, w), m = smoothstep(13.6, 20.5, v) * (1. - pl);
  return vec3(1. - m - pl, m, pl); }
float H(vec2 p) {
  float z = u_tranche.x, amp = u_tranche.w, d = terre(p), r = 0.; vec3 g = pays(p);
  if (g.x > 0.) r += g.x * (z < 7. ? dune(p) : dunes(p * (z < 20. ? 1. : .62)) * amp * .55);
  if (g.y > 0.) r += g.y * amp * (z < 7. ? .85 : 1.2) * max(0., mont(p * (z < 7. ? .26 : .56 / amp) + 11.3, z < 7. ? 3 : 9) - .34);
  if (g.z > 0.) { float n = z < 7. ? nd(p * .21 + 4.).x + .62 * nd(p * vec2(.42, .66) + 2.6).x : bosses(p * .5 / amp + 4.) + .07 * (bosses(p * 3.1 / amp + 1.) - .5), t = smoothstep(.40, .50, n) * .62 + smoothstep(.57, .63, n) * .38; r += g.z * amp * (z < 7. ? .18 + .92 * n : .12 + .50 * t + .16 * n); }
  return (d < 0. ? .13 * d : .42 * (1. - exp(-.26 * d))) + (z < 7. ? mix(smoothstep(3.3, mix(8.6, 6.4, g.z), p.y), 1., g.x) * smoothstep(.6, 5., d) : smoothstep(.06 * z, .40 * z, d) * smoothstep(u_tranche.y, 1.35 * u_tranche.y, p.y)) * r - 3. * amp * dedans(p) * smoothstep(.74 * u_tranche.z, u_tranche.z, p.y); }
// Le sol que l'œil rencontre : le relief, et l'herbe qui dépasse sur la crête.
float S(vec2 p) { float h = H(p); if (u_tranche.x < 7.) { float s = pays(p).x; if (s < .6) h += .12 * nd(p * vec2(30., 9.)).x * (.6 - s); } return h; }
vec3 soleil(float u) { u = smoothstep(.72, 1.02, u); return normalize(vec3(mix(-.82, .80, u), mix(.33, .27, u) + .25 * sin(PI * u), mix(.30, .42, u))); }
vec4 vue(vec2 e) {
  float z = u_tranche.x, x = e.x * z / F, k = (e.y - Y0) / F, t = u_tranche.y, h = 1e3, avant = t, eau = k < 0. ? -OEIL / k : 1e9;
  bool la = false;
  for (int i = 0; i < 230; i++) { // on avance le long du regard jusqu'au sol
    h = OEIL + k * t - S(vec2(x, t)); if (h < 0.) { la = true; break; }
    avant = t; t += clamp(h * .45, .0045 * t, (z < 7. ? .06 : .025) * t); if (t > min(u_tranche.z, eau)) break; }
  if (!la || eau < u_tranche.y) { // l'eau d'abord : seuls les hauts fonds appartiennent au plan
    vec2 q = vec2(x, eau); float fond = z < 7. && eau < u_tranche.z ? -H(q) + 9. * dedans(q) + .3 * smoothstep(.70, .96, eau / u_tranche.z) : 9.; return fond < .30 ? vec4(1, (.30 - fond) / .42, .10 * (1. - fond / .30), 1) : vec4(0); }
  for (int i = 0; i < 6; i++) { float m = .5 * (avant + t); if (OEIL + k * m < S(vec2(x, m))) t = m; else avant = m; }
  vec2 p = vec2(x, t); float r = .0022 * t, y = H(p); vec2 b = vec2(r, 0); vec3 g = pays(p), s = soleil(x / (D * Z0 / F));
  vec3 n = normalize(vec3(H(p - b.xy) - H(p + b.xy), 2. * r, H(p - b.yx) - H(p + b.yx)));
  float R = .06 * z, creux = sat(.5 + 1.1 * (y - .25 * (H(p + vec2(R, 0)) + H(p - vec2(R, 0)) + H(p + vec2(0, R)) + H(p - vec2(0, R)))) / R);
  float pente = 1. - n.y, plage = (1. - smoothstep(.12, .38, y + .05 * N(p * .8, 8.))) * smoothstep(.55 * z, .15 * z, terre(p)), grain = N(p * 9., 4.) * exp(-.05 * t);
  // Matière : 0 sous l'eau, .1 sable mouillé, .2 à .34 sable, .46 herbe sèche, .58 herbe, .70 bruyère, .84 roche, 1 neige.
  float sable = .25 + .06 * N(p * .5, 2.) + .012 * grain;
  float tache = bosses(p * 1.7 / sqrt(z / 6.) + 2.), alpe = mix(.60 + .20 * (tache - .5), .86, smoothstep(.06, .46, pente + .22 * (tache - .5)) * (z < 7. ? .3 : 1.));
  alpe = mix(alpe, 1., smoothstep(.115, .15, y / z + .05 * (tache - .5)) * smoothstep(.52, .30, pente) * step(20., z));
  float haut = mix(.45 + .10 * (tache - .45), .84, smoothstep(.26, .46, pente + .06 * (tache - .5)));
  // D'un pays à l'autre, la matière gagne par plaques : l'herbe prend dans les creux du sable, pas par transparence.
  float prend = smoothstep(.36, .60, g.y + g.z + .55 * (tache - .5) + .25 * (.5 - creux));
  float m = mix(sable, mix(alpe, haut, smoothstep(.3, .7, g.z / max(.01, g.y + g.z))), prend);
  m = mix(m, .10 + .035 * sat(y / .12), plage);
  float onde = 78. * arete(p) + 7. * nd(p * .8).x + 8. * nd(p * 2.6).x, rides = cos(onde + .7 * sin(onde)) * exp(-.06 * t) * mix(.5, 1., smoothstep(5., 8., t)) * smoothstep(.45, 1.05, nd(p * .7 + 5.).x + .55 * nd(p * 3.1).x) * (1. - prend) * (1. - plage);
  float rude = prend * mix(.16 - .08 * g.z, .7, smoothstep(.7, .85, m)); vec2 q = p * 34. / z;
  n = normalize(n + vec3(.085, 0, -.05) * rides + rude * vec3(N(q, 1.) + .6 * N(q * 2.3, 2.), 0, N(q, 5.) + .6 * N(q * 2.3, 6.)) * .55);
  // Le grain : sable fin, brins dressés, d'autant plus serrés qu'ils sont loin.
  float prox = smoothstep(9., 4., t), brins = N(e * vec2(430., 105.), 3.) * (1. - prox) + N(e * vec2(215., 46.), 7.) * (.5 + .5 * prox) + .5 * N(e * vec2(700., 210.), 5.);
  float fin = z < 7. ? mix(.035 * (hash12(floor(e * 1200.)) - .5) + .02 * N(p * 22., 1.), .17 * brins * smoothstep(.76, .66, m), prend) : 0.;
  float l = sat(dot(n, s)), o_ = 1., a = z * (.01 + .02 * hash12(gl_FragCoord.xy + e));
  for (int i = 0; i < 90; i++) { vec2 w = p + s.xz * a; float v = y + s.y * a - H(w); o_ = min(o_, 8. * v / a); if (o_ < 0. || y + s.y * a > 1.3 * u_tranche.w + .5) break; a += clamp(v * .5, .006 * z, .026 * z); }
  l *= smoothstep(0., 1., o_) * (1. + 1.9 * fin);
  // Sur la plage, la deuxième couleur dit la hauteur au-dessus de l'eau : c'est elle que lisent les vagues.
  return vec4(sqrt(l), mix((.5 + .5 * n.y) * mix(.55, 1., creux) * (1. + 1.3 * fin), (.30 + min(y, .12)) / .42, step(.5, plage)), m, 1); }
void main() {
  vec4 s = vec4(0);
  for (int i = 0; i < u_n; i++) { vec4 v = vue(u_cadre.xy + u_cadre.zw * (gl_FragCoord.xy + vec2(i & 1, (i >> 1) ^ (i & 1)) * .5 - .25) / u_res); s += vec4(v.rgb * v.a, v.a); }
  o = s / float(u_n) + vec4(vec3(hash12(gl_FragCoord.xy) - .5) / 255., 0) * step(.01, s.a); }
//# bruit
// Quatre bruits qui se raccordent : houle, voiles, dentelle d'écume, vent.
float g2(vec2 i, vec2 f, float n, float s) { vec2 h = hash22(mod(i, n) + s) * 2. - 1.; return dot(h, f); }
float pn(vec2 p, float n, float s) { vec2 i = floor(p), f = p - i, u = f * f * f * (f * (f * 6. - 15.) + 10.); return mix(mix(g2(i, f, n, s), g2(i + vec2(1, 0), f - vec2(1, 0), n, s), u.x), mix(g2(i + vec2(0, 1), f - vec2(0, 1), n, s), g2(i + 1., f - 1., n, s), u.x), u.y); }
float fb(vec2 p, float n, float s) { float a = 0., b = .62; for (int i = 0; i < 5; i++) { a += b * pn(p * n, n, s + float(i) * 17.); n *= 2.; b *= .5; } return a; }
// Des bulles de tailles inégales : la paroi entre une bulle et sa voisine.
float paroi(vec2 p, float n, float s) { p *= n; vec2 g = floor(p), f = p - g; float a = 9., b = 9.; for (int i = 0; i < 25; i++) { vec2 c = vec2(i % 5 - 2, i / 5 - 2), h = hash22(mod(g + c, n) + s); float d = length(c + .04 + .92 * h - f) - .5 * hash22(mod(g + c, n) + s + 9.).x; if (d < a) { b = a; a = d; } else b = min(b, d); } return b - a; }
void main() { vec2 p = gl_FragCoord.xy / u_res, w = p + .055 * vec2(fb(p, 9., 40.), fb(p, 9., 60.));
  o = vec4(.5 + .72 * fb(p, 8., 3.), .5 + .72 * fb(p, 3., 21.), 1.06 - .70 * pow(1. - smoothstep(0., .74, paroi(w, 9., 5.)), 1.5) - .38 * pow(1. - smoothstep(0., .70, paroi(w, 21., 9.)), 1.3) - .20 * (1. - smoothstep(0., .62, paroi(w, 52., 7.))) - .20 * fb(p, 7., 8.), .5 + .72 * fb(p, 14., 80.)); }
//# nuages
// Nuages en volume, vus du sol, qui se raccordent à gauche et à droite : épaisseur, lumière.
float v3(vec3 p, float n) { vec3 i = floor(p), f = p - i; f = f * f * (3. - 2. * f); float r = 0.; for (int k = 0; k < 8; k++) { vec3 c = vec3(k & 1, (k >> 1) & 1, k >> 2), j = i + c; j.x = mod(j.x, n); vec3 w = mix(1. - f, f, c); r += w.x * w.y * w.z * hash13(j + 5.); } return r; }
float dense(vec3 p) { float h = (p.y - 1.) / .55; if (h < 0. || h > 1.) return 0.; float a = 0., b = .5, n = 12.; vec3 q = vec3(p.x, p.y * 1.6, p.z * .8); for (int i = 0; i < 6; i++) { a += b * v3(q * vec3(n / 6., 2., 2.) * exp2(float(i)), n * exp2(float(i))); b *= .5; }
  float c = .56 + .13 * (v3(vec3(p.x * .5, 0., p.z * .22), 3.) - .5); return sat((a - c - .34 * abs(h - .35) * h) * 9.); }
void main() { vec2 p = gl_FragCoord.xy / u_res; float e = .035 + .50 * p.y, clair = 1., l = 0.; vec3 d = vec3(0, e, 1), s = normalize(vec3(-.8, .45, .2));
  for (int i = 0; i < 90; i++) { float t = (1. + .55 * (float(i) + hash12(gl_FragCoord.xy)) / 90.) / e; vec3 q = vec3(p.x * 6., 0, 0) + d * t; float k = dense(q);
    if (k > 0.) { float m = 0.; for (int j = 1; j < 5; j++) m += dense(q + s * .05 * float(j * j)); float w = 1. - exp(-k * .11 / min(e * 6., 1.)); l += clair * w * exp(-.75 * m); clair *= 1. - w; } }
  o = vec4(1. - clair, l / max(.001, 1. - clair), 0, 1); }
