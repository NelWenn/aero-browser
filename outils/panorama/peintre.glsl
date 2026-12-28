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
// Des ravines : des rides couchées dans le sens de la pente, qui se ramifient d'une taille à l'autre. C'est
// ce que l'eau creuse, et ce qui manque à une montagne de bruit.
vec3 rides(vec2 p, vec2 cote) { vec2 i = floor(p), f = p - i; vec3 v = vec3(0); float t = 0.;
  for (int a = -2; a <= 2; a++) for (int b = -2; b <= 2; b++) { vec2 o = vec2(a, b), q = f - o - .5 - .8 * (hash22(i + o) - .5); float w = exp(-2.6 * dot(q, q)), m = dot(q, cote) * 6.2832; v += w * vec3(cos(m), -sin(m) * 6.2832 * cote); t += w; }
  return v / t; }
// Un massif : de grandes masses à arêtes, puis six générations de ravines.
float massif(vec2 p, int fin, float cime, vec2 versant) {
  vec3 h = vec3(cime, versant); float a = .60, f = 1.; vec2 q = p + .35 * (vec2(nd(p * 1.3 + 40.).x, nd(p * 1.3 + 60.).x) - .5);
  for (int i = 0; i < 4; i++) { vec3 n = nd(q * f + 17.3 * float(i)); float t = 2. * n.x - 1., k = sqrt(t * t + .004), r = 1. - k; vec2 d = -2. * (t / k) * n.yz * f; h += a * vec3(r, d) * (i == 0 ? 1. : smoothstep(.0, .55, h.x)); a *= .40; f *= 2.07; }
  vec2 pente = h.yz; float s = h.x, amp = .070, fr = 2.6;
  for (int i = 0; i < fin; i++) { float l = length(pente); vec2 c = vec2(-pente.y, pente.x) / max(l, 1e-4); vec3 r = rides(p * fr, c * .8); float k = amp * smoothstep(.18, .60, h.x) * smoothstep(.2, 1.2, l); s += k * r.x; pente += k * fr * r.yz * .9; amp *= .56; fr *= 1.9; }
  return s; }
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
// Ce qu'est le sol en un point : le sable, puis l'herbe et la roche.
float vert(vec2 p) { return smoothstep(13.2, 17.5, p.x + .22 * (p.y - 6.) + 1.6 * (nd(p * .22 + 3.).x - .5) * (1. + p.y * .02)); }
// Où le relief s'élève. Le grand massif est au milieu du voyage ; à sa droite, il laisse voir les chaînes du fond.
float essor(vec2 p) { float z = u_tranche.x, x = p.x;
  if (z < 20.) return .18 * smoothstep(12.5, 16., x) + 1.0 * smoothstep(12.8, 18.2, x) * smoothstep(26.5, 20.5, x) + .10 * smoothstep(22., 27., x);
  if (z < 40.) return .30 * smoothstep(12., 20., x) + .62 * smoothstep(20., 31., x);
  return smoothstep(-.1 * z, .35 * z, x - 8.) * (.72 + .5 * nd(p * 1.6 / z + 5.).x); }
// Les sapins : des cônes serrés, en bois que découpe un bruit.
float bois(vec2 p) { return smoothstep(.50, .60, nd(p * .55 + 21.).x + .45 * (nd(p * 1.7 + 4.).x - .5)); }
float sapins(vec2 p) { float k = u_tranche.x < 20. ? 7. : 4.6, d = bois(p) * vert(p), b = 0.; if (d < .02) return 0.; vec2 g = p * k, c0 = floor(g);
  for (int a = -1; a <= 1; a++) for (int e = -1; e <= 1; e++) { vec2 c = c0 + vec2(a, e), h = hash22(c); if (hash12(c + 7.3) > .92 * d) continue; b = max(b, (.40 + 1.0 * h.x * h.x + .2 * h.y) * max(0., 1. - length(g - c - .2 - .6 * h) / .46)); }
  return 2.6 * b / k; }
// Les cimes qu'on reconnaît : une pyramide aux arêtes tordues, que les ravines creusent avec le reste.
vec3 cime(vec2 p, vec2 c, float large, float haut) { vec2 d = p - c; d += .22 * large * (vec2(nd(p * 2.2 / large + 3.).x, nd(p * 2.2 / large + 8.).x) - .5); float a = atan(d.y, d.x), l = length(d) / large * (1. + .16 * cos(3. * a + c.x)), h = haut * exp(-1.9 * l); return vec3(h, -1.9 * h / large * d / max(.02, length(d))); }
float relief(vec2 p) { float z = u_tranche.x, amp = u_tranche.w, k = .34 / amp; vec3 c = vec3(0);
  if (z < 20.) c = cime(p, vec2(19.6, 17.), 2.6, .62) + cime(p, vec2(16.4, 16.), 1.9, .28);
  else if (z < 40.) c = cime(p, vec2(33., 34.), 5., .52) + cime(p, vec2(24., 33.), 3.6, .22);
  else if (z < 60.) c = cime(p, vec2(40., 58.), 9., .50) + cime(p, vec2(22., 60.), 7., .34) + cime(p, vec2(58., 60.), 8., .3);
  else c = cime(p, vec2(30., 110.), 17., .42) + cime(p, vec2(74., 112.), 20., .55) + cime(p, vec2(100., 112.), 16., .4);
  return massif(p * k + 11.3, 6, c.x, c.yz / k * .5); }
float H(vec2 p) {
  float z = u_tranche.x, amp = u_tranche.w, d = terre(p), r = 0., g = vert(p);
  if (g < 1.) r += (1. - g) * (z < 7. ? dune(p) : dunes(p * (z < 20. ? 1. : .62)) * amp * .55);
  if (z < 7.) r += g * (1.05 * nd(p * .17 + 4.).x + .34 * nd(p * vec2(.42, .66) + 2.6).x + .05 * nd(p * 1.9).x);
  else { float e = essor(p); r += g * amp * (.30 * bosses(p * .8 / amp + 4.) * smoothstep(0., .3, e) + 1.28 * e * max(0., relief(p) - .12)); }
  return (d < 0. ? .13 * d : .42 * (1. - exp(-.26 * d))) + (z < 7. ? mix(smoothstep(3.3, 6.8, p.y), 1., 1. - g) * smoothstep(.6, 5., d) : smoothstep(.06 * z, .40 * z, d) * smoothstep(u_tranche.y, 1.35 * u_tranche.y, p.y)) * r - 3. * amp * dedans(p) * smoothstep(.74 * u_tranche.z, u_tranche.z, p.y); }
// Le sol que l'œil rencontre : le relief, l'herbe qui dépasse sur la crête, les sapins.
float S(vec2 p) { float h = H(p), z = u_tranche.x; if (z < 7.) h += .10 * nd(p * vec2(60., 9.)).x * vert(p); else if (z < 40.) h += sapins(p) * smoothstep(.10 * z, .055 * z, h) * smoothstep(.05, .2, h); return h; }
uniform int u_jour; // 0 : le soleil du matin et la matière ; 1 : ceux du soir et de midi
const vec3 MATIN = normalize(vec3(-.84, .36, .22)), SOIR = normalize(vec3(.84, .36, .22)), MIDI = normalize(vec3(-.34, .84, -.42));
// Ce qui arrive d'un soleil au point `p`, relief et sapins compris dans l'ombre.
float recu(vec2 p, float y, vec3 n, vec3 s, vec2 e) { float z = u_tranche.x, l = sat(dot(n, s)), o_ = 1., a = z * ((z < 7. ? .01 : .004) + .01 * hash12(gl_FragCoord.xy + e)); if (l <= 0.) return 0.; if (z < 7.) y = H(p);
  for (int i = 0; i < 160; i++) { vec2 w = p + s.xz * a; float v = y + s.y * a - (z < 7. ? H(w) : S(w)); o_ = min(o_, 9. * v / a); if (o_ < 0. || y + s.y * a > (z < 7. ? 1.3 : 1.9) * u_tranche.w + .5) break; a += clamp(v * .5, .003 * z, .022 * z); }
  return l * smoothstep(0., 1., o_); }
// La prairie, brin par brin : des rangées plantées dans le monde, de la plus proche à la plus lointaine.
// Rend la hauteur sur le brin touché (de 0 à 1), sa teinte, et 1 si c'est une fleur ; -1 : le sol.
vec3 brin(float ex, float k, float t) {
  const float PAS = .045; float rang = floor(t / PAS), n = 26.;
  for (float j = n; j >= -46.; j--) { float id = rang - j, tr = (id + .8 * hash12(vec2(id, 3.))) * PAS; if (tr < 1.2) continue;
    vec2 q = vec2(ex * tr / F, tr); float h = OEIL + k * tr - H(q); if (h < 0. || h > .30) continue;
    float dens = 34., c0 = floor(q.x * dens);
    for (float a = -2.; a <= 2.; a++) { vec2 g = vec2(c0 + a, id), r = hash22(g), r2 = hash22(g + 91.); float touffe = nd(q * 1.3 + 13.).x, fleur = step(r2.y, .05 * smoothstep(.50, .74, nd(q * .55 + 31.).x)), haut = (.07 + .10 * r.y) * (.65 + .8 * touffe) + .05 * fleur, y = h / haut; if (y > 1.) continue;
      float x = (c0 + a + r.x) / dens + ((r2.x - .5) * .11 + .035) * y * y, w = .0085 * (1. - y * y) + .0016 * (1. + .25 * tr), d = abs(q.x - x);
      if (fleur > .5 && length(vec2(q.x - x, (h - haut * .93) * 1.25)) < .0062 + .004 * r.x) return vec3(1, r.x, 1);
      if (d < w) return vec3(y, r2.x + .5 * (d / w - .5) * .3, 0); } }
  return vec3(-1, 0, 0); }
vec4 vue(vec2 e) {
  float z = u_tranche.x, x = e.x * z / F, k = (e.y - Y0) / F, t = u_tranche.y, h = 1e3, avant = t, eau = k < 0. ? -OEIL / k : 1e9;
  bool la = false;
  for (int i = 0; i < 700; i++) { // on avance le long du regard jusqu'au sol
    h = OEIL + k * t - S(vec2(x, t)); if (h < 0.) { la = true; break; }
    avant = t; t += clamp(h * .36, .0011 * t, (z < 7. ? .05 : .016) * t); if (t > min(u_tranche.z, eau)) break; }
  if (!la || eau < u_tranche.y) { // l'eau d'abord : seuls les hauts fonds appartiennent au plan
    vec2 q = vec2(x, eau); float fond = z < 7. && eau < u_tranche.z ? -H(q) + 9. * dedans(q) + .3 * smoothstep(.70, .96, eau / u_tranche.z) : 9.; return fond < .30 ? vec4(1, (.30 - fond) / .42, .10 * (1. - fond / .30), 1) : vec4(0); }
  for (int i = 0; i < 6; i++) { float m = .5 * (avant + t); if (OEIL + k * m < S(vec2(x, m))) t = m; else avant = m; }
  vec2 p = vec2(x, t); float r = (z < 7. ? .0022 : .0010) * t, y = H(p), haut = S(p); vec2 b = vec2(r, 0); float g = vert(p);
  bool arbre = z > 7. && haut - y > .03 * z / 13.;
  vec3 n = arbre ? normalize(vec3(S(p - b.xy) - S(p + b.xy), 2.2 * r, S(p - b.yx) - S(p + b.yx))) : normalize(vec3(H(p - b.xy) - H(p + b.xy), 2. * r, H(p - b.yx) - H(p + b.yx)));
  float R = .045 * z, creux = sat(.5 + 1.0 * (y - .25 * (H(p + vec2(R, 0)) + H(p - vec2(R, 0)) + H(p + vec2(0, R)) + H(p - vec2(0, R)))) / R), R2 = .010 * z, fin2 = z < 7. ? 1. : .45 + .55 * sat(.62 + 1.2 * (y - .25 * (H(p + vec2(R2, 0)) + H(p - vec2(R2, 0)) + H(p + vec2(0, R2)) + H(p - vec2(0, R2)))) / R2);
  float pente = 1. - n.y, plage = (1. - smoothstep(.12, .38, y + .05 * N(p * .8, 8.))) * smoothstep(.55 * z, .15 * z, terre(p)), grain = N(p * 9., 4.) * exp(-.05 * t);
  // Matière : 0 sous l'eau, .1 sable mouillé, .2 à .34 sable, .46 herbe sèche, .58 herbe, .64 herbe grasse et sapins, .74 lande, .84 roche, 1 neige.
  float sable = .25 + .06 * N(p * .5, 2.) + .012 * grain, tache = bosses(p * 1.7 / sqrt(z / 6.) + 2.), q0 = 9. / z;
  float brise = N(p * 3.1 * q0, 2.) + .6 * N(p * 8.3 * q0, 5.) + .35 * N(p * 21. * q0, 7.); // ce qui casse les bords : herbe et roche se mêlent par petites touches
  float herbe = clamp(.545 + .16 * (tache - .48) + .012 * brise, .45, .60);
  float roche = .84 + .035 * brise + .03 * sin(26. * y / u_tranche.w + 7. * tache + 1.2 * brise) * smoothstep(.2, .5, pente);
  float nu = step(.03, pente - (.33 - .16 * smoothstep(.03, .11, y / z)) + .05 * brise);
  float m = z < 7. ? herbe : mix(herbe, clamp(roche, .80, .92), nu);
  float froid = y / z + .012 * brise + .05 * (creux - .5) - (z < 20. ? .196 : z < 40. ? .118 : .072);
  if (z > 7.) m = mix(m, 1., step(.0, froid) * step(pente + .05 * brise, .47));
  float prend = smoothstep(.36, .60, g + .55 * (tache - .5) + .25 * (.5 - creux) + .05 * brise);
  m = mix(sable, m, prend); m = mix(m, .10 + .035 * sat(y / .12), plage);
  if (arbre) m = .63;
  float onde = 78. * arete(p) + 7. * nd(p * .8).x + 8. * nd(p * 2.6).x, rides_ = cos(onde + .7 * sin(onde)) * exp(-.06 * t) * mix(.5, 1., smoothstep(5., 8., t)) * smoothstep(.45, 1.05, nd(p * .7 + 5.).x + .55 * nd(p * 3.1).x) * (1. - prend) * (1. - plage);
  float rude = arbre ? .5 : prend * mix(.10, .55, smoothstep(.72, .84, m) * smoothstep(1., .94, m)); vec2 q = p * 46. / z;
  n = normalize(n + vec3(.085, 0, -.05) * rides_ + rude * vec3(N(q, 1.) + .6 * N(q * 2.3, 2.), 0, N(q, 5.) + .6 * N(q * 2.3, 6.)) * .5);
  // Le grain : sable fin, brins dressés, d'autant plus serrés qu'ils sont loin ; des fleurs par endroits.
  float prox = smoothstep(9., 4., t), brins = N(e * vec2(430., 105.), 3.) * (1. - prox) + N(e * vec2(190., 40.), 7.) * (.35 + .65 * prox) + .6 * N(e * vec2(620., 150.), 5.);
  float fin = z < 7. ? mix(.035 * (hash12(floor(e * 1200.)) - .5) + .02 * N(p * 22., 1.), .115 * brins, prend) : 0.;
  float brillant = 1.;
  if (z < 7. && prend > .5) { vec3 b_ = brin(e.x, k, t); fin = .02 * brins; float f = b_.x < 0. ? .0 : b_.x; m = b_.z > .5 ? 1. : clamp(m + .075 * (b_.y - .5) - .035 * (1. - f), .44, .60); creux *= mix(.34, 1., f); brillant = b_.z > .5 ? 1.15 : mix(.18, 1.12, f * f * .4 + f * .6) * (.86 + .3 * b_.y); }
  // Un sapin est de l'herbe où la lumière se perd : lui donner sa couleur à lui cernerait l'herbe de noir.
  if (arbre) brillant = .40;
  float ciel = (arbre ? .46 : 1.) * (.5 + .5 * n.y) * mix(.50, 1., creux) * fin2 * (arbre ? sat(.35 + 2.2 * (haut - y) * 13. / z) : 1.) * (1. + 1.3 * fin);
  if (u_jour == 1) return vec4(sqrt(sat(recu(p, haut, n, SOIR, e) * brillant * (1. + 1.9 * fin))), sqrt(sat(recu(p, haut, n, MIDI, e) * brillant * (1. + 1.9 * fin))), 0, 1);
  // Sur la plage, la deuxième couleur dit la hauteur au-dessus de l'eau : c'est elle que lisent les vagues.
  return vec4(sqrt(sat(recu(p, haut, n, MATIN, e) * brillant * (1. + 1.9 * fin))), mix(ciel, (.30 + min(y, .12)) / .42, step(.5, plage)), m, 1); }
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
// Un bruit de `n` cases qui se raccorde dans les deux sens.
float vt(vec2 p, vec2 n, float s) { p *= n; vec2 i = floor(p), f = p - i; f = f * f * (3. - 2. * f); vec4 h; for (int k = 0; k < 4; k++) h[k] = hash12(mod(i + vec2(k & 1, k >> 1), n) + 7.7 * s); return mix(mix(h.x, h.y, f.x), mix(h.z, h.w, f.x), f.y); }
void main() { vec2 p = gl_FragCoord.xy / u_res; float e = .035 + .50 * p.y, clair = 1., l = 0.; vec3 d = vec3(0, e, 1), s = normalize(vec3(-.8, .45, .2));
  for (int i = 0; i < 90; i++) { float t = (1. + .55 * (float(i) + hash12(gl_FragCoord.xy)) / 90.) / e; vec3 q = vec3(p.x * 6., 0, 0) + d * t; float k = dense(q);
    if (k > 0.) { float m = 0.; for (int j = 1; j < 5; j++) m += dense(q + s * .05 * float(j * j)); float w = 1. - exp(-k * .11 / min(e * 6., 1.)); l += clair * w * exp(-.75 * m); clair *= 1. - w; } }
  // Les voiles hauts : de longues fibres que le vent étire et peigne, par bancs. Ils se raccordent aussi de bas en haut.
  vec2 h = p + vec2(.10 * vt(p, vec2(5, 2), 1.) + .02 * vt(p, vec2(17, 5), 2.), .16 * (vt(p, vec2(3, 2), 3.) - .5) + .05 * vt(p, vec2(9, 4), 6.)); float fibre = 0., b = .5;
  for (int i = 0; i < 6; i++) { float n = exp2(float(i)); fibre += b * vt(h, vec2(4. * n, 9. * n), 4. + float(i)); b *= .55; }
  float banc = .6 * vt(p, vec2(5, 3), 21.) + .4 * vt(p, vec2(11, 5), 31.);
  o = vec4(1. - clair, l / max(.001, 1. - clair), pow(smoothstep(.46, 1.02, fibre + .62 * (banc - .45)), 1.3), 1); }
