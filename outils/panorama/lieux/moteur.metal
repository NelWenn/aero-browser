// Le lancer de rayons des lieux. `Moteur.swift` y joint le fichier du lieu, qui définit `matiere`.
//
// Rien n'est éclairé pour de bon : pour chaque point, trois mesures que la page colorera à l'heure qu'il est.
//  - la teinte propre, et la couverture ;
//  - la lumière reçue du soleil du matin (de gauche), de midi, du soir (de droite), et du ciel, rebonds compris ;
//  - la lumière de trois groupes de lampes, déjà réfléchie.
#include <metal_stdlib>
#include <metal_raytracing>
using namespace metal;
using namespace raytracing;

struct Sommet { packed_float3 p, n; packed_float2 uv; };
struct Maille { uint sommet, indice; };
struct Pose { float4 a, b, c, d; uint maille, matiere, masque, libre; }; // colonnes ; les w : aléa, puis trois nombres libres
struct Lampe { float4 centre, u, v; }; // quadrilatère ; w : force, groupe, portée
struct Cadre {
  float4 cadre;          // gauche, bas, largeur, hauteur de l'image, en hauteurs de page
  float z, za, zb, sol;  // distance du plan, début et fin ; ce que rend le vide sous l'horizon
  uint w, h, x, y;       // l'image entière, et le coin de la tuile
  uint large, regards, graine, rebonds;
  uint lampes, libre0, libre1, libre2;
};
#define sat(x) saturate(x)
constant float F = 1.15, Y0 = .55; // focale et horizon : les mêmes que `home.glsl`

// ---------------------------------------------------------------- Hasard et bruits
inline uint pcg(thread uint &s) { uint x = s; s = x * 747796405u + 2891336453u; x = ((x >> ((x >> 28u) + 4u)) ^ x) * 277803737u; return (x >> 22u) ^ x; }
inline float hasard(thread uint &s) { return float(pcg(s) >> 8) / 16777216.; }
inline float h11(float p) { p = fract(p * .1031); p *= p + 33.33; p *= p + p; return fract(p); }
inline float h21(float2 p) { float3 q = fract(float3(p.xyx) * .1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
inline float h31(float3 p) { p = fract(p * .1031); p += dot(p, p.zyx + 31.32); return fract((p.x + p.y) * p.z); }
inline float2 h22(float2 p) { float3 q = fract(float3(p.xyx) * float3(.1031, .1030, .0973)); q += dot(q, q.yzx + 33.33); return fract((q.xx + q.yz) * q.zy); }
inline float3 h33(float3 p) { p = fract(p * float3(.1031, .1030, .0973)); p += dot(p, p.yxz + 33.33); return fract((p.xxy + p.yxx) * p.zyx); }
// Bruit de gradient, de -1 à 1 environ.
inline float bruit(float3 p) {
  float3 i = floor(p), f = p - i, u = f * f * f * (f * (f * 6. - 15.) + 10.); float r[8];
  for (int k = 0; k < 8; k++) { float3 c = float3(k & 1, (k >> 1) & 1, k >> 2); r[k] = dot(h33(i + c) * 2. - 1., f - c); }
  return 1.6 * mix(mix(mix(r[0], r[1], u.x), mix(r[2], r[3], u.x), u.y), mix(mix(r[4], r[5], u.x), mix(r[6], r[7], u.x), u.y), u.z); }
inline float fbm(float3 p, int n) { float a = 0., b = .5; for (int i = 0; i < n; i++) { a += b * bruit(p); p = p.yzx * 2.03 + 7.1; b *= .5; } return a; }
// Cellules : distance au plus proche germe, au bord, et le numéro de la cellule.
inline float3 cellules(float3 p) { float3 g = floor(p), f = p - g; float a = 9., b = 9.; float id = 0.; for (int k = 0; k < 27; k++) { float3 c = float3(k % 3 - 1, (k / 3) % 3 - 1, k / 9 - 1), h = h33(g + c); float d = length(c + h - f); if (d < a) { b = a; a = d; id = h.x; } else b = min(b, d); } return float3(a, b - a, id); }

// ---------------------------------------------------------------- Ce qu'un rayon rencontre
struct Surface {
  float3 p, n, g;     // dans le monde : le point, sa normale lissée et celle du triangle, tournées vers l'œil
  float3 o, no;       // dans l'objet : le point et sa normale
  float2 uv; float4 libre; // l'aléa de la pose, puis ses trois nombres
  uint matiere, pose; float t; bool vue; // distance ; vrai pour le rayon du regard, qui seul mérite le détail
  // À remplir par `matiere` :
  float3 teinte;      // teinte propre, linéaire
  float translucide;  // part du soleil qui traverse, pour une feuille
  float reflet, rugueux; // part de miroir, et son flou
  float3 feu;         // ce qu'émettent les trois groupes de lampes
};
void matiere(thread Surface &s);
// Creuse la normale selon un relief `h(q)` : à appeler avec trois lectures rapprochées.
inline float3 creuse(float3 n, float3 grad, float force) { float3 t = grad - n * dot(grad, n); return normalize(n - force * t); }
#define RELIEF(s, h, q, e, force) { float3 q_ = (q); float h_ = h(q_); s.n = creuse(s.n, float3(h(q_ + float3(e, 0, 0)) - h_, h(q_ + float3(0, e, 0)) - h_, h(q_ + float3(0, 0, e)) - h_) / (e), force); }

// Des nuées, si le lieu définit `nuees` (bas, haut, extinction au plus dense, élan vers l'avant) et `densite` (0 à 1).
#ifdef NUEES
float4 nuees(); float densite(float3 p);
#endif
// Où la nuée arrête le rayon entre `a` et `b` ; négatif s'il passe.
inline float arret(float3 o, float3 d, float a, float b, thread uint &g) {
#ifdef NUEES
  float4 n = nuees(); if (abs(d.y) > 1e-5) { float2 t = (n.xy - o.y) / d.y; a = max(a, min(t.x, t.y)); b = min(b, max(t.x, t.y)); } else if (o.y < n.x || o.y > n.y) return -1.;
  for (int i = 0; i < 2048 && a < b; i++) { a -= log(1. - hasard(g)) / n.z; if (a < b && hasard(g) < densite(o + a * d)) return a; }
#endif
  return -1.; }
inline float elan(float c, float h) { float q = 1. + h * h - 2. * h * c; return (1. - h * h) / (4. * q * sqrt(q)); } // Henyey-Greenstein, à l'échelle d'une matière mate

constant float3 SOLEILS[3] = { float3(-.84, .36, .22), float3(-.34, .84, -.42), float3(.84, .36, .22) }; // matin, midi, soir
inline float eclat(float3 c) { return dot(c, float3(.2126, .7152, .0722)); }
inline float ciel(float3 d, float sol) { return d.y > 0. ? .82 + .18 * d.y : sol; }
inline float3 repere(float3 n, float3 d) { float s = n.z >= 0. ? 1. : -1., a = -1. / (s + n.z), b = n.x * n.y * a; return d.x * float3(1. + s * n.x * n.x * a, s * b, -s * n.x) + d.y * float3(b, s + n.y * n.y * a, -n.y) + d.z * n; }
inline float3 cosinus(thread uint &g) { float a = 6.2831853 * hasard(g), r = hasard(g), q = sqrt(r); return float3(q * cos(a), q * sin(a), sqrt(1. - r)); }

kernel void peint(uint2 pt [[thread_position_in_grid]], constant Cadre &c [[buffer(0)]], instance_acceleration_structure monde [[buffer(1)]],
    device const Sommet *S [[buffer(2)]], device const uint *I [[buffer(3)]], device const Maille *M [[buffer(4)]], device const Pose *P [[buffer(5)]], device const Lampe *L [[buffer(6)]],
    device float4 *A [[buffer(7)]], device float4 *B [[buffer(8)]], device float4 *C [[buffer(9)]]) {
  uint2 px = pt + uint2(c.x, c.y); if (px.x >= c.w || px.y >= c.h) return;
  uint g = (px.x * 1973u + px.y * 9277u + c.graine * 26699u) | 1u; pcg(g); pcg(g);
  intersector<triangle_data, instancing> cherche, ombre; cherche.assume_geometry_type(geometry_type::triangle); ombre.assume_geometry_type(geometry_type::triangle); ombre.accept_any_intersection(true); ombre.force_opacity(forced_opacity::opaque); cherche.force_opacity(forced_opacity::opaque);
  float4 a = 0., b = 0.; float3 f = 0.;
  for (uint n = 0; n < c.regards; n++) {
    float2 e = c.cadre.xy + c.cadre.zw * (float2(px) + float2(hasard(g), hasard(g))) / float2(c.w, c.h);
    float3 d = float3(0, (e.y - Y0) / F, 1); float l = length(d); ray r(float3(e.x * c.z / F, 0, 0), d / l, c.za * l, c.zb * l);
    float force = 1.; float4 lu = 0.; float3 feu = 0.; bool vu = false, miroir = false; float propre = 1.;
    for (uint k = 0, pas = 0; k < c.rebonds && pas < 200; k++, pas++) {
      auto x = cherche.intersect(r, monde, pas ? 0xFFu : 0x1u); // masque 1 : vu ; 2 : seulement de l'ombre et des rebonds
#ifdef NUEES
      float halte = arret(r.origin, r.direction, r.min_distance, x.type == intersection_type::none ? r.max_distance : x.distance, g);
      if (halte > 0.) { float3 q = r.origin + halte * r.direction; float h = nuees().w; if (!pas) { a += float4(1); vu = true; } miroir = false;
        for (int j = 0; j < 3; j++) { float3 u = normalize(SOLEILS[j] + .030 * (float3(hasard(g), hasard(g), hasard(g)) * 2. - 1.)); ray o(q, u, 0., 400.);
          if (ombre.intersect(o, monde, 0xFFu).type == intersection_type::none && arret(q, u, 0., 400., g) < 0.) lu[j] += force * elan(dot(r.direction, u), h); }
        float z = hasard(g), m = abs(h) < .001 ? 1. - 2. * z : (1. + h * h - pow((1. - h * h) / (1. + h - 2. * h * z), 2.)) / (2. * h), l2 = sqrt(max(0., 1. - m * m)), t = 6.2831853 * hasard(g);
        r = ray(q, normalize(repere(r.direction, float3(l2 * cos(t), l2 * sin(t), m))), 0., 600.); k--; continue; }
#endif
      if (x.type == intersection_type::none) { if (pas) lu.w += force * ciel(r.direction, c.sol); break; }
      device const Pose &q = P[x.instance_id]; Maille m = M[q.maille]; uint i = m.indice + 3 * x.primitive_id;
      device const Sommet &s0 = S[m.sommet + I[i]], &s1 = S[m.sommet + I[i + 1]], &s2 = S[m.sommet + I[i + 2]]; float2 w = x.triangle_barycentric_coord; float w0 = 1. - w.x - w.y;
      Surface s; float3 p0 = s0.p, p1 = s1.p, p2 = s2.p; s.o = w0 * p0 + w.x * p1 + w.y * p2; s.no = normalize(w0 * float3(s0.n) + w.x * float3(s1.n) + w.y * float3(s2.n)); s.uv = w0 * float2(s0.uv) + w.x * float2(s1.uv) + w.y * float2(s2.uv);
      float3x3 co = float3x3(cross(q.b.xyz, q.c.xyz), cross(q.c.xyz, q.a.xyz), cross(q.a.xyz, q.b.xyz)); // la normale suit l'inverse transposé
      s.p = q.a.xyz * s.o.x + q.b.xyz * s.o.y + q.c.xyz * s.o.z + q.d.xyz; s.n = normalize(co * s.no); s.g = normalize(co * cross(p1 - p0, p2 - p0));
      if (dot(s.g, r.direction) > 0.) s.g = -s.g; if (dot(s.n, s.g) < 0.) s.n = -s.n;
      s.libre = float4(q.a.w, q.b.w, q.c.w, q.d.w); s.matiere = q.matiere; s.pose = x.instance_id; s.t = x.distance; s.vue = pas == 0;
      s.teinte = .5; s.translucide = 0.; s.reflet = 0.; s.rugueux = .2; s.feu = 0.; matiere(s); s.n = normalize(s.n); if (dot(s.n, r.direction) > -.02) s.n = normalize(s.n - r.direction * (dot(s.n, r.direction) + .02));
      float clair = max(eclat(s.teinte), .004);
      if (pas == 0) { a += float4(s.teinte, 1); propre = clair; vu = true; feu += s.feu; } else { feu += force * propre * s.feu; force *= clair; }
      float3 au = s.p + s.g * (1e-4 * (1. + abs(s.p.z)));
      // Les trois soleils, un peu plus larges que le vrai : des ombres douces.
      for (int j = 0; j < 3; j++) { float3 u = normalize(SOLEILS[j] + .030 * (float3(hasard(g), hasard(g), hasard(g)) * 2. - 1.)); float v = dot(s.n, u), de = dot(s.g, u); bool dos = de < 0.; float recu = v > 0. && !dos ? v : dos ? s.translucide * abs(v) : 0.; if (recu <= 0.) continue;
        ray o(dos ? s.p - s.g * (1e-4 * (1. + abs(s.p.z))) : au, u, 0., 400.); if (ombre.intersect(o, monde, 0xFFu).type == intersection_type::none && arret(o.origin, u, 0., 400., g) < 0.) lu[j] += force * recu * (1. - s.reflet); }
      // Une lampe au hasard parmi toutes.
      if (c.lampes) { Lampe z = L[min(uint(hasard(g) * float(c.lampes)), c.lampes - 1)]; float3 y = z.centre.xyz + z.u.xyz * (hasard(g) * 2. - 1.) + z.v.xyz * (hasard(g) * 2. - 1.), v = y - s.p; float q2 = dot(v, v), q1 = sqrt(q2); v /= q1; float3 nz = cross(z.u.xyz, z.v.xyz); float aire = 4. * length(nz); nz = normalize(nz); float t = max(0., dot(s.n, v)) * max(0., dot(nz, -v)) * aire * float(c.lampes) / (3.14159 * max(q2, .01));
        if (t > 0. && dot(s.g, v) > 0.) { ray o(au, v, 0., q1 * .998 - 2e-4); if (ombre.intersect(o, monde, 0xFFu).type == intersection_type::none) feu[uint(z.u.w)] += min(force * (pas ? propre : clair) * t * z.centre.w, 4.); } }
      // Le rebond suivant : le miroir ou la matière.
      miroir = hasard(g) < s.reflet; float3 v;
      if (miroir) { v = normalize(reflect(r.direction, s.n) + s.rugueux * (float3(hasard(g), hasard(g), hasard(g)) * 2. - 1.)); if (dot(v, s.g) <= 0.) v = reflect(v, s.g); if (pas == 0) force /= max(clair, .08); }
      else { bool dos = s.translucide > 0. && hasard(g) < s.translucide / (1. + s.translucide); v = repere(dos ? -s.n : s.n, cosinus(g)); if (dos) au = s.p - s.g * (1e-4 * (1. + abs(s.p.z))); else if (dot(v, s.g) <= 0.) v = reflect(v, s.g); }
      if (k > 1) { float vit = min(.95, force * 2.); if (hasard(g) > vit) break; force /= vit; }
      r = ray(au, v, 0., 600.);
    }
    if (vu) { b += min(lu, 4.); f += feu; }
  }
  uint i = pt.y * c.large + pt.x; A[i] += a; B[i] += b; C[i] += float4(f, float(c.regards));
}
