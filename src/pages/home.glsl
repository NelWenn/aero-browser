#version 300 es
// Le paysage de la page Nouvel onglet : met en couleur cinq plans peints d'avance (`outils/panorama`),
// et calcule ce qui bouge : le ciel, l'eau, l'écume, les nuages, le vent, la brume.
precision highp float; precision highp int; precision highp sampler2D;
#define sat(x) clamp(x, 0.0, 1.0)
// Longueur du voyage et horizon en hauteurs de page, premier plan, focale, hauteur du regard.
const float D = 5.2, Y0 = 0.55, Z0 = 6.0, F = 1.15, EYE = 1.9;
float hash12(vec2 p) { vec3 q = fract(vec3(p.xyx) * .1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
vec3 toSrgb(vec3 c) { c = sat(c); return mix(12.92 * c, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, step(0.0031308, c)); }
out vec4 o;
uniform vec2 u_res;
uniform sampler2D u_p0, u_p1, u_p2, u_p3, u_p4, u_noise, u_clouds, u_tones;
uniform vec2 u_view[6]; // pour chaque plan et l'astre : abscisse au centre, largeur vue
uniform vec4 u_box[5]; // cadre de chaque plan
uniform float u_fine; // finesse de lecture des plans quand la caméra recule
#define AT(s, q, n) textureLod(s, q, n)
uniform float u_rise; // la caméra prend de la hauteur : le sol descend d'autant plus qu'il est proche
uniform float u_large, u_hz, u_zoom, u_time, u_night, u_mist, u_blur, u_back, u_wind; uniform vec4 u_low, u_high, u_corner; uniform vec2 u_foot; // voiles sous les textes : couleur et force, puis leur place
vec3 tone(float r, float u) { return textureLod(u_tones, vec2(u, (r + .5) / 64.), 0.).rgb; }
#define SUN 40.
#define SHADE 42.
#define AIR 44.
#define SEA 46.
#define SHOAL 48.
#define GROUND 50.
#define GLOW 54.
#define DISC 56.
#define FOAM 58.
#define MATTER 52.
float climb(float e) { return 31. * pow(sat(e / .62), .62); }
vec3 sky(float e, float u) { return textureLod(u_tones, vec2(u, (climb(e) + .5) / 64.), 0.).rgb; }
vec2 orb; float u;
// Le ciel et la lueur de l'astre, pour l'œil comme pour le reflet.
vec3 heaven(float e, vec2 a) {
  vec3 c = sky(e, mix(mix(u, u * u * (3. - 2. * u), u_back), .45, .75 * u_back * smoothstep(.08, .5, e))); a.y = e; // de loin, les ciels se fondent plus largement
  float dawn = length((a - vec2(.34, .10)) * vec2(1, 1.15)), dusk = length((a - vec2(D * .45 + .20, -.02)) * vec2(.55, 1.5));
  c = mix(c, tone(GLOW, u), .95 * (.6 * exp(-9. * dawn) + .4 * exp(-3.2 * dawn)) * mix(1., .75, u_night));
  return mix(c, tone(GLOW, 1.), mix(.62, .26, u_night) * exp(-2.6 * dusk)); }
vec4 layer(sampler2D s, int k, vec2 p, float blur) {
  vec4 b = u_box[k]; vec2 q = (vec2(u_view[k].x + p.x * u_view[k].y, p.y) - b.xy) / b.zw;
  if (q.y > .998) return vec4(0); q.y = max(q.y, .002);
  if (blur < .0004) return AT(s, q, u_fine);
  vec4 c = vec4(0); float n = hash12(gl_FragCoord.xy) - .5; for (int i = 0; i < 6; i++) c += AT(s, q + vec2(blur * (float(i) + n - 2.5) / 6. / b.z, 0), u_fine); return c / 6.; }
// La mer : une houle en trois longueurs, qui renvoie le ciel et les caps ; x : sa pente, pour l'écume.
vec3 sea(vec2 p) {
  float e = Y0 - p.y, z = EYE * F / max(e, .002), xw = (u_view[0].x * Z0 + p.x * u_view[0].y * z) / F;
  vec2 q = vec2(xw * .047, z * .41) / 8.; float n = log2(57. / (e * e * u_res.y) + 1e-6);
  float v = 1.7 * (AT(u_noise, q + u_time * vec2(.0016, .0050), n).r + .62 * AT(u_noise, q * 2.7 + u_time * vec2(-.004, .011), n + 1.4).r + .40 * AT(u_noise, q * 7.1 + u_time * vec2(.006, .024), n + 2.8).r - 1.01);
  float m = max(.004, e * .9 + (.05 + .22 * e) * v);
  vec3 r = heaven(m, orb + vec2(.02 * v, 0)), air = tone(AIR, u);
  float cape = AT(u_p4, (vec2(u_view[4].x + (p.x + .02 * v) * u_view[4].y, Y0 + m) - u_box[4].xy) / u_box[4].zw, u_fine + 3.5).a, ridge = AT(u_p3, (vec2(u_view[3].x + (p.x + .02 * v) * u_view[3].y, Y0 + m) - u_box[3].xy) / u_box[3].zw, u_fine + 3.5).a;
  r = mix(mix(r, mix(air, tone(SHADE, u), .25), cape * .7 * exp(-9. * e)), mix(air, tone(SHADE, u), .5), ridge * .8 * exp(-5. * e));
  vec3 c = mix(tone(SEA, u), r, mix(.95, .42, sat(e * 2.1)));
  float x = (orb.x - .34) / (.022 + .20 * e), l = exp(-x * x) * smoothstep(.02 + 1.1 * e, .42 + 1.1 * e, v + .22) * (.95 - 1.1 * e);
  return mix(mix(c, tone(DISC, 0.), sat(l)), heaven(.002, orb), exp(-e * 90.) * .75); }
void main() {
  vec2 p = gl_FragCoord.xy / u_res; float ys = p.y; p.x = (p.x - .5) * u_large; p.y = Y0 + (p.y - u_hz) * u_zoom;
  u = sat((u_view[0].x + p.x * u_view[0].y * mix(.4, 1., u_back)) / D);
  float e = p.y - Y0; orb = vec2(u_view[5].x + p.x * u_view[5].y, e);
  vec3 sun = tone(SUN, u), shade = tone(SHADE, u), air = tone(AIR, u), c = vec3(0); float left = 1.;

  for (int k = 0; k < 5 && left > .01; k++) {
    vec4 b = u_box[k]; float lift = u_rise * float[5](1., .46, .24, .14, .07)[k], ground = p.y + lift; if (ground > b.y + b.w) continue;
    vec2 where = vec2(p.x, ground); vec4 t = k == 0 ? layer(u_p0, 0, where, u_blur) : k == 1 ? layer(u_p1, 1, where, u_blur * .46) : k == 2 ? layer(u_p2, 2, where, 0.) : k == 3 ? layer(u_p3, 3, where, 0.) : layer(u_p4, 4, where, 0.);
    if (t.a < .004) continue; float fk = float(k), x = u_view[k].x + p.x * u_view[k].y, z = k == 0 ? Z0 : Z0 / .46;
    float l = t.r * t.r, dry = smoothstep(.13, .20, t.b);
    if (k < 2) { // le vent : des voiles de sable, des vagues dans l'herbe
      float depth = 1. / max(.05, Y0 + .10 - ground); vec2 q = vec2(x * z * .045 - u_time * .045, depth * .10 + x * .06);
      float v = AT(u_noise, q * vec2(1, 2.4), 1.).a + .6 * AT(u_noise, q * vec2(2.3, 5.1) - vec2(u_time * .06, 0), 1.5).r - .8, grass = smoothstep(.40, .46, t.b) * smoothstep(.76, .68, t.b);
      l *= 1. + u_wind * dry * v * mix(.55, 1.5, grass); t.g *= 1. + u_wind * grass * v * .5; }
    vec3 m = tone(MATTER, t.b); m = mix(m, dot(m, vec3(.3, .6, .1)) * vec3(.62, .80, 1.18), .6 * u_night); // la lune éteint les couleurs
    vec3 s = 1. - exp(-1.25 * m * (sun * l + shade * t.g));
    if (t.b < .138) { // la rive : la vague monte, laisse sa dentelle, se retire
      float h = t.g * .42 - .30; vec2 w = vec2(x * z, EYE * F * F / max(Y0 - ground, .002)) / F;
      float fold = AT(u_noise, w * vec2(.045, .08), 1.).g - .5, front = .030 + .022 * sin(u_time * .55 + 8. * fold) + .05 * fold, d = front - h;
      vec2 lace = AT(u_noise, w * .42 + .03 * fold + vec2(u_time * .005, 0), log2(410. / ((Y0 - ground) * (Y0 - ground) * u_res.y) + 1e-6) - .7).ba; float mesh = lace.x + .5 * (lace.y - .5);
      float foam = smoothstep(-.001, .002, d) * exp(-max(d, 0.) * 22.) * smoothstep(.30, .04, mesh - .34 * exp(-max(d, 0.) * 130.));
      for (int i = 0; i < 2; i++) { float f = fract(u_time * .05 + float(i) * .5 + .4 * fold), y = mix(-.27, .01, f) - h; foam = max(foam, smoothstep(-.002, .004, y) * exp(-max(y, 0.) * 17.) * smoothstep(.08, .45, f) * smoothstep(1., .75, f) * smoothstep(.32, .05, mesh - .30 * exp(-max(y, 0.) * 60.))); }
      s = mix(s * mix(.82, 1., smoothstep(front - .004, .10, h)), mix(tone(SHOAL, u), sea(p), smoothstep(-.02, -.28, h)), smoothstep(-.002, .02, d) * mix(.30, 1., smoothstep(.0, -.12, h)));
      s = mix(s, tone(FOAM, u), foam * mix(.94, mix(.42, .26, u_night), smoothstep(u_foot.x, u_foot.y, ys) * (1. - u_back))); } // plus discrète sous les textes
    float haze = k == 0 ? 0. : k == 1 ? .14 : k == 2 ? .40 : k == 3 ? .58 : .74;
    float fog = k == 0 ? 0. : smoothstep(k == 1 ? .02 : .06, k == 1 ? -.26 : k == 2 ? -.15 : -.07, e + .05 * (AT(u_noise, vec2(x * .16 + fk * .31 - u_time * .004, e * .5 + fk * .2), 0.).g - .5));
    s = mix(s, air, sat(max(haze, fog * .92) + u_mist * (.10 + .12 * fk)));
    c += left * t.a * s; left *= 1. - t.a; }

  if (left > .01) {
    vec3 f;
    if (e > 0.) {
      f = heaven(e, orb);
      // Le soleil fond dans la brume : pas de bord, un cœur blanc que l'horizon éteint. La lune, elle, est nette.
      vec2 d = orb - vec2(.34, .10); float r = length(d);
      f = mix(f, tone(DISC, 0.), mix(sat(smoothstep(.036, .006, r) * mix(.45, 1., smoothstep(-.05, .04, d.y)) + .70 * exp(-r * 15.)), sat(smoothstep(.0245, .0215, r) + .30 * exp(-r * 30.)), u_night));
      vec4 n = AT(u_clouds, vec2(orb.x * .30 + u_time * .0011, (e - .035) / .50), u_fine);
      float a = n.r * smoothstep(.03, .10, e) * smoothstep(.44, .28, e) * (1. - .85 * u_night * smoothstep(.030, .018, r)); // les nuages passent derrière la lune
      f = mix(f, mix(mix(f, shade, .22), tone(GLOW, u), sat(.18 + 1.1 * n.g)), a * .85);
    } else { float land = smoothstep(.50, .66, u); f = land < 1. ? sea(p) : air; f = mix(f, mix(heaven(0., orb), air, smoothstep(0., -.06, e)), land); }
    c += left * f; }
  // Caméra reculée : le sol se prolonge sous les dossiers, le ciel s'assombrit sous la barre.
  if (u_back > 0.) c = mix(c, tone(GROUND, smoothstep(-.12, 1.12, (u_view[0].x + p.x * u_view[0].y) / D)), smoothstep(mix(.02, .30, u_back), mix(-.02, .04, u_back), p.y)) * mix(1., .4, u_back * smoothstep(.72, 1., ys)); // il se retire avec elle
  vec3 g = toSrgb(c); vec2 q = vec2((gl_FragCoord.x / u_res.x) * u_large, ys);
  g = mix(g, u_low.rgb, u_low.a * smoothstep(u_foot.x, u_foot.y, ys));
  g = mix(g, u_high.rgb, u_high.a * smoothstep(.55, .0, length(max(abs(q - u_corner.xy) - u_corner.zw, 0.))));
  // Tramage : aucune bande dans les dégradés.
  o = vec4(g + (fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(.06711056, .00583715)))) - .5) / 255., 1);
}
