// La côte : une mer, sa plage et ses dunes, une prairie, un massif. Peinte par `outils/panorama/peindre.mjs`,
// qui y range des matières (`matter`) et non des couleurs.
LANDS.coast = {
  // Du plus proche au plus lointain : distance, bas et haut dans la page, points par hauteur de page.
  layers: [
    [6, 0, 0.6, 1050],
    [13, 0.28, 0.68, 1260],
    [25, 0.38, 0.76, 1260],
    [43, 0.44, 0.8, 1260],
    [86, 0.48, 0.84, 1260],
  ],
  // Du fond de l'eau à la neige : sable, herbe, lande, roche.
  matter: [
    [0, '9C8A6C'],
    [0.1, 'A48A68'],
    [0.13, 'B4936C'],
    [0.2, 'E4B68A'],
    [0.34, 'F0CFA6'],
    [0.4, 'DCC78E'],
    [0.47, 'C6B473'],
    [0.58, '8A9E56'],
    [0.64, '6E8A50'],
    [0.74, '87806B'],
    [0.8, '8E8174'],
    [0.88, 'AA9E96'],
    [0.95, 'C8CCD4'],
    [1, 'F4F7FC'],
  ],
  shader: `
// La traînée d'un astre sur l'eau.
float trail(float x, float e, float v) { x /= .020 + .22 * e; return exp(-x * x) * smoothstep(.02 + 1.1 * e, .42 + 1.1 * e, v + .22) * (.95 - 1.1 * e); }
// La mer : une houle en trois longueurs, qui renvoie le ciel et les caps.
vec3 sea(vec2 p) {
  float e = Y0 - p.y, z = EYE * F / max(e, .002), xw = (u_view[0].x * Z0 + p.x * u_view[0].y * z) / F;
  vec2 q = vec2(xw * .047, z * .41) / 8.; float n = log2(57. / (e * e * u_res.y) + 1e-6);
  float v = 1.7 * (AT(u_noise, q + u_time * vec2(.0016, .0050), n).r + .62 * AT(u_noise, q * 2.7 + u_time * vec2(-.004, .011), n + 1.4).r + .40 * AT(u_noise, q * 7.1 + u_time * vec2(.006, .024), n + 2.8).r - 1.01);
  float m = max(.004, e * .9 + (.05 + .22 * e) * v);
  vec3 r = heaven(m, orb + vec2(.02 * v, 0)), air = tone(AIR, u);
  float cape = AT(u_p4, (vec2(u_view[4].x + (p.x + .02 * v) * u_view[4].y, Y0 + m) - u_box[4].xy) / u_box[4].zw, u_fine + 3.5).a, ridge = AT(u_p3, (vec2(u_view[3].x + (p.x + .02 * v) * u_view[3].y, Y0 + m) - u_box[3].xy) / u_box[3].zw, u_fine + 3.5).a;
  r = mix(mix(r, mix(air, tone(SHADE, u), .25), cape * .7 * exp(-9. * e)), mix(air, tone(SHADE, u), .5), ridge * .8 * exp(-5. * e));
  vec3 c = mix(tone(SEA, u), r, mix(.95, .42, sat(e * 2.1)));
  c = mix(c, mix(tone(GLOW, u), vec3(1), .35) * 1.15, sat(u_sun.w * smoothstep(.5, .1, u_sun.y) * trail(orb.x - u_sun.x, e, v)));
  c = mix(c, MOON, sat(.85 * u_moon.z * trail(orb.x - u_moon.x, e, v)));
  return mix(c, heaven(.002, orb), exp(-e * 90.) * .75); }
vec3 paint(int k, vec2 q, vec2 p, float e, out vec4 t) {
  t = plan(k, q); if (t.a < .004) return vec3(0);
  float fk = float(k), x = u_view[k].x + p.x * u_view[k].y, z = k == 0 ? Z0 : Z0 / .46, near = 1. / max(.05, Y0 + .10 - p.y), v = 0.;
  if (k < 2) { // le vent : des voiles de sable, des vagues dans l'herbe, dont les brins se couchent
    vec2 w = vec2(x * z * .045 - u_time * .045, near * .10 + x * .06); v = AT(u_noise, w * vec2(1, 2.4), 1.).a + .6 * AT(u_noise, w * vec2(2.3, 5.1) - vec2(u_time * .06, 0), 1.5).r - .8;
    if (k == 0 && u_blur < .0004 && t.b > .42 && t.b < .64) { q.x += u_wind * .0016 / u_box[k].z * v * min(near, 7.) * (.6 + .4 * sin(u_time * 2.1 + x * 40.)); t = AT(u_p0, q, u_fine); } }
  float l = t.r * t.r * ways.x, dry = smoothstep(.13, .20, t.b);
  float white = 0., far = z * float[5](1., 1., 1.9, 3.3, 6.6)[k];
  if (ways.y + ways.z > .002 || u_white > 0.) { vec2 j = light(k, q).rg; l += dot(j * j, ways.zy);
    // La neige tient sur ce qui regarde le ciel, par plaques au premier plan ; jamais sur la grève mouillée.
    if (u_white > 0.) white = smoothstep(.62, .22, 1.25 - u_white - .55 * j.g + .5 * (AT(u_noise, vec2(x * far * .10, k < 2 ? near * .16 : e * 3.), 0.).a - .5)) * (k < 2 ? smoothstep(.145, .19, t.b) * .92 : 1.); }
  if (k < 2) { float grass = smoothstep(.40, .46, t.b) * smoothstep(.68, .62, t.b); l *= 1. + u_wind * dry * v * mix(.55, 1.5, grass); t.g *= 1. + u_wind * grass * v * .5; }
  l *= clouded(x * far, k == 0 ? .02 * near : .21 * fk + .5 * e);
  vec3 m = moonlit(tone(MATTER, t.b));
  if (k < 2) m *= 1. - .34 * u_sky.y; // la pluie fonce la terre
  m = mix(m, vec3(.80, .86, .94), white);
  vec3 s = 1. - exp(-1.25 * m * (sun * l + shade * t.g));
  if (t.b < .138) { // la rive : la vague monte, laisse sa dentelle, se retire
    float h = t.g * .42 - .30; vec2 w = vec2(x * z, EYE * F * F / max(Y0 - p.y, .002)) / F;
    float fold = AT(u_noise, w * vec2(.045, .08), 1.).g - .5, front = .030 + .022 * sin(u_time * .55 + 8. * fold) + .05 * fold, d = front - h;
    vec2 lace = AT(u_noise, w * .42 + .03 * fold + vec2(u_time * .005, 0), log2(410. / ((Y0 - p.y) * (Y0 - p.y) * u_res.y) + 1e-6) - .7).ba; float mesh = lace.x + .5 * (lace.y - .5);
    float foam = smoothstep(-.001, .002, d) * exp(-max(d, 0.) * 22.) * smoothstep(.30, .04, mesh - .34 * exp(-max(d, 0.) * 130.));
    for (int i = 0; i < 2; i++) { float f = fract(u_time * .05 + float(i) * .5 + .4 * fold), y = mix(-.27, .01, f) - h; foam = max(foam, smoothstep(-.002, .004, y) * exp(-max(y, 0.) * 17.) * smoothstep(.08, .45, f) * smoothstep(1., .75, f) * smoothstep(.32, .05, mesh - .30 * exp(-max(y, 0.) * 60.))); }
    s = mix(s * mix(.82, 1., smoothstep(front - .004, .10, h)), mix(tone(SHOAL, u), sea(p), smoothstep(-.02, -.28, h)), smoothstep(-.002, .02, d) * mix(.30, 1., smoothstep(.0, -.12, h)));
    s = mix(s, tone(FOAM, u), foam * mix(.94, mix(.42, .26, u_dark), smoothstep(u_foot.x, u_foot.y, (p.y - Y0) / u_zoom + u_hz) * (1. - u_back))); // plus discrète sous les textes
    wet += left * t.a * smoothstep(.0, -.10, h); }
  float haze = float[5](0., .10, .30, .48, .66)[k] + u_sky.y * .035 * fk + u_sky.z * .040 * fk;
  float fog = k == 0 ? 0. : smoothstep(k == 1 ? .02 : .06, k == 1 ? -.26 : k == 2 ? -.15 : -.07, e + .05 * (AT(u_noise, vec2(x * .16 + fk * .31 - u_drift, e * .5 + fk * .2), 0.).g - .5));
  s = mix(s, air, sat(max(haze, fog * .88) + u_mist * (.10 + .12 * fk) + u_sky.w * (k == 0 ? .10 + .30 * smoothstep(-.42, -.08, e) : .52 + .14 * fk)));
  return dull(s); }
vec3 below(vec2 p, float e) { float land = smoothstep(.50, .66, u); vec3 f = land < 1. ? sea(p) : air; wet += left * (1. - land); return mix(f, mix(heaven(0., orb), air, smoothstep(0., -.06, e)), land); }
vec4 veil(int k, vec2 p, float e) { return vec4(0); }
`,
};
