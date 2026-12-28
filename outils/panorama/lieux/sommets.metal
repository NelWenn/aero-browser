// Neige, granite et nuées. Une matière pour les massifs (0), une pour la neige où l'on se tient (2) et une pour ses
// rochers (3), puis le refuge (4 à 9) : pierre, toit, bois peint, vitre, bûches, fer.
// Plus bleue que la vraie : c'est à cela que la page reconnaît la neige, de la roche et de la nuée blanche.
constant float3 NEIGE = float3(.78, .84, .92);
constant float3 COUCHES = float3(.34, .87, -.36); // la foliation du massif, la même partout
inline float roc(float3 q) { return fbm(q, 4) + .5 * abs(bruit(q * float3(2.1, .5, 2.1))); }
inline float croute(float3 q) { return bruit(q * float3(3., 1., 9.)) + .5 * bruit(q * float3(7., 2., 17.)); }
// Le granite, fauve par endroits, noirci là où l'eau descend. `q` : à la finesse où on le regarde.
inline float3 granite(float3 q) {
  float3 c = mix(float3(.205, .195, .19), float3(.30, .235, .18), smoothstep(.05, .55, bruit(q * float3(.7, .25, .7) + 2.) + .3 * bruit(q * float3(3., .6, 3.))));
  return c * (.78 + .5 * roc(q * 2.2)) * mix(.60, 1., smoothstep(-.35, .15, bruit(q * float3(2.4, .22, 2.4)))); }
// Des lignes brisées, en X et Z : les pas qui suivent l'arête du refuge ; la trace de skis de celle où l'on se
// tient, qui monte de biais et se retourne aux conversions.
inline float ecart(float2 p, float2 a, float2 b) { float2 v = b - a, w = p - a; return length(w - v * sat(dot(w, v) / dot(v, v))); }
constant float2 PAS[10] = { float2(7.3, 13.62), float2(8.5, 13.55), float2(9.5, 13.42), float2(10.3, 13.26), float2(10.9, 13.24), float2(11.9, 13.36), float2(12.5, 13.6), float2(13.1, 13.9), float2(13.9, 14.1), float2(14.5, 14.22) };
constant float2 TRACE[5] = { float2(1.2, 8.), float2(6., 7.85), float2(10., 7.44), float2(7.4, 7.92), float2(9.3, 8.55) };
inline float piste(float2 p, constant float2 *l, int n, float tremble) { p += tremble * float2(bruit(float3(p * 1.3, 1.)), bruit(float3(p * 1.3, 2.))); float d = 9.; for (int i = 0; i + 1 < n; i++) d = min(d, ecart(p, l[i], l[i + 1])); return d; }

void matiere(thread Surface &s) {
  if (s.matiere == 0) {
    float e = pow(s.libre.y / 25., .5); float3 q = s.p / e; // vu de plus loin, le grain est plus gros
    float gros = fbm(q * .7, 3), lit = dot(s.p, COUCHES) / e * 1.7 + .7 * gros;
    float vire = smoothstep(.16, .02, abs(fract(lit) - .5)) * smoothstep(.05, .40, bruit(q * float3(.9, .5, .9) + 5. + floor(lit)));
    float tient = s.uv.x + .34 * bruit(s.p * float3(.22, .30, .22) * 25. / s.libre.y + 11.) - .04 + .45 * vire + .14 * gros + .32 * bruit(q * float3(5., 1.8, 5.)) + .24 * bruit(q * float3(12., 7., 12.)) + .12 * bruit(q * 27.) + .06 * clamp(-s.n.x, -1., 1.), neige = smoothstep(-.03, .04, tient);
    s.teinte = mix(granite(q), NEIGE, neige);
    // Les crevasses, en travers de la pente là où la glace est épaisse : courbes, brèves, jamais tout à fait parallèles.
    if (s.uv.y > 3.) { float t = s.p.y * 3. / e + 3. * fbm(q * .5, 4) + .35 * bruit(q * 3.), f = smoothstep(.13, .03, abs(fract(t) - .5)) * smoothstep(.06, .30, bruit(float3(q.x * .8, floor(t) * 3.7, q.z * .8))) * smoothstep(.94, .85, s.n.y) * smoothstep(.55, .70, s.n.y); s.teinte = mix(s.teinte, float3(.24, .42, .62), .85 * f * smoothstep(3., 5., s.uv.y)); }
    if (s.libre.y == 43.) s.teinte = mix(s.teinte, float3(.028, .036, .034), smoothstep(-4., -5.2, s.p.y)); // au fond des trouées, la forêt
    if (s.libre.y > 80.) s.teinte = float3(s.teinte.rg, smoothstep(80., 180., s.p.z)); // au plus loin, le bleu dit la distance
    if (s.vue && neige < .9) RELIEF(s, roc, q * 1.6, .06, .45 * (1. - neige));
    if (s.vue && s.libre.y < 14.) { float d = piste(s.p.xz, PAS, 10, .05); s.teinte *= mix(1., mix(.62, 1., smoothstep(.010, .028, d)), neige); } // les pas qui mènent au refuge
    return; }
  if (s.matiere == 2) {
    s.teinte = NEIGE; if (!s.vue) return;
    s.teinte *= mix(.70, 1., smoothstep(.018, .060, piste(s.p.xz, TRACE, 5, .10)));
    RELIEF(s, croute, float3(.93 * s.p.x + .36 * s.p.z, s.p.y, -.36 * s.p.x + .93 * s.p.z), .02, .006);
    return; }
  if (s.matiere == 3) { float3 q = s.p * 1.5 / s.libre.y; float neige = smoothstep(.80, .87, s.n.y + .14 * fbm(q * 2., 3)); s.teinte = mix(.75 * granite(q), NEIGE, neige); if (s.vue) RELIEF(s, roc, q * 3.5, .03, .40 * (1. - neige)); return; }
  float3 o = s.o;
  if (s.matiere == 4) { float2 m = abs(s.no.z) > .5 ? o.xy : o.zy; float r = floor(m.y / .32); float2 c = float2(m.x / .62 + .5 * r + .3 * h11(r), m.y / .32), f = fract(c); float id = h21(floor(c)), joint = min(min(f.x, 1. - f.x) * .62, min(f.y, 1. - f.y) * .32); s.teinte = mix(float3(.20, .19, .175), mix(float3(.33, .315, .295), float3(.43, .39, .335), id) * (.8 + .4 * h11(id * 91.)), smoothstep(.01, .045, joint)); return; }
  if (s.matiere == 5) { float j = abs(fract(s.uv.x / .55) - .5); s.teinte = float3(.27, .29, .31) * (.92 + .12 * h11(floor(s.uv.x / .55))) * mix(.72, 1., smoothstep(.0, .06, j)); s.reflet = .10; s.rugueux = .35; return; }
  if (s.matiere == 6) { s.teinte = float3(.33, .052, .036) * (.8 + .4 * h11(floor((o.x + o.z) / .13) + s.libre.y)); return; }
  if (s.matiere == 7) { s.teinte = float3(.035, .045, .055); s.reflet = .25; s.rugueux = .02; if (s.libre.y > .5 && s.vue) s.feu[uint(s.libre.y)] = 1.1; return; }
  if (s.matiere == 8) { float r = length(fract(o.xy / .18) - .5); s.teinte = mix(float3(.52, .37, .22), float3(.25, .17, .11), step(.42, r)) * (.7 + .5 * h21(floor(o.xy / .18))); return; }
  s.teinte = float3(.22, .22, .23); }

// La mer de nuages : de larges dômes, d'autres plus petits sur leur dos par endroits. Une houle les porte, une trouée
// s'ouvre au pied de l'arête, un banc monte contre les parois.
float4 nuees() { return float4(-9., -1.9, 6., .3); }
// Un champ de dômes, chacun de sa taille : de 0 à 0,95.
inline float domes(float2 p, float graine) {
  float2 g = floor(p), f = p - g; float h = 0.;
  for (int k = 0; k < 9; k++) { float2 c = float2(k % 3 - 1, k / 3 - 1), a = g + c + graine, d = c + h22(a) - f; float r = mix(.45, .95, h21(a + 7.7)); h = max(h, r * sqrt(max(0., 1. - dot(d, d) / (r * r)))); }
  return h; }
constant float4 TROUEES[2] = { float4(-15., 37.6, 9., 3.6), float4(37., 37.6, 10., 3.6) }; // au pied des deux sommets, où la paroi plonge vers la vallée : X, Z, demi-axes
inline float nappe(float3 p) {
  if (p.z > 33. && p.y < -6.5) return 1.;
  float loin = smoothstep(30., 100., p.z); float2 q = p.xz + 1.2 * float2(bruit(float3(p.xz * .16, 1.)), bruit(float3(p.xz * .16, 2.)));
  float d = -4.15 + .55 * bruit(float3(p.xz * float2(.045, .04), 3.)) + .4 * loin + 1.30 * domes(q / 7.5, 0.) - p.y;
  if (p.z > 33. && p.z < 43.) for (int k = 0; k < 2; k++) { float2 v = (q - TROUEES[k].xy) / TROUEES[k].zw; d -= 7. * exp(-pow(dot(v, v), 1.6)); }
  if (d < -1.2 || d > .5) return d;
  d += .80 * domes(q / 3.1, 40.) * smoothstep(-.35, .15, bruit(float3(p.xz * .10, 5.)));
  return d + .26 * (1. - loin) * domes(q / 1.15, 80.) * smoothstep(-.1, .3, bruit(float3(p.xz * .2, 6.))) + .10 * bruit(p * 1.1); }
// L'écharpe que la page promène : elle se referme sur elle-même au bout de 14,8 unités.
inline float bosses(float3 p) { return 2.4 * abs(bruit(p)) - .55; }
inline float echarpe(float3 p) {
  float a = p.x * 6.2831853 / 14.8, z = p.z - 400.; if (z < -1.5 || z > 5.) return 0.;
  float n = 0., f = 1., r = .55; for (int i = 0; i < 4; i++) { float t = (2.36 + .5 * z) * f; n += r * bosses(float3(t * cos(a), t * sin(a), p.y * f + 9. * float(i))); f *= 1.9; r *= .55; }
  return .16 * smoothstep(.0, 1., .42 - abs(p.y + 3.65) * .62 + 1.1 * n - .10 * abs(z - 1.7)); }
float densite(float3 p) {
  if (p.z < 19. || p.z > 240.) return p.z > 390. ? echarpe(p) : 0.;
  return smoothstep(0., .34, nappe(p)); }
