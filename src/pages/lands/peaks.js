// La haute montagne, d'une arête à 2 900 m : le refuge au bord du vide, une mer de nuages, deux sommets de granite et
// de glace, et des chaînes jusqu'à l'horizon. Modelée dans `outils/panorama/lieux/Sommets.swift`.
LANDS.peaks = {
  // Du plus proche au plus lointain : distance, bas et haut dans la page, points par hauteur de page (ceux de `Sommets.swift`).
  layers: [
    [6, 0, 0.46, 1050],
    [13, 0.3, 0.6, 1050],
    [25, 0.33, 0.8, 1050],
    [43, 0.41, 0.92, 1050],
    [86, 0.465, 0.73, 1050],
  ],
  // Écrit par `encode.py`.
  nook: [[0.0, 0.0, 0.0, 0.0], [-6.85632, -0.67606, 15.08621, 2.22535], [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0]],
  own: true,
  // L'air est rare : un ciel plus sombre en haut, des ombres franchement bleues. `ground` et `sea` : sous les dossiers,
  // quand la caméra recule, le bleu d'une combe à l'ombre.
  hours: {
    '-18': { ground: '0C1832', sea: '0C1832' },
    '-9': { ground: '1A2A4A', sea: '1A2A4A', shade: '40589C' },
    '-3.5': { ground: '30456A', sea: '30456A', shade: '627AB4', soir: { ground: '30456A', shade: '5672AE' } },
    1: { ground: '3E5680', sea: '3E5680', shade: '6E8AC6', soir: { ground: '3E5680', sun: 'FF9E68', shade: '5E7EC0', air: 'DDAE98' } },
    9: { ground: '46618E', sea: '46618E', shade: '789AD4', soir: { shade: '6E92CE', air: 'E2C6B2' } },
    22: { ground: '4A6694', sea: '4A6694', sky: 'EAF0F4 B4D2EE 5E9ADE 2560B8', shade: '7AA0E0', air: 'CCDEEE' },
    45: { ground: '4A6694', sea: '4A6694', sky: 'DCEAF6 98C4EC 4688D6 1C54AE', shade: '78A2E4', air: 'BCD6EE' },
  },
  shader: `
// Ce que le temps ôte à la vue : la pluie devient grésil, la neige bouche tout.
float murk(int k) { return (u_sky.y * .15 + u_sky.z * .13) * float(k); }
vec3 cloudy(float direct, float open) { return 1. - exp(-1.2 * mix(vec3(.94, .93, .92), vec3(.62, .74, .98), u_dark) * (sun * 1.15 * pow(direct * 1.2, 1.9) + shade * mix(.52, 1.15, u_sky.x) * open)); }
// D'où vient le jour. À midi, un peu du soleil de dix heures : les faces gardent leurs deux côtés. Au ras de l'horizon,
// la lumière remonte la face des cimes.
float low() { return smoothstep(.22, .06, u_sun.y) * (1. - u_dark); }
vec3 whence() { return ways + ways.y * vec3(.72, -.62, 0.) * (1. - u_dark) * (1. - u_sky.x) + vec3(0, .45 * low(), 0); }
// La part de l'ombre qui, au ras de l'horizon, monte du fond des vallées.
float risen(int k, float e) { float line = .20 - 2.4 * u_sun.y; return u_dark > .5 ? 1. : smoothstep(line - .05, line + .05, e + (k < 2 ? -.06 : 0.)); }
vec3 paint(int k, vec2 q, vec2 p, float e, out vec4 t) {
  t = plan(k, q); if (t.a < .004) return vec3(0);
  float fk = float(k), x = u_view[k].x + p.x * u_view[k].y, far = float[5](1., 2.17, 4.17, 7.17, 14.3)[k];
  float cloud = k == 4 ? smoothstep(.84, .97, t.r) : k > 1 ? smoothstep(.70, .84, t.r) * smoothstep(.09, .04, t.b - t.r) : 0.;
  vec4 j = light(k, q); j *= j;
  // La nuée est blanche, la neige un peu bleue, la roche ni l'un ni l'autre. Au plus loin, le bleu dit la distance.
  float deep = 0., snow = smoothstep(.03, .09, t.b - t.r);
  if (k == 4) { deep = t.b; snow = smoothstep(.35, .65, t.g); t.b = mix(t.r * .95, .92, snow); }
  snow *= 1. - cloud;
  float high = risen(k, e); vec3 from = whence(), m = t.rgb, s = vec3(0);
  if (k == 0) from += ways.y * vec3(.35, -.22, 0.) * (1. - u_dark); // et la neige proche, son grain
  float direct = dot(j.rgb, from) * clouded(x * far, .21 * fk + .5 * e) * high;
  if (cloud > 0.) {
    s = cloudy(direct, j.a);
    if (k == 2) s = mix(s, shade * .50, .55 * smoothstep(-.145, -.215, e) * (1. - u_dark) * (1. - u_sky.x)); // sous l'arête, elle est à l'ombre
    // La nuit, deux villages éclairent la nuée par-dessous.
    vec2 d = (vec2(x, e) - (k == 2 ? vec2(.93, -.165) : vec2(.36, -.088))) / vec2(.10, .018); if (k < 4) s = mix(s, vec3(.40, .20, .085), .36 * u_lamps.r * exp(-dot(d, d))); }
  vec3 body = moonlit(mix(m, m * mix(vec3(1.10, 1.02, .94), vec3(1.16, 1.0, .84), u_sky.x), snow * (k == 0 ? u_sky.x : 1.))) * (1. - .16 * u_sky.y);
  if (k == 0) body *= mix(vec3(1), vec3(.90, .98, 1.10), snow * (1. - u_sky.x) * (1. - u_dark)); // la neige proche renvoie le bleu du ciel
  if (cloud < 1.) body = mix(body, mix(vec3(.80, .86, .94), vec3(.90), u_sky.x), snowed(j.a, AT(u_noise, vec2(x * far * .10, e * 3.), 0.).a) * (1. - cloud));
  // Ce que le ciel donne : peu, par beau temps, à la neige, dont les ombres sont franches ; tout, sous un ciel couvert.
  // Au clair de lune, un côté d'argent, l'autre presque noir.
  float open = mix(mix(.70, .46, snow) * mix(1., k == 0 ? .66 : .5, u_dark), mix(.9, k == 0 ? 2.1 : 1.4, snow), .9 * u_sky.x); direct *= mix(1., k == 0 ? .5 : 1.7, u_dark);
  vec3 l = k == 1 ? lamps(k, q) : vec3(0);
  // Au milieu de la nuit, une cordée est déjà partie : cinq lampes frontales sur l'arête.
  float rope = k == 1 ? smoothstep(.5, .85, u_lamps.b * (1. - u_lamps.g)) : 0.;
  if (rope > 0.) for (float i = 0.; i < 5.; i++) { vec2 d = vec2(x - 1.102 - .021 * i - .005 * sin(i * 2.4), 0); d.y = e + .0775 - .258 * (x - d.x - 1.10); float r = length(d); l.b += rope * (.9 * exp(-r * r * 9e5) + .05 * exp(-r * 260.)); }
  s = mix(1. - exp(-1.25 * (body * mix(1., k == 0 ? .80 : .96, snow) * (sun * direct + shade * (open * j.a + (k == 0 ? .5 * dot(j.rgb, ways) * (1. - high) : 0.))) + 1.6 * (l.g + l.b) * vec3(1., .56, .22))), s, cloud);
  // Les chaînes bleuissent en s'éloignant, et leur pied se perd dans la brume.
  if (k == 4) { s = mix(s, mix(air, shade, .45), (1. - cloud) * mix(.38, .80, deep)); s = mix(s, air, mix(.55, .30, cloud) * exp(-abs(e) * 30.)); }
  // Par mauvais temps, la neige proche s'éclaire du ciel, et sa crête s'y perd.
  if (k == 0) s = mix(s, air, max(max(u_sky.y, u_sky.z), .7 * u_sky.w) * mix(.45, .85, smoothstep(-.50, -.15, e)));
  // Le soir, l'air chaud reste en haut : dans les vallées, il bleuit.
  vec3 warm = air; air = mix(air, shade * .85, .75 * low() * (1. - high) * (1. - u_sky.x));
  s = dull(aired(k, s, x, e, (k < 4 ? float[4](0., .015, .05, .15)[k] : .12) + murk(k))); air = warm; return s; }
vec3 below(vec2 p, float e) { return air; }
// La mer de nuages vit : des bancs (u_own) dérivent au pied des reliefs, et montent avec le brouillard. Par grand
// vent, la neige file de la crête et court au ras du sol.
vec4 veil(int k, vec2 p, float e) {
  if (k == 1 || k == 5) return vec4(0);
  float x = u_view[k].x + p.x * u_view[k].y, fk = float(k);
  if (k == 0) { float w = smoothstep(.75, 1.4, u_wind) * (.7 + .3 * u_white) * (1. - u_sky.w); if (w < .01) return vec4(0);
    float over = 0., r = hash12(gl_FragCoord.xy); for (float i = 0.; i < 6.; i++) over += AT(u_p0, spot(0, p - vec2(.020, .005) * (i + r)), u_fine).a / 6.; // au-dessus de la crête, elle se dissipe
    float n = AT(u_noise, vec2(x * .22 - u_time * .035, e * 2.6 - x * .05), 0.).g;
    return vec4(mix(shade, mix(air, sun, .4 * (1. - u_sky.x)), risen(0, e)) * mix(1., .4, u_dark), w * over * over * smoothstep(.40, .70, n) * mix(.85, .16, AT(u_p0, spot(0, p), u_fine).a)); }
  float wave = AT(u_noise, vec2(x * .30 + .3 * fk, .7), 0.).g - .5, tall = float[3](.075, .060, .032)[k - 2], y = (e - float[3](-.165, -.108, -.052)[k - 2] - .02 * u_sky.w) / tall + .5 + 1.6 * wave; if (y < 0. || y > 1.) return vec4(0);
  vec4 o = AT(u_own, vec2(x / (tall * 9.) - u_drift * 1.6 + .37 * fk, y), u_fine); o.rgb *= o.rgb;
  float n = AT(u_noise, vec2(x * .21 - u_drift * .5 + .2 * fk, .13 * fk), 0.).g;
  return vec4(dull(aired(k, cloudy(dot(o.rgb, whence()) * risen(k, e), .9), x, e, .03 * fk + murk(k))), o.a * smoothstep(.42, .62, n + .3 * u_sky.w) * .85); }
`,
};
