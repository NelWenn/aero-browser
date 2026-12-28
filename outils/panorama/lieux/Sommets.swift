// La haute montagne, d'une arête à 2 900 m, au-dessus d'une mer de nuages.
// Une unité : 2,5 m sur l'arête où l'on se tient, 26 m sur la suivante, 130 m au-delà.
import Foundation
import simd

// MARK: L'érosion

/// Des hauteurs sur une grille, et ce que chaque point voit couler.
final class Relief {
    var nx: Int, nz: Int, pas: Float, h: [Float], eau: [Float], glace: [Float]
    let x0: Float, z0: Float
    init(x: ClosedRange<Float>, z: ClosedRange<Float>, pas p: Float) { x0 = x.lowerBound; z0 = z.lowerBound; pas = p; nx = Int((x.upperBound - x.lowerBound) / p) + 1; nz = Int((z.upperBound - z.lowerBound) / p) + 1; h = [Float](repeating: 0, count: nx * nz); eau = h; glace = h }
    func place(_ i: Int, _ j: Int) -> (Float, Float) { (x0 + Float(i) * pas, z0 + Float(j) * pas) }
    func remplis(_ f: (Float, Float) -> Float) -> [Float] {
        var a = [Float](repeating: 0, count: nx * nz); a.withUnsafeMutableBufferPointer { b in let c = b; DispatchQueue.concurrentPerform(iterations: nz) { j in for i in 0..<nx { let p = place(i, j); c[j * nx + i] = f(p.0, p.1) } } }; return a
    }
    /// Lecture douce, qui garde les crêtes.
    func lis(_ a: [Float], _ x: Float, _ z: Float) -> Float {
        let u = min(max((x - x0) / pas, 1), Float(nx) - 2.001), v = min(max((z - z0) / pas, 1), Float(nz) - 2.001), i = Int(u), j = Int(v), s = u - Float(i), t = v - Float(j)
        func c(_ p: Float, _ q: Float, _ r: Float, _ w: Float, _ s: Float) -> Float { q + 0.5 * s * (r - p + s * (2 * p - 5 * q + 4 * r - w + s * (3 * (q - r) + w - p))) }
        return a.withUnsafeBufferPointer { a in let l = { (j: Int) -> Float in let k = j * self.nx + i; return c(a[k - 1], a[k], a[k + 1], a[k + 2], s) }; return c(l(j - 1), l(j), l(j + 1), l(j + 2), t) }
    }
    /// Remplit les creux : de partout, l'eau trouve un bord.
    private func noie() {
        var tas: [(Float, Int32)] = [], vu = [Bool](repeating: false, count: nx * nz)
        func pousse(_ e: (Float, Int32)) { tas.append(e); var i = tas.count - 1; while i > 0 { let p = (i - 1) / 2; if tas[p].0 <= tas[i].0 { break }; tas.swapAt(i, p); i = p } }
        func tire() -> (Float, Int32) { let r = tas[0], d = tas.removeLast(); if !tas.isEmpty { tas[0] = d; var i = 0; while true { var m = 2 * i + 1; if m >= tas.count { break }; if m + 1 < tas.count && tas[m + 1].0 < tas[m].0 { m += 1 }; if tas[i].0 <= tas[m].0 { break }; tas.swapAt(i, m); i = m } }; return r }
        for j in 0..<nz { for i in 0..<nx where i == 0 || j == 0 || i == nx - 1 || j == nz - 1 { let k = j * nx + i; vu[k] = true; pousse((h[k], Int32(k))) } }
        while !tas.isEmpty { let (v, k0) = tire(), k = Int(k0), i = k % nx, j = k / nx
            for dj in -1...1 { for di in -1...1 { let a = i + di, b = j + dj; if a < 0 || b < 0 || a >= nx || b >= nz { continue }; let m = b * nx + a; if vu[m] { continue }; vu[m] = true; h[m] = max(h[m], v + 1e-4); pousse((h[m], Int32(m))) } } }
    }
    /// L'eau et la glace creusent (loi de puissance, implicite), et les versants s'éboulent au-delà de `dur`, tangente
    /// de leur pente d'équilibre. Le plus raide n'est pas toujours choisi : les couloirs ne suivent pas la grille.
    func erode(_ tours: Int, force: Float, dur: Float) {
        noie()
        let n = nx * nz, nx = nx, nz = nz, pas = pas
        let aval = UnsafeMutablePointer<Int32>.allocate(capacity: n), debut = UnsafeMutablePointer<Int32>.allocate(capacity: n + 1), dons = UnsafeMutablePointer<Int32>.allocate(capacity: n), ordre = UnsafeMutablePointer<Int32>.allocate(capacity: n)
        defer { [aval, debut, dons, ordre].forEach { $0.deallocate() } }
        let voisins = [(-1, 0, Float(1)), (1, 0, 1), (0, -1, 1), (0, 1, 1), (-1, -1, 0.70711), (1, -1, 0.70711), (-1, 1, 0.70711), (1, 1, 0.70711)].map { (Int32($0.1 * nx + $0.0), $0.2) }
        h.withUnsafeMutableBufferPointer { hb in eau.withUnsafeMutableBufferPointer { eb in let h = hb.baseAddress!, eau = eb.baseAddress!
            for _ in 0..<tours {
                DispatchQueue.concurrentPerform(iterations: nz) { j in for i in 0..<nx { let k = j * nx + i; aval[k] = Int32(k); if i == 0 || j == 0 || i == nx - 1 || j == nz - 1 { continue }
                    var m: Float = 0, sort = UInt32(truncatingIfNeeded: k) &* 2_654_435_761; for (d, inv) in voisins { let v = k + Int(d); sort = (sort ^ (sort >> 15)) &* 0x2C1B_3C6D; let p = (h[k] - h[v]) * inv * (0.6 + 0.8 * Float(sort >> 8) / 16_777_216); if p > m { m = p; aval[k] = Int32(v) } } } }
                for k in 0...n { debut[k] = 0 }; for k in 0..<n where Int(aval[k]) != k { debut[Int(aval[k]) + 1] += 1 }; for k in 0..<n { debut[k + 1] += debut[k]; eau[k] = 0 }
                for k in 0..<n where Int(aval[k]) != k { let a = Int(aval[k]); dons[Int(debut[a]) + Int(eau[a])] = Int32(k); eau[a] += 1 }
                var bout = 0; for k in 0..<n where Int(aval[k]) == k { ordre[bout] = Int32(k); bout += 1 }
                var t = 0; while t < bout { let k = Int(ordre[t]); t += 1; for d in debut[k]..<debut[k + 1] { ordre[bout] = dons[Int(d)]; bout += 1 } }
                for k in 0..<n { eau[k] = pas * pas }
                for t in stride(from: n - 1, through: 0, by: -1) { let k = Int(ordre[t]), a = Int(aval[k]); if a != k { eau[a] += eau[k] } }
                for t in 0..<n { let k = Int(ordre[t]), a = Int(aval[k]); if a == k { continue }
                    let l = abs(a - k) == 1 || abs(a - k) == nx ? pas : pas * 1.41421, f = force * pow(eau[k], 0.45) / l, v = (h[k] + f * h[a]) / (1 + f); h[k] = min(max(v, h[a] + 1e-5), h[a] + dur * l) }
            } } }
    }
    /// Deux fois plus fin.
    func affine(_ bruite: Float) {
        let vieux = Relief(x: x0...(x0 + 1), z: z0...(z0 + 1), pas: pas); (vieux.nx, vieux.nz, vieux.h) = (nx, nz, h); pas /= 2; nx = 2 * nx - 1; nz = 2 * nz - 1
        let p = pas; h = remplis { x, z in vieux.lis(vieux.h, x, z) + bruite * p * bruit(V3(x / p * 0.4, 0, z / p * 0.4), 9) }; eau = h; glace = h
    }
    func floue(_ a: [Float], _ rayon: Float) -> [Float] {
        let r = max(1, Int(rayon / pas * 0.6)); var a = a, b = a
        for _ in 0..<3 { // trois moyennes valent une cloche
            a.withUnsafeBufferPointer { s in b.withUnsafeMutableBufferPointer { d in let d = d; DispatchQueue.concurrentPerform(iterations: nz) { j in var t: Float = 0; let l = j * nx; for i in -r...r { t += s[l + min(max(i, 0), nx - 1)] }; for i in 0..<nx { d[l + i] = t / Float(2 * r + 1); t += s[l + min(i + r + 1, nx - 1)] - s[l + max(i - r, 0)] } } } }
            b.withUnsafeBufferPointer { s in a.withUnsafeMutableBufferPointer { d in let d = d; DispatchQueue.concurrentPerform(iterations: nx) { i in var t: Float = 0; for j in -r...r { t += s[min(max(j, 0), nz - 1) * nx + i] }; for j in 0..<nz { d[j * nx + i] = t / Float(2 * r + 1); t += s[min(j + r + 1, nz - 1) * nx + i] - s[max(j - r, 0) * nx + i] } } } } }
        return a
    }
}

/// Une arête : des points (abscisse et hauteur dans la page, profondeur) et la roideur de ses versants. Les massifs se
/// dessinent vus de face : une hauteur y est celle de la page.
struct Arete {
    let pts: [V3], raide: Float
    init(_ p: [(Float, Float, Float)], plan z: Float, _ r: Float) { pts = p.map { V3($0.0, $0.1 - HORIZON, $0.2 * FOCALE / z) * (z / FOCALE) }; raide = r }
}
/// Le massif brut : de chaque arête tombent deux versants, raides en haut et qui s'adoucissent à la longueur `creux` ;
/// celui de droite, sous le vent, est partout le plus raide. `cotes` : ce que les couloirs y creusent.
/// `dents` : les brèches des arêtes ; `tremble` : ce qui les empêche d'être droites ; `pied` : la profondeur où tout
/// plonge vers nous, sous les nuages.
func voute(_ aretes: [Arete], creux l: Float, dents: Float, tremble: Float, cotes: Float, pied: Float, graine: Int) -> (Float, Float) -> Float { { x, z in
    let q = V3(x, 0, z) / (0.6 * l), X = x + tremble * fbm(q, 3, graine), Z = z + tremble * fbm(q + V3(0, 9, 0), 3, graine); var haut = -Float.infinity
    for (n, a) in aretes.enumerated() { for i in 1..<a.pts.count {
        let p = a.pts[i - 1], d = a.pts[i] - p, wx = X - p.x, wz = Z - p.z, t = min(1, max(0, (wx * d.x + wz * d.z) / (d.x * d.x + d.z * d.z))), ex = wx - t * d.x, ez = wz - t * d.z, y = p.y + t * d.y
        if y + dents < haut { continue }
        let c = V3(p.x + t * d.x, Float(n), p.z + t * d.z) / l, loin = (ex * ex + ez * ez).squareRoot(), dent = dents * (0.55 * abs(bruit(c * 5, graine + 3)) + 0.35 * abs(bruit(c * 13, graine + 4)) - 0.3)
        // Des côtes saillantes, et entre elles des couloirs qui se creusent en descendant.
        let g = c + V3(0.12 * loin / l + 0.25 * bruit(V3(x, 7, z) / (0.5 * l), graine + 6), 5, 0), creuse = (1 + 0.3 * ex / max(loin, 0.01)) * max(0.65, 1 + cotes * (1.6 * abs(bruit(g * 1.2, graine + 9)) + 0.7 * abs(bruit(g * 3.4, graine + 10)) - 0.6))
        haut = max(haut, y + dent - (0.8 + 0.2 * ex / max(loin, 0.01)) * loin - creuse * a.raide * l * (1 - exp(-loin / l))) } }
    return haut - 1.7 * l * pow(max(0, pied - z) / l, 2) } }

/// Des blocs taillés par les diaclases, tous dans les mêmes directions : de 0 à 1, chacun son niveau.
func blocs(_ x: Float, _ z: Float, _ taille: Float, _ graine: Int) -> Float {
    let u = (0.88 * x + 0.47 * z) / taille, v = (-0.47 * x + 0.88 * z) / (0.7 * taille), a = v + 0.35 * bruit(V3(u * 0.4, v * 0.4, 0), graine), j = a.rounded(.down), i = (u + 0.37 * j + 0.3 * bruit(V3(u * 0.5, j, 1), graine)).rounded(.down)
    var h = Hasard(Int(i) &* 7919 &+ Int(j) &* 104_729 &+ graine); return h.de(0, 1)
}
/// Une marche d'escalier, sans sa rampe : un replat, puis le front qui casse.
func marche(_ t: Float) -> Float { let f = t - t.rounded(.down); return lisse(0.55, 0.95, f) - f }

/// Une langue de glace : son chemin (abscisse de page, profondeur), sa demi-largeur, son épaisseur.
struct Langue {
    let pts: [V2], large, epaisse: Float
    init(_ p: [(Float, Float)], plan z: Float, large l: Float, epaisse e: Float) { pts = p.map { V2($0.0 * z / FOCALE, $0.1) }; large = l; epaisse = e }
    func en(_ x: Float, _ z: Float) -> Float { var m = Float.infinity; for i in 1..<pts.count { let v = pts[i] - pts[i - 1], w = V2(x, z) - pts[i - 1]; m = min(m, simd_length(w - v * min(1, max(0, simd_dot(w, v) / simd_dot(v, v))))) }; return lisse(1.15, 0.6, m / large) }
}

/// Un massif : ses arêtes, que l'érosion entaille, la neige et la glace qui comblent ses creux, puis le détail de la roche.
/// `force` : ce que l'eau creuse ; `neve` : ce qu'il faut de creux pour que la neige y tienne ; `roche` : la taille des ressauts.
func massif(_ s: Scene, plan zp: Float, x: ClosedRange<Float>, z: ClosedRange<Float>, pas: Float, aretes: [Arete], creux: Float, dents: Float, tremble: Float, cotes: Float, pied: Float, force: Float, dur: Float = 3, neve: Float, roche: Float, mailles: (Int, Int), graine: Int, langues: [Langue] = [], replat: ((Float, Float, Float) -> Float)? = nil) {
    let r = Relief(x: x, z: z, pas: pas * 4), brut = voute(aretes, creux: creux, dents: dents, tremble: tremble, cotes: cotes, pied: pied, graine: graine)
    r.h = r.remplis { x, z in brut(x, z) + 0.06 * creux * fbm(V3(x, 3, z) / (0.12 * creux), 3, graine + 5) }
    r.erode(40, force: force, dur: dur); r.affine(0.5); r.erode(25, force: force, dur: dur); r.affine(0.5); r.erode(12, force: force, dur: dur)
    func pente(_ rayon: Float) -> [Float] { let h = r.floue(r.h, rayon), nx = r.nx; var p = h; for j in 1..<(r.nz - 1) { for i in 1..<(nx - 1) { let k = j * nx + i, a = h[k + 1] - h[k - 1], b = h[k + nx] - h[k - nx]; p[k] = (a * a + b * b).squareRoot() / (2 * r.pas) } }; return p }
    // La glace : les langues d'abord, épaisses, sur un lit adouci ; puis la neige, qui comble les couloirs.
    let lit = r.floue(r.h, 12 * pas), sec = r.h
    if !langues.isEmpty { let bord = r.remplis { x, z in let q = V3(x, 0, z) / (20 * pas); return langues.map { $0.epaisse * ($0.en(x + 9 * pas * fbm(q, 3, 91), z + 9 * pas * fbm(q, 3, 92)) * 2 - 1) }.max()! }; for k in lit.indices { r.h[k] = max(r.h[k], lit[k] + bord[k]) } }
    let couvert = r.floue(r.h, 7 * pas), versant = pente(12 * pas); for k in r.h.indices { r.h[k] = max(r.h[k], couvert[k] - neve * (1 + 5 * lisse(1.6, 2.6, versant[k]))) }
    let glace = r.floue(zip(r.h, sec).map { min($0 - $1, 10 * pas) }, pas)
    let fine = pente(1.5 * pas), tenue = pente(5 * pas), large = langues.isEmpty ? fine : pente(9 * pas)
    let X = { (u: Float) in mix(x.lowerBound + 3 * pas, x.upperBound - 3 * pas, u) }, Z = { (v: Float) in mix(z.lowerBound + 3 * pas, z.upperBound - 3 * pas, v) }
    var m = Maille(); m.grille(mailles.0, mailles.1) { u, v in let x = X(u), z = Z(v), gel = r.lis(glace, x, z), raide = lisse(0.8, 1.3, r.lis(fine, x, z)) * lisse(0.6, 0.1, gel / pas); var y = r.lis(r.h, x, z)
        if raide > 0 { // des blocs, et des vires le long de la foliation
            let banc = (0.34 * x + 0.87 * y - 0.36 * z) / (9 * roche) + 0.8 * fbm(V3(x, y, z) / (22 * roche), 3, graine + 3)
            y += raide * roche * (0.9 * blocs(x, z, roche * 5, graine) + 0.5 * blocs(x, z, roche * 2, graine + 5) - 0.7 + 1.2 * fbm(V3(x, y, z) / (roche * 5), 4, graine + 3) + 4 * marche(banc) * lisse(-0.1, 0.3, bruit(V3(x, banc.rounded(.down) * 9, z) / (14 * roche), graine + 8))) }
        let epaisse = langues.isEmpty ? 0 : lisse(1.5, 4, gel / pas); y += epaisse * pas * 2.2 * fbm(V3(x * 0.8, y * 1.6, z) / (11 * pas), 4, 36) // la glace moutonne
        let serac = epaisse * lisse(1.0, 1.35, r.lis(large, x, z) + 0.7 * bruit(V3(x * 0.4, 0, z) / (22 * pas), 33))
        if serac > 0 { let q = V3(x, 0, z) / (12 * pas); y += serac * pas * (7 * marche(y / (8 * pas) + 1.6 * bruit(q * 0.7, 37) + 0.35 * bruit(q * 3, 34)) + 1.6 * bruit(q * 4, 35)) }
        return V3(x, y * z / zp, z) }
    if let replat { for i in m.sommets.indices { let q = m.sommets[i]; m.sommets[i].y = replat(q.x, q.y, q.z) } }
    // Ce qui retient la neige, au-dessus de zéro : la pente faible, les creux comblés. Et l'épaisseur de glace.
    for i in m.sommets.indices { let q = m.sommets[i], g = r.lis(glace, q.x, q.z) / pas; m.sommets[i].u = 1.2 - 0.5 * (r.lis(fine, q.x, q.z) + r.lis(tenue, q.x, q.z)) + 0.9 * lisse(0.05, 0.8, g); m.sommets[i].v = g }
    s.pose(s.maille(m), 0, en: .zero, libre: V4(0.5, zp, 0, 0))
}

// MARK: L'arête du refuge

let REFUGE = V3(11.3, -0.905, 13.4) // où il est posé
/// L'épaule du refuge : un replat pris dans l'éperon, des parois raides tout autour.
func replat(_ x: Float, _ y: Float, _ z: Float) -> Float {
    let u = (x - REFUGE.x + 0.04) / 0.36, v = (z - REFUGE.z + 0.03) / 0.26, d = max(0, (u * u + v * v).squareRoot() - 1 + 0.35 * fbm(V3(x * 4, 0, z * 4), 3, 62)) * 0.3, sol = REFUGE.y - 0.02
    return min(max(y, sol - 2.6 * d), sol + 1.4 * d)
}

/// Le refuge : deux niveaux de pierre, un toit de métal à deux pans. Ses cotes sont en mètres, puis réduites.
func refuge(_ s: Scene) {
    let e: Float = 1 / 26, r = tourne(V3(0, 1, 0), -0.5), ici = REFUGE, L: Float = 10.4, P: Float = 7, H: Float = 5.1, F: Float = 7.6
    func mets(_ mat: Int, _ v: V4 = .zero, _ f: (inout Maille) -> Void) { s.pose(s.maille(f), mat, en: ici, r, echelle: V3(e, e, e), libre: v) }
    let (l, p) = (L / 2, P / 2)
    mets(4) { m in // les murs, leurs pignons, le soubassement qui déborde
        m.boite(V3(-l, -1.5, -p), V3(l, H, p)); m.boite(V3(-l - 0.2, -2.5, -p - 0.2), V3(l + 0.2, 0.45, p + 0.2))
        for x in [-l, l] { m.triangle(V3(x, H, -p), V3(x, F - 0.12, 0), V3(x, H, p)) }
        m.boite(V3(1.9, F - 1, 0.5), V3(2.8, F + 1.25, 1.3)); m.boite(V3(-l - 4, -4, -p - 3.4), V3(l + 0.4, 0.1, -p)) } // la cheminée, la terrasse et son mur
    mets(5) { m in // le toit : deux pans débordants, une épaisseur
        let d: Float = 0.75, b = H - d * (F - H) / p, X = l + 0.6
        for z in [-p - d, p + d] { let a = [V3(-X, b, z), V3(X, b, z), V3(X, F, 0), V3(-X, F, 0)]; m.face(a[0], a[1], a[2], a[3], uv: V2(2 * X, 5)); m.face(a[0] - V3(0, 0.2, 0), a[1] - V3(0, 0.2, 0), a[1], a[0], uv: V2(2 * X, 0.2)); m.face(a[0] - V3(0, 0.2, 0), a[1] - V3(0, 0.2, 0), a[2] - V3(0, 0.2, 0), a[3] - V3(0, 0.2, 0)); for x in [-X, X] { m.face(V3(x, b - 0.2, z), V3(x, F - 0.2, 0), V3(x, F, 0), V3(x, b, z)) } }
        m.boite(V3(1.75, F + 1.25, 0.35), V3(2.95, F + 1.37, 1.45)) }
    func toit(_ x: Float, _ t: Float, _ sur: Float) -> V3 { let d: Float = 0.75; return V3(x, mix(H - d * (F - H) / p, F, t) + sur, mix(-p - d, 0, t)) } // un point du pan qu'on voit
    mets(2) { m in m.grille(60, 24) { u, v in let x = mix(-l - 0.62, l + 0.62, u), h = 0.36 + 0.14 * bruit(V3(x * 0.5, 0, 0), 71), w = min(v / 0.12, 1, (1 - v) / 0.35), c = min(u, 1 - u) / 0.03; return toit(x, max(0, v - 0.05) * h, 0.42 * (max(0, min(w, 1)) * min(c, 1)).squareRoot() - 0.03) } } // la neige qui a glissé au bas du toit
    mets(7) { m in for i in 0..<4 { let x = -4 + Float(i) * 1.35; m.face(toit(x, 0.56, 0.12), toit(x + 1.2, 0.56, 0.12), toit(x + 1.2, 0.90, 0.12), toit(x, 0.90, 0.12)) } } // les panneaux solaires
    // Fenêtres et volets de la façade, puis du pignon qu'on voit ; la porte.
    let baies: [(Float, Float, Int)] = [(-3.6, 1.0, 1), (2.9, 1.0, 1), (-3.6, 3.4, 0), (-0.35, 3.4, 2), (2.9, 3.4, 0)]
    for (x, y, g) in baies { mets(7, V4(0, Float(g), 0, 0)) { $0.face(V3(x - 0.42, y, -p - 0.03), V3(x + 0.42, y, -p - 0.03), V3(x + 0.42, y + 1.15, -p - 0.03), V3(x - 0.42, y + 1.15, -p - 0.03)) }
        mets(6, V4(0, x + y, 0, 0)) { m in m.boite(V3(x - 0.88, y - 0.05, -p - 0.10), V3(x - 0.44, y + 1.2, -p)); m.boite(V3(x + 0.44, y - 0.05, -p - 0.10), V3(x + 0.88, y + 1.2, -p)); m.boite(V3(x - 0.55, y - 0.14, -p - 0.16), V3(x + 0.55, y - 0.05, -p)) }
        if g > 0 { let q = ici + r * (V3(x, y + 0.6, -p - 0.10) * e); s.lampe(q, r * V3(-0.42 * e, 0, 0), V3(0, 0.55 * e, 0), force: 24, groupe: g) } }
    for (z, y) in [(Float(0.2), Float(1.0)), (0, 3.4)] { mets(7) { $0.face(V3(-l - 0.03, y, z + 0.42), V3(-l - 0.03, y, z - 0.42), V3(-l - 0.03, y + 1.15, z - 0.42), V3(-l - 0.03, y + 1.15, z + 0.42)) }; mets(6, V4(0, z, 0, 0)) { m in m.boite(V3(-l - 0.10, y - 0.05, z - 1), V3(-l, y + 1.2, z - 0.46)); m.boite(V3(-l - 0.10, y - 0.05, z + 0.46), V3(-l, y + 1.2, z + 1)) } }
    mets(6, V4(0, 9, 0, 0)) { $0.boite(V3(-0.85, 0.1, -p - 0.08), V3(0.15, 2.15, -p)) }
    mets(8) { m in var h = Hasard(8); for j in 0..<7 { for i in 0..<17 { let x = l - 0.35 - Float(i) * 0.19 - Float(j % 2) * 0.09, y = 0.12 + Float(j) * 0.165; m.tube([V3(x, y, -p - 0.62 + h.de(-0.05, 0.05)), V3(x, y, -p - 0.05)], [0.09, 0.09], cotes: 7); m.tour([V2(0, 0.001), V2(0.09, 0)], cotes: 7, centre: V3(x, y, -p - 0.62)) } } } // le bois, sous l'avant-toit
    // Le garde-corps de la terrasse, le mât, ses haubans et son drapeau.
    mets(9) { m in let a = V3(-l - 3.8, 0.1, -p - 0.2), b = V3(-l - 3.8, 0.1, -p - 3.2), c = V3(l + 0.2, 0.1, -p - 3.2)
        for y in [Float(0.55), 1.05] { m.tube([a, b, c].map { $0 + V3(0, y, 0) }, [0.055, 0.055, 0.055], cotes: 5) }
        for i in 0...9 { let q = mix(b.x, c.x, Float(i) / 9); m.tube([V3(q, 0.1, b.z), V3(q, 1.15, b.z)], [0.06, 0.06], cotes: 5) }
        m.tube([V3(-l - 1.6, -1, 1.2), V3(-l - 1.6, 9.2, 1.2)], [0.10, 0.07], cotes: 8); for q in [V3(-l - 3.4, 0, 0.4), V3(-l - 1.4, 0, 3.2)] { m.tube([q, V3(-l - 1.6, 7.4, 1.2)], [0.02, 0.02], cotes: 4) } }
    mets(6, V4(0, 3, 0, 0)) { $0.grille(16, 8) { u, v in V3(-l - 1.7 - 2.1 * u, 9.1 - 1.3 * v - 0.25 * u, 1.2 + 0.16 * sin(u * 7) * u) } }
}

// MARK: L'arête où l'on se tient

/// Une crête : des points (abscisse et hauteur dans la page, profondeur) dans un plan de distance `z`.
struct Crete {
    var pts: [V3] // abscisse du monde, hauteur du monde, profondeur
    init(_ p: [(Float, Float, Float)], plan z: Float) { pts = p.map { V3($0.0 * z / FOCALE, ($0.1 - HORIZON) * $0.2 / FOCALE, $0.2) } }
    func en(_ x: Float) -> (Float, Float) {
        if x <= pts[0].x { return (pts[0].y - (pts[0].x - x), pts[0].z) }; if x >= pts.last!.x { return (pts.last!.y - (x - pts.last!.x), pts.last!.z) }
        let i = pts.lastIndex { $0.x <= x }!, a = pts[i], b = pts[min(i + 1, pts.count - 1)], t = (x - a.x) / max(b.x - a.x, 1e-4), s = t * t * (3 - 2 * t); return (mix(a.y, b.y, s), mix(a.z, b.z, s))
    }
}

/// La crête du premier plan (abscisse de page de ce plan, hauteur dans la page, profondeur).
let PROCHE = Crete([(-1.6, 0.44, 8.6), (-1.0, 0.435, 8.5), (-0.6, 0.418, 8.4), (-0.2, 0.383, 8.3), (0.2, 0.352, 8.2), (0.55, 0.337, 8.2), (0.85, 0.345, 8.3), (1.15, 0.375, 8.4), (1.5, 0.403, 8.5), (1.85, 0.393, 8.4), (2.2, 0.355, 8.2), (2.5, 0.337, 8.1), (2.8, 0.358, 8.2), (3.15, 0.40, 8.4), (3.5, 0.388, 8.4), (3.9, 0.350, 8.2), (4.2, 0.338, 8.2), (4.6, 0.36, 8.4), (5.0, 0.372, 8.4), (5.5, 0.41, 8.6), (6.8, 0.45, 8.6)], plan: 6)
/// La corniche : l'abscisse où la neige se rompt, sa hauteur.
let CORNICHE: (Float, Float) = (2.16, 0.34)
/// Les blocs de granite qui percent la neige : X, Z, taille.
let BLOCS: [V3] = [V3(-3.4, 7.85, 0.30), V3(23.3, 7.8, 0.36)]
func proche(_ x: Float, _ z: Float) -> V3 {
    let (c, zc) = PROCHE.en(x), d = (zc - z) / (zc - 2.6); var y = d > 0 ? mix(c, -2.02, pow(d, 0.82)) : c - 0.9 * (z - zc), X = x
    y += 0.13 * fbm(V3(x * 0.30, 0, z * 0.42), 3, 80) * lisse(0, 0.25, abs(d))
    // De longues dunes de biais : une pente douce au vent, un ressaut à l'abri.
    let long = (0.92 * z - 0.30 * x + 0.9 * bruit(V3(x * 0.22, 3, z * 0.28), 86)) / 1.5, f = long - long.rounded(.down)
    y += 0.15 * lisse(0.02, 0.22, d) * lisse(-0.25, 0.25, bruit(V3(x * 0.13, long.rounded(.down) * 5, 0), 87)) * (lisse(0, 0.8, f) - lisse(0.72, 1, f))
    // La corniche : une lèvre que le vent d'ouest a poussée, et qui meurt vers nous.
    let t = x - CORNICHE.0 * 6 / FOCALE - 0.55 * (zc - z) - 0.25 * bruit(V3(z * 0.6, 1, 0), 81), force = lisse(0.30, 0.04, d)
    y += force * CORNICHE.1 * (0.55 * lisse(-3.2, 0, t) * (1 - lisse(0, 0.32, t)) - 0.45 * lisse(0.02, 0.36, t) * lisse(4.5, 0.4, t)); X += force * 0.20 * lisse(-0.25, 0.02, t) * lisse(0.26, 0.06, t)
    // Les sastrugi : des rides couchées par le vent, par plaques, là où il souffle.
    let u = 0.93 * x + 0.36 * z, v = -0.36 * x + 0.93 * z, plaque = lisse(0.05, 0.45, bruit(V3(x * 0.20, 5, z * 0.35), 82)), w = u * 0.9 + 0.9 * bruit(V3(u * 0.35, v * 0.9, 0), 83), g = 1 - abs(bruit(V3(w, v * 2.6, 0), 84)) * 2.2
    y += plaque * lisse(0.75, 0.25, d) * (0.030 * max(g, 0) * max(g, 0) + 0.008 * bruit(V3(u * 3.2, v * 9, 0), 85))
    // Au pied des blocs, une congère au vent et un creux à l'abri.
    for b in BLOCS { let p = V2(x - b.x, z - b.y) / b.z; if simd_length(p) < 5 { y += b.z * (0.34 * exp(-simd_length_squared(p + V2(0.7, 0)) / 1.9) - 0.26 * exp(-simd_length_squared((p - V2(1.05, 0)) * V2(1, 1.4)) / 0.35)) } }
    return V3(X, y, z)
}
/// Un affleurement de granite : trois dalles que la même faille a couchées, la plus grande percée haut, les autres enfouies.
/// `sens` : 1 ou -1, le côté où elles penchent.
func bloc(_ s: Scene, _ b: V3, sens: Float, _ graine: Int) {
    let t = b.z, pied = proche(b.x, b.y).y, dalles: [(V2, Float, Float)] = [(V2(0, 0), 0.62, 1), (V2(-0.62, 0.22), 0.16, 0.8), (V2(0.72, -0.18), 0.02, 0.7)] // où, hauteur, taille
    func haut(_ p: V2) -> Float { dalles.map { c, h, k in
        let q = (p - c) / k, x = 0.94 * q.x + 0.34 * q.y, z = -0.34 * q.x + 0.94 * q.y
        return h + k * min(0.62 * x - 0.20 * z, 0.26 - 3.4 * (x - 0.30), 0.10 + 2.6 * (z + 0.40), 0.16 - 1.7 * (z - 0.42), 0.35 + 3 * (x + 0.95)) }.max()! }
    s.pose(s.maille { $0.grille(340, 280) { u, v in
        let p = V2(mix(-1.9, 1.7, u), mix(-1.5, 1.5, v)), x = b.x + sens * t * p.x, z = b.y + t * p.y, q = V3(p.x, 0, p.y)
        let casse = 0.10 * (blocs(p.x, p.y, 0.34, graine) - 0.5) + 0.05 * (blocs(p.x, p.y, 0.13, graine + 1) - 0.5) + 0.10 * fbm(q * 2.4, 5, graine)
        return V3(x, max(pied + t * (haut(p + 0.10 * V2(bruit(q * 2, graine + 2), bruit(q * 2, graine + 3))) + casse - 0.12), proche(x, z).y - 0.08), z) } }, 3, en: .zero, libre: V4(0, t, 0, 0))
}

// MARK: Les reliefs

let LOINTAINS = [
    Arete([(-1.4, 0.575, 92), (-1.1, 0.605, 92), (-0.85, 0.565, 90), (-0.62, 0.615, 92), (-0.45, 0.575, 90), (-0.2, 0.59, 92), (0.0, 0.555, 90), (0.13, 0.592, 92), (0.25, 0.56, 90), (0.34, 0.545, 88), (0.5, 0.60, 90), (0.66, 0.565, 92), (0.95, 0.61, 90), (1.3, 0.57, 92), (1.75, 0.61, 92)], plan: 86, 0.5),
    Arete([(-1.4, 0.64, 128), (-1.15, 0.595, 124), (-0.72, 0.66, 128), (-0.5, 0.60, 126), (-0.1, 0.60, 128), (0.02, 0.638, 126), (0.10, 0.60, 126), (0.22, 0.612, 128), (0.33, 0.59, 126), (0.47, 0.60, 128), (0.60, 0.665, 126), (0.72, 0.60, 126), (0.95, 0.595, 126), (1.2, 0.655, 128), (1.75, 0.61, 126)], plan: 86, 0.6),
    Arete([(-1.4, 0.655, 168), (-1.05, 0.71, 166), (-0.85, 0.62, 166), (-0.5, 0.70, 168), (-0.3, 0.625, 166), (0.02, 0.62, 168), (0.17, 0.70, 166), (0.22, 0.655, 166), (0.29, 0.68, 168), (0.44, 0.61, 166), (0.62, 0.62, 168), (0.80, 0.705, 166), (0.95, 0.63, 166), (1.4, 0.715, 168), (1.75, 0.64, 166)], plan: 86, 0.7)]
/// À gauche la pyramide, à droite la lame. Les éperons descendent vers nous et séparent les faces.
let SOMMETS = [
    Arete([(-1.42, 0.62, 47), (-1.16, 0.68, 47), (-1.0, 0.625, 46.5), (-0.84, 0.655, 47), (-0.72, 0.62, 46.5), (-0.63, 0.675, 46.5), (-0.55, 0.69, 46.5), (-0.485, 0.77, 47), (-0.40, 0.845, 47), (-0.36, 0.78, 47), (-0.315, 0.725, 47), (-0.235, 0.715, 46.5), (-0.175, 0.625, 46), (-0.09, 0.648, 46), (-0.03, 0.575, 45.5), (0.02, 0.585, 45), (0.07, 0.51, 44), (0.10, 0.38, 43)], plan: 43, 2.1),
    Arete([(-0.40, 0.845, 47), (-0.375, 0.75, 45.6), (-0.34, 0.66, 44), (-0.30, 0.57, 41.5), (-0.26, 0.45, 38), (-0.23, 0.30, 34)], plan: 43, 1.7),
    Arete([(-0.62, 0.675, 46.5), (-0.64, 0.59, 44), (-0.69, 0.49, 41), (-0.72, 0.30, 35)], plan: 43, 1.7),
    Arete([(-0.235, 0.715, 46.5), (-0.20, 0.62, 44.5), (-0.13, 0.52, 42), (-0.09, 0.32, 36)], plan: 43, 1.7),
    Arete([(-0.03, 0.575, 45.5), (0.0, 0.49, 43), (0.04, 0.30, 37)], plan: 43, 1.7),
    Arete([(-1.16, 0.68, 47), (-1.12, 0.56, 44), (-1.02, 0.30, 36)], plan: 43, 1.7),
    Arete([(-0.84, 0.655, 47), (-0.87, 0.55, 44), (-0.92, 0.30, 36)], plan: 43, 1.7),
    Arete([(0.53, 0.36, 43), (0.565, 0.50, 44), (0.605, 0.58, 45), (0.66, 0.60, 45.5), (0.70, 0.655, 46), (0.76, 0.675, 46.5), (0.83, 0.69, 47), (0.90, 0.72, 47), (0.955, 0.77, 47), (1.015, 0.86, 47), (1.045, 0.905, 47), (1.07, 0.875, 47), (1.085, 0.80, 47), (1.12, 0.715, 47), (1.21, 0.655, 46.5), (1.30, 0.70, 46.5), (1.37, 0.63, 46.5), (1.52, 0.665, 47), (1.66, 0.61, 47), (1.82, 0.655, 47), (2.1, 0.60, 47)], plan: 43, 2.1),
    Arete([(1.045, 0.905, 47), (1.06, 0.79, 45.6), (1.045, 0.69, 44.2), (1.01, 0.58, 42), (0.99, 0.45, 39), (0.97, 0.30, 35)], plan: 43, 2.4),
    Arete([(0.70, 0.655, 46), (0.685, 0.57, 44), (0.665, 0.48, 41.5), (0.655, 0.30, 36)], plan: 43, 1.7),
    Arete([(0.83, 0.69, 47), (0.82, 0.60, 44.6), (0.815, 0.51, 42), (0.78, 0.30, 36)], plan: 43, 1.7),
    Arete([(1.21, 0.655, 46.5), (1.24, 0.56, 44), (1.31, 0.30, 36)], plan: 43, 1.7),
    Arete([(1.52, 0.665, 47), (1.50, 0.55, 44), (1.55, 0.30, 36)], plan: 43, 1.7)]
let GLACIERS = [Langue([(0.93, 45.6), (0.92, 43.5), (0.90, 41), (0.885, 37)], plan: 43, large: 2.6, epaisse: 0.9), Langue([(0.755, 45), (0.745, 42.5), (0.73, 38)], plan: 43, large: 1.6, epaisse: 0.7), Langue([(-0.47, 44.8), (-0.50, 42.5), (-0.53, 39)], plan: 43, large: 1.9, epaisse: 0.7)]
let EPERONS = [
    Arete([(-1.4, 0.60, 27), (-1.15, 0.57, 26.5), (-0.98, 0.525, 26), (-0.84, 0.475, 25.5), (-0.73, 0.42, 25), (-0.6, 0.35, 24.5)], plan: 25, 2.0),
    Arete([(-1.05, 0.54, 26), (-1.0, 0.42, 22.5), (-0.93, 0.32, 20.5)], plan: 25, 1.8),
    Arete([(1.52, 0.33, 25.5), (1.66, 0.43, 26), (1.76, 0.48, 26), (1.83, 0.55, 26), (1.90, 0.60, 26), (1.955, 0.665, 26), (2.0, 0.64, 26), (2.07, 0.66, 26.3), (2.16, 0.71, 27), (2.3, 0.72, 27.5), (2.6, 0.77, 28)], plan: 25, 2.4),
    Arete([(1.955, 0.665, 26), (1.93, 0.55, 24.3), (1.87, 0.45, 22.5), (1.80, 0.33, 20.5)], plan: 25, 2.2)]

/// Les aiguilles de granite : un seul corps, que des brèches étroites découpent.
let AIGUILLES = [
    Arete([(-0.16, 0.33, 26.5), (-0.10, 0.40, 26.4), (-0.05, 0.445, 26.3), (0.0, 0.485, 26.2), (0.045, 0.515, 26.1), (0.10, 0.545, 26), (0.17, 0.53, 26.1), (0.23, 0.50, 26.2), (0.29, 0.45, 26.3), (0.36, 0.40, 26.4), (0.44, 0.32, 26.5)], plan: 25, 2.0),
    Arete([(0.07, 0.525, 26.4), (0.108, 0.578, 26.1), (0.108, 0.54, 25.6), (0.10, 0.46, 24.8), (0.085, 0.33, 23)], plan: 25, 3.0),
    Arete([(0.136, 0.565, 26.1), (0.137, 0.53, 25.6)], plan: 25, 4.4),
    Arete([(0.012, 0.50, 26.4), (0.045, 0.546, 26.1), (0.044, 0.50, 25.5), (0.03, 0.40, 24.2)], plan: 25, 3.0),
    Arete([(0.168, 0.53, 26.4), (0.196, 0.557, 26.1), (0.198, 0.51, 25.5), (0.20, 0.40, 24)], plan: 25, 3.2),
    Arete([(-0.05, 0.455, 26.4), (-0.022, 0.487, 26.2), (-0.03, 0.44, 25.6), (-0.055, 0.34, 24.2)], plan: 25, 2.8),
    Arete([(0.235, 0.49, 26.3), (0.262, 0.512, 26.1), (0.27, 0.46, 25.5), (0.29, 0.34, 23.8)], plan: 25, 2.8)]

/// La suite de l'arête où l'on se tient : elle porte le refuge, puis casse net au-dessus du vide.
let EPAULE = [
    Arete([(-1.45, 0.48, 14), (-1.15, 0.45, 14), (-0.98, 0.425, 13.9), (-0.88, 0.36, 13.8), (-0.80, 0.29, 13.7)], plan: 13, 0.9),
    Arete([(0.36, 0.30, 13.8), (0.52, 0.355, 13.8), (0.68, 0.40, 13.7), (0.80, 0.425, 13.6), (0.88, 0.452, 13.5), (0.93, 0.471, 13.3), (1.06, 0.473, 13.4), (1.13, 0.490, 13.8), (1.22, 0.515, 14.1), (1.30, 0.535, 14.3), (1.36, 0.520, 14.4), (1.395, 0.485, 14.4), (1.44, 0.41, 14.3), (1.48, 0.28, 14.2)], plan: 13, 0.5),
    Arete([(1.02, 0.472, 13.3), (1.0, 0.468, 12.95), (0.965, 0.425, 12.5), (0.92, 0.35, 11.9), (0.87, 0.25, 11)], plan: 13, 1.7),
    Arete([(1.30, 0.535, 14.3), (1.32, 0.47, 13.6), (1.29, 0.40, 12.8), (1.25, 0.28, 11.6)], plan: 13, 1.7),
    Arete([(1.16, 0.498, 13.9), (1.15, 0.43, 13.0), (1.12, 0.34, 12)], plan: 13, 0.9),
    Arete([(1.56, 0.29, 13.8), (1.66, 0.385, 13.8), (1.75, 0.435, 13.9), (1.86, 0.447, 14), (1.95, 0.425, 14), (2.03, 0.385, 14), (2.13, 0.29, 14)], plan: 13, 0.7),
    Arete([(1.86, 0.447, 14), (1.88, 0.40, 13.2), (1.85, 0.30, 12)], plan: 13, 1.6),
    Arete([(3.02, 0.28, 13.5), (3.14, 0.39, 13.6), (3.28, 0.455, 13.8), (3.5, 0.48, 14), (3.8, 0.51, 14)], plan: 13, 0.9)]

/// La neige épaisse qui coiffe l'arête, au-dessus du refuge.
let MANTEAU = [Langue([(0.55, 13.4), (0.72, 13.25), (0.86, 13.1)], plan: 13, large: 0.75, epaisse: 0.05), Langue([(1.07, 13.4), (1.16, 13.7), (1.25, 14.0), (1.33, 14.2)], plan: 13, large: 0.5, epaisse: 0.05), Langue([(1.75, 13.75), (1.86, 13.8), (1.96, 13.8)], plan: 13, large: 0.5, epaisse: 0.05)]

func sommets() -> Scene {
    let s = Scene(); s.sol = 0.5
    s.plans = [Plan(z: 6, za: 2.6, zb: 9.6, bas: 0, haut: 0.46, points: 1050), Plan(z: 13, za: 9.6, zb: 19, bas: 0.30, haut: 0.60, points: 1050), Plan(z: 25, za: 19, zb: 33, bas: 0.33, haut: 0.80, points: 1050), Plan(z: 43, za: 33, zb: 60, bas: 0.41, haut: 0.92, points: 1050), Plan(z: 86, za: 60, zb: 200, bas: 0.465, haut: 0.73, points: 1050),
        // Une écharpe de nuée, à part et au loin, que la page fait dériver : 14,8 unités de long, 3,7 de haut.
        Plan(z: 400, za: 398, zb: 406, bas: 0.55 - 5.5 * 1.15 / 400, haut: 0.55 - 1.8 * 1.15 / 400, points: 24_000, bords: (0, 14.8 * 1.15 / 400))]
    // Les chaînes lointaines, chacune plus haute et plus pâle.
    massif(s, plan: 86, x: -100 ... 128, z: 62 ... 190, pas: 0.25, aretes: LOINTAINS, creux: 12, dents: 4, tremble: 4, cotes: 0.6, pied: 74, force: 0.005, neve: 0.12, roche: 0.12, mailles: (1400, 560), graine: 41)
    // Les deux sommets, leurs éperons, et entre eux le col où passent les nuages.
    massif(s, plan: 43, x: -52 ... 80, z: 33.5 ... 52, pas: 0.09, aretes: SOMMETS, creux: 3.4, dents: 1.2, tremble: 0.8, cotes: 0.9, pied: 36.5, force: 0.009, neve: 0.05, roche: 0.10, mailles: (3000, 600), graine: 17, langues: GLACIERS)
    // Les éperons voisins, qui plongent dans la mer de nuages, et les aiguilles.
    massif(s, plan: 25, x: -31 ... 56, z: 19.3 ... 32.8, pas: 0.05, aretes: EPERONS, creux: 2.6, dents: 0.7, tremble: 0.6, cotes: 0.6, pied: 22.5, force: 0.009, neve: 0.03, roche: 0.045, mailles: (2300, 420), graine: 5)
    massif(s, plan: 25, x: -4.5 ... 10.5, z: 21.5 ... 28.5, pas: 0.03, aretes: AIGUILLES, creux: 1.5, dents: 0.4, tremble: 0.35, cotes: 0.5, pied: 22, force: 0.006, dur: 7, neve: 0.03, roche: 0.03, mailles: (560, 300), graine: 29)
    massif(s, plan: 13, x: -16 ... 43, z: 9.8 ... 17.5, pas: 0.03, aretes: EPAULE, creux: 1.5, dents: 0.16, tremble: 0.15, cotes: 0.4, pied: 12, force: 0.006, neve: 0.02, roche: 0.03, mailles: (2000, 380), graine: 23, langues: MANTEAU, replat: replat); refuge(s)
    s.pose(s.maille { $0.grille(2200, 520) { u, v in proche(mix(-9.5, 37, u), mix(2.2, 9.55, v)) } }, 2, en: .zero)
    bloc(s, BLOCS[0], sens: 1, 103); bloc(s, BLOCS[1], sens: -1, 92)
    return s
}
