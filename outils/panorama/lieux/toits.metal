// Les matières des toits. Les uv sont en mètres : le long, puis la distance depuis le haut, car l'eau et la suie
// descendent. `libre` : l'aléa du bâtiment, 1 s'il est loin, la distance de son plan et l'abscisse d'où on le regarde.
constant uint ZINC = 0, ARDOISE = 1, PIERRE = 2, ENDUIT = 3, BRIQUE = 4, TERRE = 5, VITRE = 6, FER = 7, BOIS = 8, VOLET = 9, FEUILLE = 10, SOL = 11, CIMENT = 12, GLACE = 13, MITOYEN = 14, INOX = 15, GLOBE = 16, AUTO = 17, NEIGE = 18, MUET = 32;

inline float bosse(float3 q) { return bruit(q * 1.1) + .35 * bruit(q * 3.7); }
inline float crepi(float3 q) { return bruit(q) + .5 * bruit(q * 2.3); }

// Une couleur sale : `n` de 0 (propre) à 1.
inline float3 sali(float3 c, float n) { return c * mix(float3(1), float3(.52, .50, .48), saturate(n)); }

// Une feuille par 65 cm de `uv.x`, au numéro à elle ; `uv.y` part de l'agrafe qui la tient, négatif sur le tasseau d'un pan presque plat.
void zinc(thread Surface &s) {
  float2 q = float2(s.uv.x, abs(s.uv.y)); float a = s.libre.x, feuille = floor(q.x / .65), f = fract(q.x / .65) * .65, h = h21(float2(feuille, floor(a * 97.))), v = .5, bord = min(f, .65 - f);
  float clair = .225 * (1. + .08 * (h - .5) + .14 * (a - .5));
  bool raide = s.n.y < .55 && s.uv.y >= 0., neuve = h > .955;
  if (s.vue) {
    // La patine : des nappes blanchies d'une feuille à l'autre, un voile blanc qui coule sous l'agrafe, la crasse contre les tasseaux.
    float nappe = fbm(s.p * float3(.75, .75, .45) + a * 31., 4), coule = bruit(float3(q.x * 8., q.y * .40, h * 57.)) * .6 + bruit(float3(q.x * 21., q.y * 1.1, h * 9.)) * .4;
    v = smoothstep(-.40, .45, nappe + .30 * coule + .22 * (h - .5)); clair *= mix(.84, 1.20, v) * (1. + .10 * coule);
    if (neuve) clair = .275 * (1. + .05 * coule);
    if (s.libre.y < .5) { clair *= 1. + .26 * exp(-q.y * 2.6) * smoothstep(-.05, .55, coule + .4 * nappe); clair *= mix(.80, 1., smoothstep(.02, .075, bord)) * mix(.82, 1., smoothstep(.0, .018, q.y)); RELIEF(s, bosse, s.p * 1.9 + h * 9., .02, .016); }
  }
  if (s.libre.y > .5) clair *= mix(.66, 1., smoothstep(.02, .07, bord));
  // Au loin, les pans raides sont plus bleus que les pans presque plats : la page y lit où la neige tient.
  float3 plat = mix(float3(.935, .995, 1.07), float3(.985, 1., 1.03), v), pan = s.libre.y < .5 ? float3(.915, .99, 1.10) : float3(.87, .985, 1.18);
  s.teinte = clair * (raide ? pan : plat); s.reflet = neuve ? .22 : .10; s.rugueux = .30; }

void ardoise(thread Surface &s) {
  float2 q = s.uv / float2(.21, .115); float r = floor(q.y); q.x += .5 * fmod(r, 2.) + .08 * h11(r); float2 c = floor(q), f = fract(q); float a = s.libre.x, h = h31(float3(c, floor(a * 53.)));
  float clair = .105 * (1. + .34 * (h - .5)); float3 ton = mix(float3(.90, .97, 1.12), float3(1.04, 1., .98), h21(c + 7.) * .7 + .15);
  if (h > .994) clair *= 1.35; // une ardoise remplacée
  if (s.vue) { float n = fbm(float3(s.uv * float2(.5, .28), a * 23.), 4), coule = bruit(float3(s.uv.x * 6., s.uv.y * .4, a * 41.)); clair *= 1. + .45 * n + .20 * coule; if (s.libre.y < .5) clair *= mix(.62, 1., smoothstep(.0, .12, 1. - f.y) * smoothstep(0., .05, min(f.x, 1. - f.x))); else clair *= .88;
    ton = mix(ton, float3(1.02, 1.04, .90), smoothstep(.15, .5, n) * .5); } // un peu de lichen
  s.teinte = clair * ton; s.reflet = .06; s.rugueux = .25; }

// La pierre de taille, blonde, à joints fins.
void pierre(thread Surface &s) {
  float2 q = s.uv; float a = s.libre.x, r = floor(q.y / .38); float2 c = float2(floor(q.x / .92 + .5 * fmod(r, 2.) + .2 * h11(r + a * 9.)), r); float h = h31(float3(c, floor(a * 71.)));
  float3 t = mix(float3(.45, .385, .285), float3(.40, .365, .30), a * .8) * (1. + .13 * (h - .5));
  if (s.vue) { float y = fract(q.y / .38) * .38, n = fbm(float3(q * float2(.7, .5), a * 19.), 4), coule = bruit(float3(q.x * 5., q.y * .22, a * 83.));
    if (s.libre.y < .5) t *= mix(.78, 1., smoothstep(0., .02, min(y, .38 - y)));
    t = sali(t, .26 + .8 * n + .5 * coule * smoothstep(3.5, 0., q.y) + .45 * exp(-q.y * 1.6)); }
  s.teinte = t; }

// Le plâtre, crème ou ocre selon l'immeuble ; le ciment, gris ; et le mur mitoyen, qui a une histoire.
void enduit(thread Surface &s) {
  float2 q = s.uv; float a = s.libre.x; bool ciment = s.matiere == CIMENT;
  float3 t = ciment ? mix(float3(.255, .262, .262), float3(.31, .305, .29), fract(a * 5.1)) : mix(float3(.40, .345, .262), float3(.345, .272, .185), fract(a * 7.3)); t *= .88 + .24 * fract(a * 3.7);
  if (s.vue) { float n = fbm(float3(q * .8, a * 29.), 5), g = fbm(float3(q * 3.1, a * 11.), 3), coule = bruit(float3(q.x * 4.5, q.y * .25, a * 61.)) + .5 * bruit(float3(q.x * 13., q.y * .6, a * 17.));
    t *= 1. + .20 * n + .10 * g;
    if (s.matiere == MITOYEN) {
      // Une grande reprise de ciment au contour net, le plâtre parti au-dessous, le fantôme d'un escalier et d'un étage.
      float2 o = float2(mix(1.2, 4., h11(a * 31.)), mix(1.6, 3.4, h11(a * 47.))), d = abs(q - o + .16 * float2(bruit(float3(q.yx * 1.3, a)), bruit(float3(q * 1.1, a + 4.)))) - float2(1.15, .85);
      float reprise = smoothstep(.02, -.02, max(d.x, d.y)), nu = smoothstep(.16, .20, n + .22 * g - .10 * smoothstep(3., 0., q.y)) * step(.35, fract(a * 11.));
      t = mix(t, mix(float3(.30, .235, .165), float3(.25, .15, .10), step(.55, fract(q.y / .075)) * .5), nu * .55); t = mix(t, float3(.315, .315, .305) * (1. + .10 * g), reprise * .85);
      float y = q.y + a * 2.6, etage = abs(fract(y / 2.95) - .5) * 2.95; t *= 1. - .13 * smoothstep(.09, .06, etage) * step(1.4, q.y) * smoothstep(-.3, .1, g + n);
      float marche = q.y - .75 * floor(q.x / .27) * .27 - mix(1., 3., fract(a * 19.)); t *= 1. - .12 * smoothstep(.05, .02, abs(marche)) * step(1.8, q.x) * step(q.x, 4.6); }
    else { float2 c = floor(q * float2(.45, .6) + a * 13.); float reprise = step(.88, h21(c)) * step(.2, fract(q.x * .45 + a * 13.)) * step(.3, fract(q.y * .6 + a * 13.) + .12 * n); t = mix(t, ciment ? float3(.36, .35, .33) : float3(.44, .41, .35), reprise * .5); }
    // La suie et l'eau descendent du couronnement.
    t = sali(t, .10 + .55 * smoothstep(-.1, .9, coule + .5 * n) * (.35 + .65 * exp(-q.y * .7)) + .60 * exp(-q.y * 2.6) * (.7 + coule));
    if (s.libre.y < .5) RELIEF(s, crepi, s.p * 26., .004, .0045); }
  s.teinte = t; }

void brique(thread Surface &s) {
  float2 q = s.uv / float2(.22, .055); float r = floor(q.y); q.x += .5 * fmod(r, 2.); float2 c = floor(q), f = fract(q); float a = s.libre.x, h = h31(float3(c, floor(a * 37.)));
  float3 t = mix(float3(.25, .125, .08), float3(.36, .205, .13), h); if (h > .93) t *= .55;
  if (s.vue) { float n = fbm(float3(s.uv * .9, a * 13.), 4), coule = bruit(float3(s.uv.x * 5., s.uv.y * .3, a * 61.)); if (s.libre.y < .5) t = mix(float3(.33, .30, .26), t, smoothstep(.0, .16, min(f.y, 1. - f.y)) * smoothstep(0., .035, min(f.x, 1. - f.x))); else t = mix(t, float3(.33, .27, .22), .2);
    t = mix(t, float3(.36, .32, .26), .75 * smoothstep(.22, .27, n + .12 * bruit(s.p * 6.))); // des restes d'enduit
    t = sali(t, .12 + .6 * n + .45 * coule * exp(-s.uv.y * .6) + .7 * exp(-s.uv.y * 2.2)); }
  s.teinte = t; }

void terre(thread Surface &s) { float a = s.libre.x, y = s.uv.y; float3 t = mix(float3(.27, .13, .078), float3(.35, .215, .14), fract(a * 5.7)); t = mix(t, float3(.23, .20, .165), step(.66, fract(a * 9.1)) * .85);
  if (s.vue) { float n = bruit(float3(s.uv.x * 5., y * 3., a * 41.)); t *= 1. + .22 * n; t = sali(t, .10 + .85 * smoothstep(.22, .55, y + .10 * n) + .4 * fract(a * 13.)); } s.teinte = t; }

// Le vitrage d'un atelier : une seule pièce derrière, noire de jour, et le ciel qui s'y couche en biais.
void verriere(thread Surface &s, float2 q, float2 fuite) {
  float2 g = float2(q.x * 9., q.y * 4.), f = fract(g); float v = h21(floor(g) + 3.), store = step(.665, q.x) * step(.52 + .012 * sin(q.x * 40.), q.y), blanc = step(.90, v) * (1. - store);
  float ciel = smoothstep(.15, 1.15, q.y * .75 + q.x * .45 + .22 * (v - .5) + .10 * bruit(float3(q * float2(3., 5.), 2.))), sale = smoothstep(.22, 0., f.y) * (.5 + .5 * bruit(float3(q.x * 90., q.y * 6., 1.)));
  float3 t = mix(float3(.028, .032, .036), float3(.30, .355, .41), ciel * .85); t = mix(t, float3(.40, .385, .33) * (.86 + .14 * sin(q.x * 260.)), store * .8); t = mix(t, float3(.36, .375, .37), blanc * .85); t = mix(t, float3(.17, .165, .15), .6 * sale);
  s.reflet = .12; s.rugueux = .02;
  // Le soir : une lampe basse, un chevalet, le store qui dore.
  float2 p = q + float2(fuite.x * .2, fuite.y * 1.2); float l = length((p - float2(.62, .10)) * float2(2.3, 1.5)), feu = .020 + .46 * exp(-l * l * 2.9) + .06 * exp(-8. * abs(p.x - .16));
  feu *= mix(1., .35, smoothstep(.02, 0., abs(p.x - .43) - .03 * step(p.y, .55)) * step(p.y, .62));
  s.feu[2] = feu * mix(.86 + .28 * v, .75, max(blanc, .6 * store)); s.teinte = t; }

// Une fenêtre est une pièce : on y voit de biais un plafond, un mur, une lampe, derrière un voilage ou un store.
void vitre(thread Surface &s) {
  float id = floor(s.uv.x / 4.), etat = floor(s.uv.x) - id * 4.; float2 q = float2(fract(s.uv.x), s.uv.y); float a = h11(id * 1.7 + 3.), b = h11(id * 2.3 + 11.), c = h11(id * 3.1 + 29.), e = h11(id * 5.3 + 47.);
  float3 d = float3((s.p.x - s.libre.w) / s.libre.z, s.p.y / s.p.z, 1), u = normalize(cross(s.n, float3(0, 1, 0))); float entre = max(.12, -dot(d, s.n)); float2 fuite = float2(dot(d, u) / 1.06, d.y / 2.) / entre;
  if (etat > 2.5) { verriere(s, q, fuite); return; }
  float2 fond = q + fuite * 2.6, rideau = q + fuite * .12;
  // Voilage, rideaux tirés sur les côtés, ou store à mi-hauteur.
  float plis = .5 + .5 * sin(rideau.x * mix(38., 60., b) + 3. * a), tissu = a < .42 ? smoothstep(.30, .22, min(rideau.x, 1. - rideau.x) + .05 * sin(rideau.y * 5. + a * 9.) * b) : a < .62 ? .62 : a < .76 ? step(mix(.35, .7, b), rideau.y) : 0.;
  float cadre = 0.; if (s.libre.y > .5) { float x = abs(q.x - .5); cadre = max(max(step(.44, x), step(x, .035)), step(.46, abs(q.y - .5))); }
  float3 chaud = mix(float3(.32, .245, .155), float3(.32, .275, .205), b); if (c > .68) chaud = float3(.23, .285, .30); if (c > .90) chaud = float3(.10, .17, .34); // l'abat-jour, la cuisine, ou un écran
  float3 noir = mix(float3(.045, .047, .05), chaud * .35, .5), toile = mix(float3(.40, .38, .34), float3(.36, .33, .30), b) * (.8 + .2 * plis);
  float miroir = .10 + .55 * pow(1. - saturate(entre / length(d)), 3.) + .10 * c;
  s.teinte = mix(mix(noir, toile, tissu), float3(.36, .42, .48), miroir * .8); s.reflet = .12; s.rugueux = .03;
  if (etat > .5) {
    // La lampe : quelque part au fond, un halo sur le mur et le plafond, jamais une surface égale.
    float2 lampe = float2(mix(.0, 1., b), mix(.25, 1.15, e)); float l = length((fond - lampe) * float2(1., 1.6)); float piece = .16 + .95 * exp(-l * l * 3.2) + .25 * smoothstep(1.0, 1.6, fond.y);
    piece *= 1. - .55 * step(fond.y, mix(-.2, .28, c)); // un meuble, dans le bas
    float force = mix(.16, .85, pow(e, 1.4)) * (c > .90 ? .7 : c > .68 ? 1.2 : 1.) * (s.libre.y > .5 ? 1.9 : 1.); float f = force * mix(piece, (.34 + .35 * exp(-l * l * 1.2)) * (.72 + .28 * plis), tissu * (a > .62 ? .9 : .75));
    s.feu[etat < 1.5 ? 1 : 2] = f * (1. - cadre); s.teinte = mix(s.teinte, chaud, .8); }
  if (cadre > .5) { s.teinte = float3(.46, .45, .42); s.reflet = 0.; } }

void matiere(thread Surface &s) {
  float a = s.libre.x; uint m = s.matiere;
  if (m >= MUET) { s.teinte = 0; s.n = float3(0, -1, -.6); return; } // dans la bande de neige, ce qui n'est pas de la neige ne reçoit rien
  if (m == ZINC) zinc(s); else if (m == ARDOISE) ardoise(s); else if (m == PIERRE) pierre(s); else if (m == ENDUIT || m == MITOYEN || m == CIMENT) enduit(s); else if (m == BRIQUE) brique(s); else if (m == TERRE) terre(s); else if (m == VITRE) vitre(s);
  else if (m == FER) { s.teinte = float3(.045, .047, .05); if (s.vue) s.teinte *= 1. + .5 * bruit(s.p * 7.); }
  else if (m == INOX) { s.teinte = .42; s.reflet = .45; s.rugueux = .12; }
  else if (m == BOIS) s.teinte = mix(float3(.52, .50, .46), float3(.40, .39, .37), a);
  else if (m == VOLET) s.teinte = mix(float3(.46, .45, .42), float3(.345, .345, .32), step(.6, a)) * (s.libre.y < .5 ? mix(.55, 1., smoothstep(.1, .5, fract(s.uv.y / .055))) : .85);
  else if (m == FEUILLE) { s.teinte = mix(float3(.075, .11, .035), float3(.13, .155, .05), h31(floor(s.o * 9.))); s.translucide = .35; }
  else if (m == GLACE) { float ciel = smoothstep(1.1, -.1, s.uv.y + .5 * s.uv.x); s.feu[1] = .20 * (.4 + s.uv.y) * (1. - .4 * s.uv.x); s.teinte = mix(float3(.035, .04, .045), float3(.30, .35, .40), ciel * .9); s.reflet = .12; s.rugueux = .02; }
  else if (m == AUTO) { s.teinte = a < .3 ? float3(.48) : a < .55 ? float3(.24, .245, .25) : a < .85 ? float3(.045, .05, .06) : a < .95 ? float3(.05, .085, .17) : float3(.28, .05, .04); if (s.o.y > .97 && s.o.y < 1.42) s.teinte = .035; s.reflet = .1; s.rugueux = .05; }
  else if (m == GLOBE) { s.teinte = .5; s.feu[0] = .9; }
  else if (m == NEIGE) s.teinte = 0; // seule compte la lumière qu'elle reçoit, sans rebond
  else s.teinte = float3(.15, .15, .155); } // le sol des rues
