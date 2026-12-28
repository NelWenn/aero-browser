// Les toits de zinc de Paris, vus d'une fenêtre sous les combles. Peints par `outils/panorama/lieux/Toits.swift`.
LANDS.roofs = {
  // Du plus proche au plus lointain : distance, bas et haut dans la page, points par hauteur de page (ceux de `Toits.swift`).
  layers: [
    [6, 0, 0.665, 1050],
    [13, 0.3, 0.84, 1050],
    [25, 0.31, 0.74, 1050],
    [43, 0.33, 0.7, 1050],
    [86, 0.37, 0.68, 1050],
  ],
  // La neige des trois premiers plans, bout à bout : la lumière que chaque point en reçoit, rien là où elle ne tient pas.
  own: true,
  // Ce qui monte au-dessus d'un plan, en hauteurs de page : les fumées, qu'un voyage couperait net.
  over: [0, 0.2, 0, 0, 0],
  // Écrit par `encode.py`.
  nook: [[-0.12268, 0.67087, 1.46041, 0.33883], [-0.02817, 0.48544, 0.93616, 0.27573], [0.0, 0.28544, 0.7204, 0.21942], [-0.00428, 0.12718, 0.62268, 0.18835], [0.0, 0.00194, 0.55492, 0.15825]],
  // Un ciel de Paris : plus pâle, à peine voilé ; la nuit, la ville le réchauffe au ras des toits.
  hours: {
    '-18': { sky: '76553A 3E3840 1A213C 0A1024', shade: '30405C', air: '423B40', glow: '8F8C9E', ground: '12172A' },
    '-9': { sky: 'A5988F 67718A 304669 162A56', air: '5E6880', shade: '475C80', ground: '1E2638', soir: { sky: 'BC957C 6E7688 334A68 182C50', air: '6C6A74', shade: '475C80', glow: 'D9A788' } },
    '-3.5': { sky: 'F0CDB0 D0BFB4 8899B2 466397', shade: '74879F', ground: '363C4A', soir: { sky: 'F0B98A D8AC90 8794AA 425C84', air: 'BE9F8C', shade: '677C98' } },
    1: { sky: 'F8D6B0 EACBB4 AEB9CC 5C83B6', bright: 1.9, shade: '8396B0', ground: '474C58', soir: { sky: 'F8D09A EECFA8 B1BDC8 5E7FAA', bright: 2.1, shade: '788DA8' } },
    9: { sky: 'F6E4CA E8DDCE A9BDD3 5F8AC0', bright: 2, shade: '92A5C2', air: 'E0D6CB', ground: '525866', soir: { sky: 'F7E3B8 EEDFC2 B7C9D8 6C93C0', air: 'E2D3BA' } },
    22: { sky: 'ECEAE3 CBDAE5 93B4D6 5A88C2', sun: 'FFF3E4', bright: 2.45, shade: '9CAECB', dim: 0.82, air: 'D3DCE2', ground: '575D69' },
    45: { sky: 'E3EAEE BFD4E6 84ACD8 4C7EC2', bright: 2.5, shade: '98B0D2', dim: 0.84, air: 'C6D4DF', ground: '585F6C' },
  },
  shader: `
// Les versants du premier plan (\`FACES\` de \`Toits.swift\`) : bord gauche, faîtage, sa distance, tangente de la pente ; en mètres.
const vec4 ROOFS[7] = vec4[7](vec4(-16., -1.3, 9.2, .2867), vec4(-4.9, -1.45, 9.2, .2679), vec4(5.5, -1.2, 9.5, .3057), vec4(17.9, -1.5, 9., .2493), vec4(25.9, -1.3, 9.4, .2867), vec4(35.2, -1.48, 9.1, .2679), vec4(64., 0., 0., 0.));
// Où l'on est sur ces toits : le long du faîtage, puis en descendant la pente.
vec2 slope(float x, float e) {
  vec2 r = vec2(x, 0.); for (int i = 0; i < 6; i++) { vec4 a = ROOFS[i]; float z = (a.y - a.z * a.w) / min(e / F - a.w, -.01), w = 17. + (x * 7.4534 - 17.) / (1. + .145 * (8.5714 / z - 1.)); if (w > a.x && w < ROOFS[i + 1].x) r = vec2(w, a.z - z); }
  return r; }
// D'où vient le jour. Le soleil tourne : ses ombres passent de l'autre côté entre la fin de la matinée et le milieu de
// l'après-midi. Il s'éteint sous les nuages et au coucher : il ne reste alors que la lumière du ciel, sans ombre portée.
float lighted(vec4 j) {
  float q = (u_sun.x - .156) / min(u_large * .44, .94), noon = smoothstep(.60, .06, abs(q)), low = (1. - noon) * (1. + .8 * smoothstep(.2, .8, u_sun.y));
  return mix(dot(j.rgb, vec3(q < 0. ? low : 0., noon, q < 0. ? 0. : low)), .62 * j.a, max(max(u_dark, smoothstep(.02, -.09, u_sun.y)), smoothstep(.35, .85, u_sky.x))); }
// Un soir de pluie ou de neige : ni or ni paille, un gris d'ardoise.
float gloom() { return .92 * sat(2. * u_sky.y + u_sky.z) * smoothstep(.62, .20, u_sun.y) * (1. - u_dark); }
vec3 gloomy(vec3 c) { return mix(c, dot(c, vec3(.2126, .7152, .0722)) * vec3(.62, .73, .88), gloom()); }
vec3 paint(int k, vec2 q, vec2 p, float e, out vec4 t) {
  t = plan(k, q); if (t.a < .004) return vec3(0);
  float fk = float(k), x = u_view[k].x + p.x * u_view[k].y, far = float[5](1., 2.17, 4.17, 7.17, 14.3)[k];
  vec4 j = light(k, q); j *= j;
  vec3 c = t.rgb / max(dot(t.rgb, vec3(.2126, .7152, .0722)), .01), l = lamps(k, q) * (k == 4 ? vec3(1.4, 8., 8.) : k == 3 ? vec3(1., 2., 2.) : vec3(1));
  // Les arbres suivent la saison : roux en automne, un bois gris en hiver.
  float leaf = smoothstep(.01, .04, t.g - max(t.r, t.b)), cold = smoothstep(.80, .88, u_year) + smoothstep(.27, .20, u_year), fall = smoothstep(.70, .80, u_year) * (1. - cold);
  vec3 m = mix(t.rgb, mix(t.rgb, t.g * vec3(.95, .78, .66), cold) * mix(vec3(1), vec3(1.9, .95, .6), fall), leaf);
  // Le zinc et l'ardoise, bleutés, foncent et luisent sous la pluie ; le plâtre boit.
  float tin = smoothstep(-.012, .004, t.b - t.r), lum = dot(t.rgb, vec3(.21, .72, .07)), n = AT(u_noise, vec2(x * far * .10, e * 3.), 0.).a, white = 0.;
  m = moonlit(m) * (1. - u_sky.y * mix(.34, .58, tin));
  float d = lighted(j);
  if (u_white > 0.) {
    if (k < 3) { // elle est modelée : sa lumière dit où elle est, et comment elle se bombe
      vec3 o = AT(u_own, vec2(x + 1.3 + float[3](0., 7.9, 13.)[k], p.y) / vec2(16.848, .78), u_fine).rgb; o *= o;
      white = smoothstep(.04, .22, o.r + o.g + o.b) * smoothstep(0., .6, u_white); j.a = mix(j.a, 1., .5 * white); d = mix(d, .62 * (1.65 * o.r + .65 * o.b + .36 * o.g), white); }
    else // au loin, elle tient sur le zinc presque plat, moins bleu que les brisis, et qui voit tout le ciel
      white = snowed(1., n) * tin * smoothstep(.125, .165, lum) * smoothstep(.36, .30, lum) * smoothstep(1.26, 1.19, t.b / max(t.r, .01)) * smoothstep(.50, .62, j.a);
    m = mix(m * (1. - .22 * u_white * (1. - white)), vec3(.90, .93, .98), white); }
  // La rue est ambrée ; chaque pièce tire sa couleur de sa lampe et de ses rideaux.
  vec3 feux = l.r * vec3(1., .64, .36) * c + (l.g * vec3(1., .62, .30) + l.b * vec3(1., .67, .38)) * c;
  // Au loin, une fenêtre n'est plus qu'un point : jaune, blanc, bleu parfois, par grappes, et trois sur quatre s'éteignent tôt.
  if (k == 4 && u_lamps.y + u_lamps.z > 0.) { vec2 a = vec2(x, p.y) * vec2(150., 170.), i = floor(a), h = hash22(i), g = hash22(i + 31.); a = (fract(a) - .25 - .5 * h) / vec2(150., 170.);
    float on = step(g.x, .34 * smoothstep(.36, .58, AT(u_noise, vec2(x * .9, p.y * 2.), 0.).g)) * (1. - max(tin, leaf)) * smoothstep(-.09, -.06, e) * exp(-60. * l.r);
    feux += on * exp(-dot(a, a) / 1.1e-6) * (h.y < .25 ? u_lamps.z : u_lamps.y) * mix(.25, 1.1, g.y) * (h.x < .62 ? vec3(1., .62, .27) : h.x < .9 ? vec3(.85, .82, .72) : vec3(.35, .50, .85)); }
  j.rgb = vec3(d * clouded(x * far, .21 * fk + .5 * e)); vec3 s = relit(m, j, feux);
  // Le zinc mouillé est un miroir gris : le ciel s'y étire dans le sens de la pente, plus clair vers le faîtage.
  if (u_sky.y > 0.) { float up = smoothstep(.5, .95, j.a) * tin * smoothstep(.08, .13, lum), sheen;
    if (k == 0) { vec2 w = slope(x, e); float a = AT(u_noise, vec2(w.x * .43, w.y * .030 + .2), 0.).r, b = AT(u_noise, vec2(w.x * 1.7, w.y * .11 - u_time * .010), 0.).a; sheen = mix(.85, .30, sat(w.y / 3.4)) * smoothstep(.34, .70, .65 * a + .45 * b) + .06; }
    else sheen = .46 * smoothstep(.2, .75, AT(u_noise, vec2(x * far * .9, e * far * .09), 1.).r) + .08;
    s = mix(s, heaven(.34, orb) * 1.05, u_sky.y * up * sheen * (1. - white)); }
  // Par temps clair, l'air ne se voit qu'au bout de la rue ; il s'épaissit quand le soleil est bas.
  s = aired(k, s, x, e, float[5](0., 0., .02, .06, .16)[k] * (1. + 1.4 * smoothstep(.30, .02, u_sun.y) * (1. - u_dark) - u_sky.y)); // la pluie a la sienne
  return mix(mix(dull(s), gloomy(s), .8 * gloom()), s, sat(4. * feux.r)); } // le mauvais temps ternit le jour, pas les lampes
vec3 below(vec2 p, float e) { return air; }
vec4 veil(int k, vec2 p, float e) {
  // La lueur de la ville éteint presque toutes les étoiles.
  if (k == 5) return e > 0. ? vec4(gloomy(heaven(e, orb)) * (1. - .5 * gloom() * AT(u_noise, vec2(orb.x * .5 - u_drift, e * 1.6), 0.).g), max(gloom(), .92 * u_dark * (1. - u_sky.w) * smoothstep(.6, .2, u_sky.x) * smoothstep(.03, .06, length(orb - u_moon.xy)))) : vec4(0);
  // Deux fumées, quand il fait nuit ou froid : fines, hachées par l'air, couchées par le vent.
  if (k != 1) return vec4(0);
  float cold = max(.8 * u_dark, max(smoothstep(.83, .90, u_year), smoothstep(.22, .15, u_year))) * (1. - .7 * u_sky.y) * (1. - .9 * u_sky.w); if (cold < .01) return vec4(0);
  vec2 at = vec2(u_view[k].x + p.x * u_view[k].y, e), d = at - (at.x < .4 ? vec2(-.628, .240) : vec2(1.337, .098));
  if (d.y < 0. || d.y > .30 || d.x < -.1 || d.x > .6) return vec4(0);
  float n = AT(u_noise, vec2(d.y * 1.4 - u_time * .012, .37), 0.).g, c = (d.x - (.8 + 3. * u_wind) * d.y * d.y - .10 * d.y - (n - .5) * .22 * smoothstep(0., .16, d.y)) / (.0045 + .080 * d.y);
  return vec4(gloomy(mix(air, lit, .55)), cold * exp(-c * c) * smoothstep(0., .006, d.y) * exp(-d.y * 12.) * .75 * smoothstep(.22, .56, AT(u_noise, vec2(d.x * 2.6, d.y * 1.9 - u_time * .02), 0.).g)); }
`,
};
