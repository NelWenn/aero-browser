// La forêt de Fontainebleau, côté rochers : la lande, les fougères, le chaos de grès, la clairière, la haute pinède.
// Modelée dans `outils/panorama/lieux/Foret.swift`. Ses plantes suivent la saison.
LANDS.forest = {
  // Du plus proche au plus lointain : distance, bas et haut dans la page, points par hauteur de page (ceux de `Foret.swift`).
  layers: [
    [6, 0.03, 1.055, 820],
    [13, 0.33, 1.055, 900],
    [25, 0.43, 1.055, 820],
    [43, 0.46, 1.055, 660],
    [86, 0.48, 0.8, 600],
  ],
  // Le jour de la forêt : une ombre grise plutôt que bleue, un air clair, et un soir doré tant que le soleil n'est pas
  // couché. `bright` et `dim` : l'œil s'ouvre quand le soleil baisse. `ground` et `sea` : sous les dossiers, quand la
  // caméra recule, du sable et des sous-bois, pas la mer.
  hours: {
    '-18': { ground: '0E1222', sea: '0E1222' },
    '-9': { ground: '20202F', sea: '20202F' },
    '-3.5': { ground: '4E4244', sea: '4E4244', bright: 1, dim: 0.95, soir: { sky: 'F6B482 D9A896 8292B0 3A5890', sun: 'F2B78C', shade: '7C8794', air: 'C6A996' } },
    1: {
      ground: '7C6352',
      sea: '7C6352',
      bright: 4.6,
      dim: 1.15,
      soir: { sky: 'FFD08C F6D2A0 AEBCCB 5580B4', sun: 'FFB666', shade: '8E98B0', air: 'EBC692', glow: 'FFDC9E' },
    },
    9: { ground: '806850', sea: '806850', bright: 3.7, dim: 1.05, shade: '9AA8C4', air: 'E8DCC8', soir: { sky: 'FFE0AC F4DEBC AFC6DC 5386C2', sun: 'FFD692', air: 'EBD3AC' } },
    22: { ground: '857058', sea: '857058', bright: 3.3, dim: 1, shade: 'A2B0C8', air: 'DCDEDA', sky: 'EEEAE0 C8DAE8 86B0DC 427CC4' },
    45: { ground: '857058', sea: '857058', bright: 3, dim: 1, shade: 'A4B4CC', air: 'D2D9D6', sky: 'E2ECF2 B8D4E9 72A8D9 3A7AC0' },
  },
  shader: `
// Les teintes de convention de \`foret.metal\`, et ce qu'en fait la saison : du 1er janvier (0) au 31 décembre (1).
const vec3 FERN = vec3(.10, .26, .02), STRAW = vec3(.26, .26, .02), HEATH = vec3(.20, .04, .20);
float spell(float a, float b) { return smoothstep(a - .035, a + .035, u_year) * smoothstep(b + .035, b - .035, u_year); }
vec3 seasoned(vec3 c, out float straws, out float plants, out vec3 rest) {
  float f = max(0., c.g - max(c.r, 1.35 * c.b) - .004) / .156, s = max(0., min(c.r, c.g) - c.b - 1.3 * max(c.r - c.g, 0.) - .08 * f - .012) / .228, h = max(0., min(c.r - c.g, c.b - .85 * c.g) - .004) / .156;
  float spring = spell(.30, .43), summer = spell(.43, .69), early = spell(.68, .76), gold = spell(.74, .84), late = spell(.84, .93);
  vec3 fern = mix(vec3(.225, .120, .058), vec3(.130, .215, .045), spring); fern = mix(fern, vec3(.092, .150, .040), summer); fern = mix(fern, vec3(.150, .158, .046), early); fern = mix(fern, vec3(.310, .178, .062), gold); fern = mix(fern, vec3(.230, .112, .048), late);
  vec3 straw = mix(vec3(.47, .335, .175), vec3(.190, .250, .075), spring); straw = mix(straw, vec3(.165, .200, .066), summer); straw = mix(straw, vec3(.300, .250, .085), early); straw = mix(straw, vec3(.500, .325, .105), gold); straw = mix(straw, vec3(.480, .310, .135), late);
  vec3 heath = mix(vec3(.150, .092, .066), vec3(.120, .128, .064), spell(.33, .58)); heath = mix(heath, vec3(.330, .140, .230), spell(.60, .72)); heath = mix(heath, vec3(.180, .098, .080), spell(.75, .90));
  straws = min(1., 1.25 * s); plants = min(1., f + s + h);
  rest = max(c + f * (fern - FERN) - s * STRAW + h * (heath - HEATH), 0.); return rest + s * straw; }
// L'air entre l'œil et le plan \`k\` : mince à midi, plus épais vers les pieds. Dans le brouillard, chaque plan pâlit d'un
// cran, du sable presque net au lointain disparu, et reste plus sombre que l'air derrière lui.
vec3 hazed(int k, vec3 s, float x, float e) {
  float fk = float(k), fine = ways.y * (1. - u_dark) * (1. - u_sky.x), h = mix(float[5](0., .02, .06, .20, .40)[k], float[5](0., .01, .03, .10, .22)[k], fine) + (u_sky.y + u_sky.z) * .05 * fk;
  if (k == 4) h -= .4 * h * smoothstep(.02, .12, e);
  float low = k == 0 ? 0. : smoothstep(k == 1 ? .02 : .06, k == 1 ? -.26 : k == 2 ? -.15 : -.07, e + .05 * (AT(u_noise, vec2(x * .16 + fk * .31 - u_drift, e * .5 + fk * .2), 0.).g - .5));
  float fog = k == 0 ? .04 + .22 * smoothstep(-.34, -.08, e) : float[5](0., .40, .66, .87, .97)[k];
  return mix(s, air, sat(h * (1. + .6 * low) + u_mist * (.10 + .12 * fk) + u_sky.w * fog)); }
vec3 paint(int k, vec2 q, vec2 p, float e, out vec4 t) {
  t = plan(k, q); if (t.a < .004) return vec3(0);
  float fk = float(k), x = u_view[k].x + p.x * u_view[k].y, far = float[5](1., 2.17, 4.17, 7.17, 14.3)[k];
  // Le vent : ce qui est vert ou blond et tout proche frémit, d'autant plus haut sur sa tige.
  if (k < 2 && u_wind > 0. && u_blur < .0004 && min(t.r, t.g) - t.b > .03) {
    float v = AT(u_noise, vec2(x * far * .11 - u_time * .05, .3 * fk), 1.).a - .5;
    t = plan(k, q + vec2(u_wind * .0030 * v * sin(u_time * 1.7 + 30. * x) * smoothstep(-.21, -.10, e) / u_box[k].z, 0)); }
  vec4 j = light(k, q); j *= j; j.rgb = mix(j.rgb * clouded(x * far, .21 * fk + .5 * e), vec3(.55 * j.a), .85 * smoothstep(.2, .8, u_sky.x)); // un ciel bouché n'a plus d'ombres
  float straws, plants, bare = k > 0 ? (1. - spell(.29, .89)) * smoothstep(-.02, .05, e) : 0.; vec3 rest, m = seasoned(t.rgb, straws, plants, rest);
  // L'hiver, les bouleaux sont nus : on voit leurs rameaux, et à travers.
  if (bare > 0.) { m = mix(m, mix(rest, vec3(.13, .09, .08), straws), bare); t.a *= 1. - .82 * bare * smoothstep(.15, .7, straws); }
  t.a *= 1. - u_back * smoothstep(.94, 1.05, p.y); // de loin, les fûts que le cadre coupait s'effacent dans le ciel
  // La pluie fonce la terre et la pierre, et avive leurs couleurs.
  float rain = smoothstep(0., .45, u_sky.y); m = moonlit(mix(m, max(mix(vec3(dot(m, vec3(.3, .6, .1))), m, 1.4), 0.) * .62 * pow(m + .02, vec3(.3)), rain));
  // Le sable à découvert, reconnu à sa blondeur.
  float sand = smoothstep(.0, .10, t.r - 1.55 * t.b) * smoothstep(.45, .62, j.a) * (1. - plants);
  // La neige tient sur ce qui regarde le ciel : le sol, le dessus des rochers, les plateaux des pins, les fougères
  // couchées ; pas sur le fût tout proche, dont elle moucheterait l'écorce. Elle éclaire tout autour d'elle.
  if (u_white > 0.) { float needles = smoothstep(.0, .012, m.g - m.r) * (1. - plants), n = AT(u_noise, vec2(x * far * .13, e * 3.), 0.).a - .5;
    m = mix(m, vec3(.90, .93, .97), min(1., u_white) * smoothstep(.62, .82, j.a + (k == 0 ? .16 - .34 * smoothstep(-.15, -.10, e) : .03 * fk) + .12 * sand + .52 * plants + .52 * needles + .16 * n)); }
  vec3 s = relit(m, j * (1. + .55 * u_white), vec3(0));
  // Le bord des cimes s'allume du côté du soleil, quand il est derrière elles.
  if (k > 0 && k < 4 && u_sun.w > 0.) { vec2 d = u_sun.xy - vec2(orb.x, e); float r = length(d); if (r < .8) s += lit * .8 * (1. - plan(k, q + d / max(r, .001) * .0024 / u_box[k].zw).a) * exp(-3. * r) * u_sun.w * (1. - u_sky.x); }
  // Sous la pluie, le dessus des pierres luit, et deux ou trois flaques dorment dans la clairière, où le sable est tassé.
  if (rain > 0. && k < 2) { float pool = k < 1 ? .08 : .46 * smoothstep(.585, .67, AT(u_noise, vec2(x * far * .42 + .3, 1.84 / max(-e, .05) * .055), 0.).g) * smoothstep(-.235, -.215, e);
    s = mix(s, air, rain * (1. - plants) * mix(.24 * smoothstep(.60, .90, j.a), pool, sand)); }
  s = mix(s, dull(s), (k < 2 ? .6 : 1.) - .5 * rain);
  return hazed(k, s, x, e); }
vec3 below(vec2 p, float e) { return air; }
// Des lucioles, au ras des fougères, les nuits de juin et du début de juillet : dix, qui dérivent et s'éteignent.
vec4 glowworms(vec2 p, float on) {
  if (p.y < .34 || p.y > .50) return vec4(0);
  vec2 a = vec2(u_view[1].x + p.x * u_view[1].y, p.y); float s = 0.;
  for (int i = 0; i < 10; i++) { vec2 h = hash22(vec2(float(i) * 7.3, 3.1)); float w = .31 * u_time + 40. * h.y;
    vec2 at = vec2(h.x * 2.6 - .1 + .012 * sin(w * .7 + 9. * h.x), .375 + .085 * h.y * h.y + .006 * sin(w * 1.1)), d = (a - at) / .0022;
    s += smoothstep(.15, .9, sin(w * 1.9 + 20. * h.x)) * (exp(-dot(d, d)) + .07 * exp(-.06 * dot(d, d))); }
  return vec4(vec3(.78, 1., .36), sat(s * on)); }
vec4 veil(int k, vec2 p, float e) {
  float glow = k == 1 ? u_dark * spell(.415, .525) * (1. - u_sky.y) * (1. - u_blur * 20.) : 0.; if (glow > .01) return glowworms(p, glow);
  // Entre les fûts du fond, encore des fûts, pas le ciel ; dans le brouillard, un gris uni, sans nuage.
  if (k == 5) { float wood = .9 * smoothstep(.10, .03, e); return vec4(mix(air * vec3(.50, .55, .48), mix(air, vec3(1), .12), u_sky.w), max(wood, .97 * u_sky.w)); }
  // La brume du matin dort dans les creux et déborde en langues entre les rochers ; le soir n'en garde qu'un souffle.
  if (k < 1) return vec4(0);
  float dawn = (smoothstep(.20, .75, ways.x) + .35 * smoothstep(.3, .8, ways.z)) * (1. - .8 * u_dark) * (1. - .6 * u_sky.x) * (1. - u_sky.w); if (dawn < .01) return vec4(0);
  float n = AT(u_noise, vec2((u_view[k].x + p.x * u_view[k].y) * .5 - u_drift, e * 1.6 + .37 * float(k)), 0.).g;
  float mass = float[4](.26, .30, .42, .46)[k - 1] * smoothstep(float[4](-.05, .06, .12, .15)[k - 1], k == 1 ? -.14 : -.05, e + .16 * (n - .5)); if (k == 1) mass *= smoothstep(.42, .62, n) * smoothstep(-.215, -.17, e);
  // Vers le soleil, elle est dorée ; entre les fûts, elle montre à peine ses rayons.
  vec2 d = vec2(orb.x, e) - u_sun.xy; float r = length(d); d /= max(r, .001);
  if (k == 2) mass += .16 * smoothstep(.50, .80, AT(u_noise, d * .23 + .4, 1.).g) * smoothstep(.02, .30, r) * exp(-1.6 * r) * smoothstep(.0, -.5, d.y) * u_sun.w;
  return vec4(mix(air, lit, .75 * exp(-1.3 * abs(d.x * r))), dawn * mass); }
`,
};
