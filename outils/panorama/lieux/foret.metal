// Les matières de la forêt (`Foret.swift` les numérote).
// Trois plantes changent avec la saison : elles portent ici une teinte de convention, assez vive pour que la page
// (`lands/forest.js`) la reconnaisse jusque dans un point mêlé et la remplace. Les autres verts tirent sur le bleu.
constant float3 FOUGERE = float3(.10, .26, .02), PAILLE = float3(.26, .26, .02), BRUYERE = float3(.20, .04, .20);

// Les reliefs, en mètres.
inline float ecorce(float3 p) {
  float3 q = p * float3(13., 2.7, 13.); q += .75 * float3(bruit(q * .55), bruit(q * .5 + 9.), bruit(q * .55 + 17.)); q.xz += .22 * float2(bruit(q * float3(2., 5., 2.)), bruit(q * float3(2., 5., 2.) + 5.));
  return .015 * smoothstep(.0, .40, cellules(q).y) + .004 * smoothstep(.0, .22, cellules(q * float3(1.9, 4.2, 1.9) + 3.).y) + .002 * bruit(p * float3(60., 110., 60.)); }
inline float ecaille(float3 p) { return .0035 * smoothstep(.0, .25, fbm(p * float3(16., 9., 16.), 3)) + .0012 * bruit(p * 70.); }
inline float peau(float3 p) { float3 q = p * float3(4.6, 5.6, 4.6); q += .55 * float3(bruit(q * .6), bruit(q * .6 + 5.), bruit(q * .6 + 11.)) + .12 * bruit(q * 3.); return .012 * smoothstep(.0, .13, cellules(q).y); }
inline float pierre(float3 p) { return .030 * fbm(p * 5., 3) + .005 * bruit(p * 30.); }
inline float poudre(float3 p) { return .016 * fbm(p * float3(2.6, 1., 2.6), 3) + .0007 * bruit(p * 24.); }
inline float humus(float3 p) { return .020 * fbm(p * 11., 3) + .006 * bruit(p * 60.); }

void matiere(thread Surface &s) {
  float al = s.libre.x; float3 g = s.p + al * 57.;
  switch (s.matiere) {
  case 0: { // Le sol : sable blond, tapis d'aiguilles brun-roux, mousse par places.
    bool pres = s.p.z < 9.6; float n = fbm(s.p * float3(1.3, 0., 1.3), 4), fin = bruit(s.p * 21.), m = fbm(s.p * float3(7., 0., 7.), 3);
    float nu = smoothstep(.30, .62, s.uv.x + .24 * n + .12 * fin + .30 * m); // une lisière effrangée
    float3 blond = float3(.55, .432, .285) * (1. + .10 * bruit(s.p * float3(5., 0., 5.)) + .04 * fin);
    blond = mix(blond, float3(.37, .262, .160), pres ? .55 * smoothstep(.25, 1., s.uv.y + .5 * m) : .18 * smoothstep(-.1, .5, n)); // les creux gardent les aiguilles brisées
    float3 roux = mix(float3(.190, .108, .060), float3(.330, .212, .120), saturate(.5 + .9 * fbm(s.p * float3(4., 0., 4.), 3) + .25 * fin));
    float verte = smoothstep(.52, .78, s.uv.y + .25 * n) * smoothstep(9.6, 13., s.p.z); roux = mix(roux, float3(.086, .098, .062), .75 * verte);
    if (s.p.z > 33.) roux = mix(float3(.215, .135, .078), float3(.105, .115, .055), smoothstep(-.12, .16, fbm(s.p * float3(.11, 0., .07), 3))); // au loin, litière rousse et fougères
    s.teinte = mix(roux, blond, nu);
    if (s.vue && s.p.z < 34.) { if (nu > .5) RELIEF(s, poudre, s.p, .012, 1.) else RELIEF(s, humus, s.p, .008, 1.) }
    break; }
  case 1: { // Le pin : plaques gris-brun et crevasses en bas, peau saumon en haut.
    float haut = smoothstep(-1.6, 1.4, s.o.y - s.libre.y + 1.6 * bruit(g * float3(2.2, .5, 2.2)));
    float n = fbm(g * float3(7., 3., 7.), 3), fond = 1.;
    if (s.vue && s.t < 34.) { float r = ecorce(g); fond = smoothstep(.001, .013, r); if (haut < .5) RELIEF(s, ecorce, g, .0035, 1.) else RELIEF(s, ecaille, g, .003, 1.) }
    float3 bas = mix(float3(.045, .032, .026), mix(float3(.165, .118, .088), float3(.255, .200, .160), saturate(.5 + n)), fond), cuivre = mix(float3(.30, .135, .062), float3(.47, .235, .120), saturate(.5 + 1.2 * n));
    s.teinte = mix(bas, cuivre, haut); if (s.libre.y < .01) s.teinte = float3(.13, .10, .08) * (1. + .4 * n);
    break; }
  case 2: { // Aiguilles : bleu-vert, plus claires au bout.
    float3 c = mix(float3(.040, .066, .050), float3(.074, .112, .078), saturate(.25 + .55 * s.uv.x + .35 * bruit(g * 1.3))); s.teinte = c * (.86 + .3 * al); s.translucide = .30; break; }
  case 3: { // Bouleau : papier blanc, tirets noirs, pied crevassé ; les rameaux sont brun violacé.
    float r = length(s.o.xz), n = fbm(g * float3(5., 2., 5.), 3), tiret = smoothstep(.34, .46, bruit(g * float3(7., 46., 7.)) * .8 + .35 * bruit(g * float3(3., 5., 3.)));
    float pied = smoothstep(1.5, .3, s.o.y + 1.1 * bruit(g * float3(9., 2.4, 9.))), oeil = smoothstep(.40, .52, bruit(g * float3(5., 6., 5.) + 31.));
    float3 blanc = mix(float3(.74, .715, .60), float3(.56, .51, .42), saturate(.5 + n)); s.teinte = mix(blanc, float3(.055, .048, .044), max(max(tiret * .85, oeil * .9), pied * (.72 + .28 * n)));
    if (s.uv.y < 4.2 && s.uv.y >= 0. && abs(s.no.y) > .30 && r > .10) s.teinte = mix(s.teinte, float3(.12, .085, .075), .75);
    if (s.libre.w > .5) s.teinte = float3(.11, .075, .066);
    break; }
  case 4: s.teinte = PAILLE * (.72 + .30 * bruit(g * 2.) + .25 * al); s.translucide = .62; break; // feuilles de bouleau
  case 5: { // Grès : gris clair, ocre et rosé à l'abri, noirci sous les coulures, taché de lichens ; mousse par plaques.
    float n = fbm(g * .8, 4), m = fbm(g * 3.1 + 7., 3), haut = s.n.y, face = smoothstep(.55, .05, haut), l = 1.;
    float3 c = mix(float3(.255, .228, .192), float3(.450, .400, .328), saturate(.52 + 1.25 * n));
    c = mix(c, float3(.300, .292, .275), .55 * smoothstep(.1, .7, haut + .5 * n)); // la patine grise du dessus
    c = mix(c, mix(float3(.500, .335, .205), float3(.520, .400, .320), al), .60 * smoothstep(.10, -.30, haut + .5 * fbm(g * float3(.9, .5, .9) + 21., 3))); // la face abritée, restée fraîche
    float peaux = smoothstep(.02, .26, fbm(g * .45 + 3., 2) + .20 * haut + .35 * (al - .5)) * (s.p.z < 9. ? .5 : 1.);
    if (s.vue) { if (s.t < 34. && peaux > .05) { float r = peau(g); l = mix(1., smoothstep(.0, .010, r), .45 * peaux); RELIEF(s, peau, g, .006, 1.1 * peaux) } float rude = mix(.25, 1.1, smoothstep(-.25, .35, fbm(g * .6 + 9., 2))); RELIEF(s, pierre, g, .006, rude) }
    float coule = smoothstep(.02, .30, fbm(g * float3(3.2, .20, 3.2), 3) + .10 * (al - .5)) * face * smoothstep(-.55, -.1, haut);
    c = mix(c, float3(.088, .082, .076), .66 * coule);
    float3 t = cellules(g * 6.5 + .3 * m); float lichen = smoothstep(.30, .16, t.x + .3 * bruit(g * 26.)) * step(.70, t.z) * smoothstep(-.1, .15, m + .2 * haut); c = mix(c, mix(float3(.50, .52, .41), float3(.45, .33, .13), step(.955, t.z)), .75 * lichen);
    c *= mix(.50, 1., l) * mix(.82, 1.12, al);
    float mousse = smoothstep(.74, .96, haut + .95 * fbm(g * 1.1 + 13., 4) + .30 * m - .32 * al + .10 * bruit(g * 14.)); s.teinte = mix(c, float3(.066, .078, .034) * (1. + .7 * m + .5 * bruit(g * 9.)), .88 * mousse);
    break; }
  case 6: { // Une fronde sur douze est déjà sèche.
    s.teinte = al > .92 ? float3(.270, .150, .070) * (.8 + .4 * bruit(g * 3.)) : FOUGERE * (.54 + .30 * bruit(g * 3.) + .55 * al) * mix(1.1, .84, s.uv.y); s.translucide = .72; break; }
  case 7: s.teinte = PAILLE * (.55 + .45 * s.uv.x) * (.75 + .35 * al); s.translucide = .45; break;
  case 8: s.teinte = BRUYERE * (.30 + .60 * smoothstep(.2, .95, s.uv.x)) * (.75 + .5 * al); s.translucide = .15; break;
  case 9: s.teinte = mix(float3(.165, .088, .046), float3(.30, .185, .100), saturate(.5 + bruit(g * 40.) + .3 * al)) * (.75 + .4 * s.uv.x); break;
  default: s.teinte = FOUGERE * (.55 + .3 * bruit(g * 3.) + .25 * al); s.translucide = .50; break; // chêne
  }
}
