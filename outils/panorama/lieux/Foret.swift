// La forêt de Fontainebleau, côté rochers : pins sylvestres, bouleaux, chaos de grès, sable, fougères, callune.
// Une unité vaut un mètre ; l'œil est à 1,6 m du sol. De gauche à droite : la lande ouverte, les premiers rochers
// dans les fougères, le chaos et ses pins, la clairière et son pin seul, la haute pinède. Au-delà, le terrain
// plonge dans une gorge d'où ne sortent que les cimes, sauf à droite, où le plateau continue.
//
// Tout ce qui pousse est fait une fois en quelques variantes, puis posé tourné, penché, à des tailles diverses.
// Les plantes qui changent avec la saison portent une teinte de convention (`foret.metal`) que la page remplace.
import Foundation
import simd

private enum Matiere { static let sol = 0, tronc = 1, aiguilles = 2, bouleau = 3, feuille = 4, gres = 5, fougere = 6, molinie = 7, callune = 8, litiere = 9, chene = 10 }
private let TRANCHES: [(z: Float, za: Float, zb: Float)] = [(6, 2.4, 9), (13, 9, 19), (25, 19, 33), (43, 33, 60), (86, 60, 230)]
private let HAUT = V3(0, 1, 0)
/// Une plante ou un rocher : ses mailles, et la matière de chacune.
private typealias Objet = [(maille: Int, matiere: Int)]

// MARK: Le terrain

private func onde(_ x: Float, _ z: Float, _ f: Float, _ g: Int) -> Float { bruit(V3(x * f, 0.37, z * f), g) }
/// Part de plateau, à l'horizon : tout à droite, et un peu à gauche ; entre les deux, la gorge.
private func plateau(_ x: Float) -> Float { max(lisse(26, 39, x), 0.72 * lisse(-17, -34, x)) }
/// Les rochers : abscisse, profondeur, hauteur du centre au-dessus du sol, bloc, taille, tour, penche.
private let ROCHERS: [(x: Float, z: Float, y: Float, bloc: Int, taille: Float, tour: Float, penche: V2)] = [
    // Le chaos : le grand bloc creusé d'alvéoles et son chapeau, un champignon, un bloc fendu, des dalles basculées.
    (13.7, 15.2, 1.30, 0, 0.88, 0.5, V2(0.05, 0)), (14.9, 15.0, 3.15, 1, 0.74, 1.9, V2(-0.10, 0.05)), (11.1, 16.0, 0.75, 9, 0.98, 2.75, V2(-0.05, 0)), (9.3, 14.0, 0.62, 3, 0.92, 0.35, V2(0.27, 0.06)),
    (6.9, 15.4, 0.95, 4, 1.0, 5.2, V2(0.04, 0)), (4.5, 14.6, 0.95, 11, 0.86, 0.7, V2(-0.16, 0.02)), (8.0, 12.9, 0.30, 7, 1.05, 2.2, V2(0.1, 0)), (12.0, 13.0, 0.24, 5, 1.15, 0.9, V2(0.22, 0.08)), (16.7, 13.9, 0.42, 3, 0.56, 3.6, V2(-0.34, 0)), (10.5, 12.2, 0.18, 6, 1.1, 1.4, V2(0, 0)), (5.7, 12.5, 0.2, 5, 0.8, 3.3, V2(0.15, 0)),
    // La lande et les fougères.
    (1.5, 14.8, 0.22, 10, 0.82, 0.3, V2(0.03, 0)), (3.0, 13.2, 0.22, 7, 0.85, 2.0, V2(0.2, 0)), (-1.6, 16.6, 0.10, 5, 0.9, 1.0, V2(0, 0)), (-7.5, 16.6, 0.10, 10, 0.55, 0.8, V2(0, 0)), (-12.5, 15.4, 0.6, 8, 0.8, 2.1, V2(0, 0)),
    // La clairière : une dalle qui affleure, un dos presque enfoui, un champignon.
    (18.9, 15.6, 0.16, 3, 0.86, 0.15, V2(-0.13, 0.05)), (20.3, 14.4, -0.02, 6, 1.0, 2.0, V2(0, 0)), (23.6, 14.6, 0.10, 10, 0.62, 1.6, V2(0.06, 0)), (29.9, 15.0, 0.78, 8, 0.88, 2.8, V2(0.05, 0)), (36, 14.5, 0.8, 4, 0.9, 1.1, V2(0, 0)),
    // Sur la crête du premier plan, à demi enterrés.
    (13.5, 7.9, 0.0, 7, 0.52, 1.9, V2(0.18, 0)), (14.4, 8.1, -0.02, 6, 0.55, 0.4, V2(0, 0)), (1.6, 8.0, -0.06, 10, 0.30, 2.4, V2(0, 0)), (18.8, 8.0, -0.03, 5, 0.50, 2.2, V2(0.12, 0)), (19.5, 8.1, -0.06, 6, 0.45, 1.2, V2(0, 0)),
    // Le second rang.
    (17.8, 27.0, 1.2, 0, 1.0, 2.2, V2(0, 0)), (21.4, 28.2, 0.9, 9, 1.05, 0.6, V2(0, 0)), (13.0, 28.5, 1.6, 2, 1.15, 1.7, V2(0.05, 0)), (8.6, 27.0, 0.9, 0, 0.92, 3.9, V2(-0.05, 0)), (3.6, 28.0, 0.8, 4, 0.95, 2.0, V2(0, 0)), (-0.4, 29.0, 0.7, 8, 1.1, 0.4, V2(0, 0)), (-5.5, 29.4, 0.35, 3, 1.0, 1.2, V2(0.12, 0)), (-14.5, 28.6, 0.5, 9, 1.0, 2.5, V2(0, 0)), (25.0, 27.6, 0.4, 10, 1.0, 1.3, V2(0, 0)), (40, 28, 0.8, 4, 1, 3.0, V2(0, 0))]
/// Le sable remonté au pied des rochers.
private func talus(_ x: Float, _ z: Float) -> Float {
    var y: Float = 0
    for r in ROCHERS { let l = (r.bloc > 4 && r.bloc < 8 ? 1.0 : 2.1) * r.taille, dx = x - r.x, dz = z - r.z; if abs(dx) < 2 * l && abs(dz) < 2 * l { let d = (dx * dx + dz * dz) / (l * l); y = max(y, 0.13 * l * exp(-d * d)) } }
    return y * (1 + 0.8 * onde(x, z, 1.3, 13))
}
private func cloche(_ x: Float, _ c: Float, _ l: Float) -> Float { let d = (x - c) / l; return exp(-d * d) }
/// Là où les aiguilles passent la crête : au pied des vieux fûts, et sur la lande.
private func langue(_ x: Float) -> Float { max(cloche(x, 8.6, 1.5), cloche(x, 25.3, 2.0), 0.8 * cloche(x, -3.6, 1.7), 0.6 * cloche(x, 31.5, 1.6)) }
/// Hauteur du sol. Une crête ferme chaque plan et cache le pied du suivant ; celle du premier monte et descend. Chacune
/// retombe vite derrière elle : le plan suivant, qui commence là, ne doit pas naître sous terre.
private func relief(_ x: Float, _ z: Float) -> Float {
    let bosse = { (c: Float, l: Float, chute: Float, g: Int) -> Float in let m = c * (1 + 0.07 * onde(x, 0, 0.16, g)); return cloche(z, m, z < m ? l : chute) }
    var y = -1.74 + (0.05 + 0.08 * lisse(8, 11, z)) * onde(x, z, 0.21, 1) + 0.05 * onde(x, z, 0.8, 2)
    let crete = 0.36 + 0.34 * cloche(x, 8.0, 2.1) + 0.24 * cloche(x, -4, 2.8) + 0.08 * cloche(x, 13.9, 1.3) + 0.20 * cloche(x, 18.9, 1.5) + 0.38 * cloche(x, 25.6, 3.0) + 0.28 * cloche(x, 33, 3) + 0.06 * onde(x, 0, 0.55, 12)
    y += crete * bosse(8.0, 1.0, 0.45, 3) - 0.10 * bosse(10.8, 1.2, 1.4, 4)
    y += (0.52 + 0.2 * onde(x, 0, 0.11, 5)) * bosse(17, 2.2, 0.8, 6) - 0.45 * bosse(21, 1.6, 2, 7)
    y += (0.75 + 0.5 * onde(x, 0, 0.07, 8)) * bosse(30.2, 3.2, 1.1, 9)
    let fond = 1 - plateau(x)
    y -= 11.5 * fond * lisse(32.5, 47, z)
    y += lisse(66, 160, z) * (9.5 * fond + 5) - lisse(55, 72, z) * 6 * (1 - fond) + lisse(60, 90, z) * 5 * onde(x, z, 0.015, 10) + lisse(165, 205, z) * 9
    return z < 34 ? y + talus(x, z) : y
}
/// Part de sable nu : le sentier, large, qui longe tout le voyage ; la clairière ; les coulées entre les rochers.
private func sable(_ x: Float, _ z: Float) -> Float {
    let trace = lisse(8.9, 8.1, z + 0.85 * langue(x) + 0.55 * onde(x, 1, 0.4, 21) + 0.45 * onde(x, z, 1.1, 23) + 0.25 * onde(x, z, 3.1, 22))
    let bord = x + 1.8 * onde(x, z, 0.55, 27) // les lisières ondulent, et la clairière s'ouvre vers le fond
    let clairiere = lisse(12.5, 15, bord - 0.35 * (z - 13)) * lisse(25.8, 24.2, bord - 0.35 * (z - 13)) * lisse(21, 18.6, z + onde(x, z, 0.5, 26)), chaos = lisse(3.2, 6.2, bord + 0.3 * (z - 13)) * lisse(17, 14, x) * lisse(8.5, 10, z) * lisse(40, 32, z) * 0.75
    return min(1, max(max(trace, clairiere), chaos * (0.6 + onde(x, z, 0.35, 24))))
}
/// Le modelé du sable de devant, en mètres : piétiné, et creusé de rigoles qui descendent de la crête.
private func foulee(_ x: Float, _ z: Float) -> Float {
    let pas = max(0, bruit(V3(x * 3.1, 0.7, z * 2.6), 60) - 0.12), pas2 = max(0, bruit(V3(x * 4.3, 5.7, z * 3.7), 61) - 0.2)
    let rigole = pow(max(0, 1 - 2.8 * abs(bruit(V3(x * 0.85 + 0.9 * onde(x, z, 0.7, 62), 2.1, z * 0.22), 63))), 2) * lisse(-0.1, 0.3, onde(x, z, 0.28, 64))
    return -0.055 * pas - 0.045 * pas2 - 0.016 * rigole
}

// MARK: Outils de forme

/// La surface f = 0, maillée au pas donné : un sommet par case traversée, une face par arête traversée.
private func surface(_ a: V3, _ b: V3, pas: Float, _ f: @escaping (V3) -> Float) -> Maille {
    let nx = Int((b.x - a.x) / pas) + 2, ny = Int((b.y - a.y) / pas) + 2, nz = Int((b.z - a.z) / pas) + 2, l = nx, c = nx * ny
    var v = [Float](repeating: 0, count: c * nz), m = Maille(), place = [UInt32](repeating: 0, count: c * nz)
    v.withUnsafeMutableBufferPointer { t in let t = t; DispatchQueue.concurrentPerform(iterations: nz) { k in for j in 0..<ny { for i in 0..<nx { t[k * c + j * l + i] = f(a + pas * V3(Float(i), Float(j), Float(k))) } } } }
    let pasDe = [1, l, c], axes = [V3(1, 0, 0), V3(0, 1, 0), V3(0, 0, 1)]
    for k in 0..<(nz - 1) { for j in 0..<(ny - 1) { for i in 0..<(nx - 1) { let o = k * c + j * l + i; var s = V3.zero, n = V3.zero, t: Float = 0
        for e in 0..<3 { let (d1, d2) = (pasDe[(e + 1) % 3], pasDe[(e + 2) % 3])
            for q in 0..<4 { let p = o + (q & 1) * d1 + (q >> 1) * d2, u = v[p], w = v[p + pasDe[e]]; n[e] += w - u
                if (u < 0) != (w < 0) { s += Float(q & 1) * axes[(e + 1) % 3] + Float(q >> 1) * axes[(e + 2) % 3] + u / (u - w) * axes[e]; t += 1 } } }
        if t > 0 { place[o] = m.point(a + pas * (V3(Float(i), Float(j), Float(k)) + s / t), simd_normalize(n)) } } } }
    for k in 1..<(nz - 1) { for j in 1..<(ny - 1) { for i in 1..<(nx - 1) { let o = k * c + j * l + i
        for e in 0..<3 where (v[o] < 0) != (v[o + pasDe[e]] < 0) { let (d1, d2) = (pasDe[(e + 1) % 3], pasDe[(e + 2) % 3]), q = [place[o], place[o - d1], place[o - d1 - d2], place[o - d2]]; m.indices += [q[0], q[1], q[2], q[0], q[2], q[3]] } } } }
    return m
}
private func doux(_ a: Float, _ b: Float, _ k: Float) -> Float { let h = max(k - abs(a - b), 0) / k; return max(a, b) + h * h * k * 0.25 }
/// Un repère dont le premier axe est `d`.
private func repere(_ d: V3) -> (V3, V3) { let a = simd_normalize(simd_cross(d, abs(d.y) < 0.9 ? HAUT : V3(1, 0, 0))); return (a, simd_cross(a, d)) }
private func autour(_ a: Float) -> V3 { V3(cos(a), 0, sin(a)) }

// MARK: Le pin sylvestre

private struct Pin { var haut: Float, rayon: Float, cime: Float, large: Float, branches: Int, bouquets: Float = 1, pousses: Int, aiguilles: Int, fin: Float, long: Float, cotes: Int = 12, jeune = false, plat: Float = 0.5, penche: Float = 0.03, tors: Float = 1, moignons: Int = 9 }

/// Une pousse : un court rameau hérissé d'aiguilles tournées vers l'avant.
private func pousse(_ m: inout Maille, _ p: V3, _ d: V3, _ q: Pin, _ h: inout Hasard) {
    let (a, b) = repere(d), l = h.de(0.09, 0.17)
    for _ in 0..<q.aiguilles { let t = h.de(0.05, 1), w = h.de(0, 6.2832), s = a * cos(w) + b * sin(w), u = simd_normalize(d * h.de(0.35, 1.1) + s), o = p + d * (l * t), c = simd_normalize(simd_cross(u, V3(h.de(-1, 1), h.de(-1, 1), h.de(-1, 1)))) * (q.fin * 0.5)
        m.triangle(o - c, o + c, o + u * (q.long * h.de(0.75, 1.2)), V2(0, 0), V2(0, 0), V2(1, 0)) }
}
/// Le bois et les aiguilles d'un pin. Fût nu, moignons, puis quelques grosses branches tordues qui portent des
/// plateaux de touffes ; `jeune` : garni jusqu'en bas, en cône.
private func pin(_ graine: Int, _ q: Pin) -> (Maille, Maille) {
    var h = Hasard(graine), bois = Maille(), vert = Maille(); let H = q.haut, n = 30, cap = h.de(0, 6.28)
    let axe = (0...n).map { i -> V3 in let y = H * Float(i) / Float(n), t = y / H, w = 0.011 * H * q.tors
        return V3(w * (bruit(V3(y * 0.35, 1.5, 0), graine) + 2.2 * t * t * bruit(V3(y * 0.5, 7.5, 0), graine)), y, w * (bruit(V3(y * 0.35, 3.5, 0), graine) + 2.2 * t * t * bruit(V3(y * 0.5, 9.5, 0), graine))) + autour(cap) * (q.penche * y * (0.5 + 0.5 * t)) }
    let grosseur = { (y: Float) -> Float in q.rayon * (max(0.10, 1 - 0.86 * pow(y / H, 1.15)) + 0.55 * exp(-y / (1.6 * q.rayon))) }
    let place = { (y: Float) -> V3 in let u = min(max(y / H, 0), 0.9999) * Float(n), i = Int(u); return mix(axe[i], axe[i + 1], u - Float(i)) }
    var pied = [axe[0] - V3(0, 0.5, 0)], tailles = [grosseur(0) * 1.15]
    for i in 0..<8 { let y = 0.9 * q.rayon * Float(i) / 2; pied.append(place(y)); tailles.append(grosseur(y)) }
    for p in axe.dropFirst() where p.y > pied.last!.y + 0.1 { pied.append(p); tailles.append(grosseur(p.y)) }
    bois.tube(pied, tailles, cotes: q.cotes)

    let bouquet = { (m: inout Maille, h: inout Hasard, c: V3, d: V3, taille: Float) in
        let r = 0.30 * taille * h.de(0.8, 1.25)
        for _ in 0..<Int(Float(q.pousses) * h.de(0.7, 1.3) * taille) { let a = h.de(0, 6.2832), e = h.de(-0.15, 1.5), o = V3(cos(a) * cos(e), q.plat * sin(e) * 1.25, sin(a) * cos(e)) * h.de(0.35, 1).squareRoot()
            pousse(&m, c + o * r, simd_normalize(o * V3(1, 1.2, 1) + V3(0, 0.45, 0) + d * 0.35), q, &h) } }
    var tour = h.de(0, 6.28)
    for i in 0..<q.branches { let f = Float(i) / Float(max(1, q.branches - 1)), y = min(H * 0.985, H * (q.cime + (1 - q.cime) * pow(f, 0.8)) + h.de(-0.25, 0.25)); tour += 2.4 + h.de(-0.7, 0.7)
        let galbe = q.jeune ? 1.02 - 0.86 * f : (0.62 + 0.75 * f - 1.02 * f * f) * 1.35
        let L = max(0.35, q.large * galbe * h.de(q.jeune ? 0.8 : 0.5, 1.18)), pas = 9
        var d = simd_normalize(autour(tour) + V3(0, q.jeune ? 0.35 + 0.8 * f : h.de(-0.25, 0.15) + 1.5 * f * f, 0)), p = place(y), chemin = [p], rayons = [min(grosseur(y) * 0.55, 0.018 + 0.021 * L)]
        for k in 1...pas { let t = Float(k) / Float(pas); d = simd_normalize(d + q.tors * 0.26 * V3(h.normale(), h.normale() * 0.7, h.normale()) + V3(0, (q.jeune ? 0.05 : 0.14) * t * (1 - f), 0)); p += d * (L / Float(pas)); chemin.append(p); rayons.append(rayons[0] * (1 - 0.8 * t)) }
        bois.tube(chemin, rayons, cotes: max(4, q.cotes / 2))
        var cote: Float = h.pile(0.5) ? 1 : -1
        let cadence = max(2, Int((L * 2.3 * q.bouquets).rounded())), debut: Float = q.jeune ? 0.15 : 0.42
        for j in 0...cadence { let t = debut + (1 - debut) * Float(j) / Float(cadence), u = min(t, 0.999) * Float(pas), k = Int(u), o = mix(chemin[k], chemin[k + 1], u - Float(k)), av = simd_normalize(chemin[k + 1] - chemin[k]); cote = -cote
            if j == cadence { bouquet(&vert, &h, o, av, 1.1); continue }
            let l = (0.22 + 0.32 * L * (1.15 - t)) * h.de(0.6, 1.15), s = simd_normalize(simd_cross(HAUT, av)) * cote
            var e = simd_normalize(s * h.de(0.8, 1.2) + av * h.de(0.4, 1.1) + V3(0, h.de(0, 0.45), 0)), r = o, rameau = [o]
            for _ in 0..<4 { e = simd_normalize(e + 0.22 * V3(h.normale(), 0.6 * h.normale() + 0.5, h.normale())); r += e * (l / 4); rameau.append(r) }
            bois.tube(rameau, [0.013, 0.011, 0.009, 0.007, 0.005].map { $0 * (0.7 + 0.35 * L.squareRoot()) }, cotes: 3)
            bouquet(&vert, &h, r, e, h.de(0.75, 1.15)); if l > 0.55 { bouquet(&vert, &h, rameau[2] + V3(0, 0.05, 0), e, 0.75) } } }
    for _ in 0..<q.moignons { let y = H * h.de(0.16, q.cime * 1.06), a = h.de(0, 6.28), l = h.de(0.08, 0.5) * (h.pile(0.3) ? 2.4 : 1), o = place(y); var d = simd_normalize(autour(a) + V3(0, h.de(-0.35, 0.2), 0)), p = o + d * (grosseur(y) * 0.6), c = [p]
        for _ in 0..<3 { d = simd_normalize(d + 0.25 * V3(h.normale(), h.normale(), h.normale())); p += d * (grosseur(y) * 0.2 + l / 3); c.append(p) }; bois.tube(c, [0.028, 0.02, 0.014, 0.008].map { $0 * h.de(0.7, 1.2) }, cotes: 5) }
    return (bois, vert)
}
/// Le bas d'un vieux fût vu de tout près : de vraies plaques d'écorce, séparées de crevasses, et les racines.
private func fut(_ graine: Int, rayon: Float, haut: Float) -> Maille {
    var m = Maille(); let nu = 420, nv = 1500
    m.grille(nu, nv) { u, v in let a = u * 2 * .pi, y = haut * v - 0.35, s = V2(cos(a), sin(a)), g = Float(graine) * 7.3
        let racine = exp(-max(y, 0) / 0.30) * (0.60 + 0.34 * bruit(V3(s.x * 1.6 + g, 0, s.y * 1.6), 3) + 0.16 * bruit(V3(s.x * 3.4 + g, 0, s.y * 3.4), 4)), r = rayon * (1 - 0.035 * y + racine)
        var q = V3(s.x * rayon * 13 + g, y * 2.7, s.y * rayon * 13); q += 0.75 * V3(bruit(q * 0.55, 5), bruit(q * 0.5, 6), bruit(q * 0.55, 7)) + 0.22 * V3(bruit(q * V3(2, 5, 2), 15), 0, bruit(q * V3(2, 5, 2), 16))
        let c = fentes(q), plaque = min(1, c / 0.42), e = 0.021 * (1 - pow(1 - plaque, 2)) + 0.006 * min(1, fentes(q * V3(1.9, 4.2, 1.9) + 3) / 0.25) + 0.004 * fbm(q * V3(2, 6, 2), 2, 8) + 0.012 * bruit(V3(s.x * 2 + g, y * 1.4, s.y * 2), 9)
        let d = r + e * rayon / 0.2; return V3(d * s.x + 0.05 * bruit(V3(y * 0.5, g, 0)), y, d * s.y + 0.05 * bruit(V3(y * 0.5, g, 5))) }
    return m
}
/// Distance aux bords d'un pavage de cellules : 0 dans la fente.
private func fentes(_ p: V3) -> Float {
    let i = p.rounded(.down), f = p - i; var a: Float = 9, b: Float = 9
    for x in -1...1 { for y in -1...1 { for z in -1...1 { let c = V3(Float(x), Float(y), Float(z)), g = i + c, s = V3(fract(sin(simd_dot(g, V3(127.1, 311.7, 74.7))) * 43758.55), fract(sin(simd_dot(g, V3(269.5, 183.3, 246.1))) * 43758.55), fract(sin(simd_dot(g, V3(113.5, 271.9, 124.6))) * 43758.55)), d = simd_length(c + s - f)
        if d < a { b = a; a = d } else { b = min(b, d) } } } }
    return b - a
}

// MARK: Les feuillus

/// Un bouleau : fût blanc élancé, branches montantes d'où pendent de longs rameaux fins. Bois et feuilles.
private func bouleau(_ graine: Int, haut H: Float, rayon R: Float, branches: Int, rameaux: Int, feuilles: Int, feuille: Float) -> (Maille, Maille) {
    var h = Hasard(graine), bois = Maille(), vert = Maille(); let n = 22, cap = h.de(0, 6.28), pente = h.de(0.02, 0.09)
    let axe = (0...n).map { i -> V3 in let y = H * Float(i) / Float(n), t = y / H; return autour(cap) * (pente * y * (1.2 - 0.7 * t)) + V3(0.018 * H * bruit(V3(y * 0.3, 2.5, 0), graine), y, 0.018 * H * bruit(V3(y * 0.3, 5.5, 0), graine)) }
    let grosseur = { (y: Float) -> Float in R * (max(0.05, 1 - 0.95 * y / H) + 0.45 * exp(-y / (2.2 * R))) }
    bois.tube([axe[0] - V3(0, 0.4, 0)] + axe, [grosseur(0) * 1.2] + axe.map { grosseur($0.y) }, cotes: 14)
    var tour = h.de(0, 6.28)
    for i in 0..<branches { let f = Float(i) / Float(branches), y = H * (0.24 + 0.74 * f), u = y / H * Float(n), k = Int(u), o = mix(axe[k], axe[min(n, k + 1)], u - Float(k)); tour += 2.4 + h.de(-0.6, 0.6)
        let L = H * (0.27 - 0.20 * f) * h.de(0.6, 1.15), pas = 7
        var d = simd_normalize(autour(tour) + V3(0, h.de(0.7, 1.3) + 0.5 * f, 0)), p = o, c = [o]
        for j in 1...pas { d = simd_normalize(d + 0.13 * V3(h.normale(), h.normale(), h.normale()) - V3(0, 0.16 * Float(j) / Float(pas), 0)); p += d * (L / Float(pas)); c.append(p) }
        let r0 = min(grosseur(y) * 0.5, 0.012 * L + 0.006); bois.tube(c, (0...pas).map { r0 * (1 - 0.82 * Float($0) / Float(pas)) }, cotes: 5)
        for _ in 0..<rameaux { let t = h.de(0.22, 1) * Float(pas) * 0.999, k = Int(t), l = h.de(0.35, 0.95) * (0.35 + 0.1 * L); var r = mix(c[k], c[k + 1], t - Float(k)), e = simd_normalize(simd_normalize(c[k + 1] - c[k]) + 0.8 * V3(h.normale(), 0.3 * h.normale(), h.normale())), q = [r]
            for _ in 0..<5 { e = simd_normalize(e - V3(0, 0.42, 0) + 0.12 * V3(h.normale(), h.normale(), h.normale())); r += e * (l / 5); q.append(r) }
            bois.tube(q, [0.0042, 0.0036, 0.003, 0.0025, 0.002, 0.0016], cotes: 3)
            for _ in 0..<feuilles { let t = h.de(0.1, 1) * 4.999, k = Int(t); let o = mix(q[k], q[k + 1], t - Float(k)); limbe(&vert, o, simd_normalize(V3(h.normale(), h.normale() - 1.1, h.normale())), feuille * h.de(0.7, 1.2), 0.42, &h) } } }
    return (bois, vert)
}
/// Une feuille en losange, au bout d'un court pétiole, pliée le long de sa nervure.
private func limbe(_ m: inout Maille, _ o: V3, _ d: V3, _ l: Float, _ large: Float, _ h: inout Hasard) {
    let (a, b) = repere(d), w = h.de(0, 6.28), s = (a * cos(w) + b * sin(w)) * (l * large), n = simd_normalize(simd_cross(d, s)) * (l * 0.10), p = o + d * (l * 0.3), c = p + d * (l * 0.4), t = p + d * l
    m.triangle(p, c + s + n, t, V2(0, 0), V2(0.5, 1), V2(1, 0)); m.triangle(p, t, c - s + n, V2(0, 0), V2(1, 0), V2(0.5, 1))
}
/// Un jeune chêne ou un hêtre bas, buissonnant.
private func arbuste(_ graine: Int, haut H: Float, tiges: Int, feuilles: Int) -> (Maille, Maille) {
    var h = Hasard(graine), bois = Maille(), vert = Maille()
    for _ in 0..<tiges { var d = simd_normalize(V3(h.normale() * 0.35, 1, h.normale() * 0.35)), p = V3(h.normale() * 0.08, -0.1, h.normale() * 0.08), c = [p]; let L = H * h.de(0.7, 1.1)
        for _ in 0..<9 { d = simd_normalize(d + 0.16 * V3(h.normale(), h.normale() * 0.5 + 0.12, h.normale())); p += d * (L / 9); c.append(p) }; bois.tube(c, (0...9).map { 0.013 * H * (1 - 0.88 * Float($0) / 9) }, cotes: 6)
        for _ in 0..<16 { let t = h.de(0.22, 1) * 8.999, k = Int(t); var r = mix(c[k], c[k + 1], t - Float(k)), e = simd_normalize(autour(h.de(0, 6.28)) + V3(0, h.de(0, 0.8), 0)), q = [r]; let l = H * h.de(0.13, 0.32) * (1.15 - t / 11)
            for _ in 0..<5 { e = simd_normalize(e + 0.2 * V3(h.normale(), h.normale(), h.normale())); r += e * (l / 5); q.append(r) }; bois.tube(q, [0.007, 0.006, 0.005, 0.004, 0.003, 0.002].map { $0 * H * 0.5 }, cotes: 3)
            for _ in 0..<feuilles { let t = h.de(0.15, 1) * 4.999, k = Int(t); limbe(&vert, mix(q[k], q[k + 1], t - Float(k)) + 0.05 * V3(h.normale(), h.normale(), h.normale()), simd_normalize(V3(h.normale(), h.normale() * 0.35 + 0.1, h.normale())), h.de(0.05, 0.085), 0.34, &h) } } }
    return (bois, vert)
}

// MARK: Le sol vivant

/// Une fronde de fougère aigle : une tige nue et droite, puis un limbe triangulaire, trois fois divisé, qui s'étale
/// presque à plat et dont la pointe retombe. `long` : tige et limbe.
private func fronde(_ graine: Int, long L0: Float, fine: Int) -> Maille {
    var h = Hasard(graine), m = Maille(); let n = 30, ouvre = h.de(0.44, 0.54), plat = h.de(1.0, 1.45), pente = h.de(0.04, 0.22); var p = V3.zero, axe = [p]
    for i in 0..<n { let t = Float(i) / Float(n), a = pente + plat * lisse(ouvre - 0.16, ouvre + 0.20, t) + 0.55 * lisse(0.70, 1, t); p += V3(sin(a), cos(a), 0.14 * bruit(V3(t * 3, 1, 0), graine)) * (L0 / Float(n)); axe.append(p) }
    m.tube(axe, (0...n).map { 0.0032 * L0 * (1 - 0.82 * Float($0) / Float(n)) }, cotes: 4)
    let paires = 15
    for i in 0..<paires { let s = Float(i) / Float(paires), t = (ouvre + (1 - ouvre) * pow(s, 0.86)) * Float(n) * 0.999, k = Int(t), o = mix(axe[k], axe[k + 1], t - Float(k)), av = simd_normalize(axe[k + 1] - axe[k]), dessus = simd_normalize(simd_cross(V3(0, 0, 1), av))
        for cote: Float in [-1, 1] { let L = 0.235 * L0 * pow(1 - s, 0.95) * h.de(0.84, 1.1) + 0.010; var d = simd_normalize(V3(0, 0, cote) + av * h.de(0.28, 0.48) + dessus * h.de(-0.08, 0.26)), q = o, c = [q]; let pas = 6
            for _ in 0..<pas { d = simd_normalize(d + av * 0.03 - V3(0, 0.075, 0) + 0.035 * V3(h.normale(), h.normale(), h.normale())); q += d * (L / Float(pas)); c.append(q) }
            m.tube(c, (0...pas).map { 0.0014 * (1 - 0.75 * Float($0) / Float(pas)) }, cotes: 3)
            let folioles = max(3, Int(L * Float(fine)))
            for j in 0..<folioles { let w = (Float(j) + 0.7) / Float(folioles), u = w * Float(pas) * 0.999, k = Int(u), b = mix(c[k], c[k + 1], u - Float(k)), da = simd_normalize(c[k + 1] - c[k]), lat = simd_normalize(simd_cross(dessus, da))
                for bord: Float in [-1, 1] { let l = (0.21 * L * pow(1 - w, 0.75) + 0.008) * h.de(0.85, 1.12), e = simd_normalize(lat * bord + da * 0.42 + dessus * h.de(-0.28, 0.12)), large = da * (0.40 * L / Float(folioles) + 0.0012), z = dessus * (l * 0.06)
                    let pointe = b + e * l, milieu = b + e * (l * 0.5) + z
                    m.triangle(b - large * 0.8, milieu - large, pointe, V2(0, s), V2(0.5, s), V2(1, s)); m.triangle(b - large * 0.8, pointe, b + large * 0.8, V2(0, s), V2(1, s), V2(0, s)); m.triangle(b + large * 0.8, pointe, milieu + large, V2(0, s), V2(1, s), V2(0.5, s)) } } } }
    return m
}
/// Une touffe de molinie : des brins en arc, et quelques chaumes qui montent plus haut.
private func touffe(_ graine: Int, brins: Int, long: Float, chaumes: Int) -> Maille {
    var h = Hasard(graine), m = Maille()
    for i in 0..<(brins + chaumes) { let chaume = i >= brins, a = h.de(0, 6.28), o = autour(h.de(0, 6.28)) * (0.10 * long * 1.6 * h.de(0, 1).squareRoot()), L = chaume ? long * h.de(1.2, 1.75) : long * h.de(0.45, 1.1), n = 6
        var d = simd_normalize(autour(a) * (chaume ? h.de(0.02, 0.22) : h.de(0.12, 0.75)) + HAUT), p = o - V3(0, 0.03, 0), g = simd_normalize(simd_cross(d, HAUT + 0.01 * autour(a + 1))); let chute = chaume ? h.de(0.01, 0.06) : h.de(0.10, 0.36); let e = 0.0035 * (chaume ? 0.45 : h.de(0.7, 1.2))
        for k in 0..<n { let t = Float(k) / Float(n), q = p + d * (L / Float(n)), w0 = g * (e * (1 - 0.85 * t * t)), t1 = Float(k + 1) / Float(n), w1 = g * (e * (1 - 0.85 * t1 * t1))
            m.triangle(p - w0, p + w0, q + w1, V2(t, 0), V2(t, 1), V2(t1, 1)); m.triangle(p - w0, q + w1, q - w1, V2(t, 0), V2(t1, 1), V2(t1, 0)); p = q; d = simd_normalize(d - V3(0, chute, 0) + autour(a) * (0.35 * chute)); g = simd_normalize(simd_cross(d, HAUT + 0.01 * autour(a + 1))) }
        if chaume { for _ in 0..<14 { let q = p - d * h.de(0, 0.22 * L), u = simd_normalize(d + 0.4 * V3(h.normale(), h.normale(), h.normale())); let c = g * 0.0022; m.triangle(q - c, q + c, q + u * h.de(0.02, 0.05), V2(1, 0), V2(1, 1), V2(1, 0.5)) } } }
    return m
}
/// Un pied de callune : des tiges raides, serrées, couvertes de feuilles minuscules et, en haut, de fleurs (uv.x).
private func bruyere(_ graine: Int, haut H: Float, large: Float, tiges: Int) -> Maille {
    var h = Hasard(graine), m = Maille()
    for _ in 0..<tiges { let a = h.de(0, 6.28), r = h.de(0, 1).squareRoot(), l = H * h.de(0.62, 1.08) * (1 - 0.35 * r * r); var p = autour(a) * (r * large * 0.45), d = simd_normalize(autour(a) * (0.75 * r) + HAUT + 0.12 * V3(h.normale(), 0, h.normale()))
        for k in 0..<9 { let t = Float(k) / 9, q = p + d * (l / 9), (s, b) = repere(d); m.triangle(p - s * 0.0022, p + s * 0.0022, q, V2(t * 0.5, 0), V2(t * 0.5, 0), V2(t * 0.5, 0))
            if t > 0.15 { for _ in 0..<6 { let w = h.de(0, 6.28), e = simd_normalize(d * h.de(0.5, 1.3) + s * cos(w) + b * sin(w)), o = mix(p, q, h.de(0, 1)), c = simd_normalize(simd_cross(e, d)) * 0.0035; m.triangle(o - c, o + c, o + e * h.de(0.014, 0.034), V2(t, 0), V2(t, 0), V2(t, 1)) } }
            p = q; d = simd_normalize(d + 0.16 * V3(h.normale(), h.normale() * 0.5 + 0.25, h.normale())) } }
    return m
}
/// Une jonchée d'aiguilles tombées, par paires, avec quelques brindilles et des cônes.
private func jonchee(_ graine: Int, _ nombre: Int, cones: Int) -> Maille {
    var h = Hasard(graine), m = Maille()
    for i in 0..<nombre { let o = autour(h.de(0, 6.28)) * (1.1 * h.de(0, 1)) + V3(0, h.de(0.002, 0.012), 0), brin = i % 170 == 0
        if brin { let a = h.de(0, 6.28), l = h.de(0.03, 0.08); m.tube([o, o + autour(a) * l + V3(0, 0.008, 0), o + autour(a + 0.3) * (1.8 * l)], [0.003, 0.0026, 0.0012], cotes: 4); continue }
        let a = h.de(0, 6.28), l = h.de(0.04, 0.065); for e: Float in [0, h.de(0.06, 0.35)] { let u = autour(a + e) + V3(0, h.de(-0.02, 0.10), 0), c = simd_normalize(simd_cross(u, HAUT)) * 0.0011; m.triangle(o - c, o + c, o + u * l, V2(0, 1), V2(0, 1), V2(1, 1)) } }
    for _ in 0..<cones { let o = autour(h.de(0, 6.28)) * h.de(0, 0.5) + V3(0, 0.014, 0), u = autour(h.de(0, 6.28)), v = simd_normalize(simd_cross(u, HAUT))
        for k in 0..<60 { let t = Float(k) / 60, w = Float(k) * 2.4, r = 0.017 * sin(.pi * min(1, 0.12 + t * 0.95)), s = v * cos(w) + HAUT * sin(w), b = o + u * (0.045 * (t - 0.5)), g = simd_normalize(simd_cross(s, u)) * 0.006; m.triangle(b + s * (r * 0.4) - g, b + s * (r * 0.4) + g, b + s * r + u * 0.007, V2(0, 0), V2(0, 0), V2(1, 0)) } }
    return m
}

// MARK: Le grès

/// Un bloc de grès de demi-dimensions `d` : un cube que l'eau et le vent ont arrondi, coupé net par endroits,
/// creusé de lits, fendu, évidé sous son bord. `dome` : de la boîte au dos rond ; `ouvert` : largeur d'une vraie
/// fracture, dont les deux moitiés ont joué ; `biais` : ce que le dessus penche.
private func gres(_ graine: Int, _ d: V3, coupes: Int = 4, fentes joints: Int = 1, auvent: Float = 0.25, rond: Float = 0.62, alveoles: Float = 0, dome: Float = 0, ouvert: Float = 0, biais: Float = 0, pas: Float) -> Maille {
    var h = Hasard(graine); let m = min(d.x, d.y, d.z), r = rond * m
    let plans: [(V3, Float, Float)] = (0..<coupes).map { _ in let a = h.de(0, 6.28), n = simd_normalize(V3(cos(a), h.de(-0.30, 0.42), sin(a))); return (n, simd_dot(abs(n), d) * h.de(0.60, 0.84), h.de(0.05, 0.30) * m) }
    let cassures: [(V3, Float, Float)] = (0..<joints).map { _ in let a = h.de(0, 3.14); return (simd_normalize(V3(cos(a), h.de(-0.25, 0.25), sin(a))), h.de(-0.4, 0.4) * m, h.de(0.02, 0.05)) }
    let lit = h.de(0.9, 1.6), s = h.de(0, 50)
    let marge = V3(0.25, 0.25 + abs(biais) * d.x, 0.25)
    return surface(-1.22 * d - marge, 1.22 * d + marge, pas: pas) { a in
        // La fracture : les deux moitiés s'écartent, et l'une a glissé.
        var o = a; let faille = o.x + 0.35 * o.z + 0.22 * o.y + 0.10 * bruit(o * 0.9 + s, 14); if ouvert > 0 && faille > 0 { o.y += 0.16 * m; o.x -= 0.05 }
        var p = o + 0.20 * m * V3(bruit(o * (0.55 / m) + s, 1), 0.7 * bruit(o * (0.55 / m) + s, 2), bruit(o * (0.55 / m) + s, 3))
        let t = p.y / d.y, creux = 1 + auvent * lisse(0.15, -0.75, t) * (0.65 + 0.7 * bruit(o * (0.5 / m) + s, 4)) + 0.10 * lisse(0.3, 1, t); p.x *= creux; p.z *= creux; p.y -= biais * p.x * lisse(-0.6, 0.4, t)
        let q = abs(p) - d + r; var e = simd_length(simd_max(q, .zero)) + min(max(q.x, q.y, q.z), 0) - r
        if dome > 0 { let u = simd_abs(p / d); e = mix(e, (pow(pow(u.x, 2.4) + pow(u.y, 2.4) + pow(u.z, 2.4), 1 / 2.4) - 1) * m, dome) }
        if e > 0.6 { return e }
        if ouvert > 0 { e = doux(e, ouvert * (1 + 0.5 * t) - abs(faille), 0.08) }
        for (n, c, k) in plans { e = doux(e, simd_dot(p, n) - c, k) }
        // Les lits du grès : des rainures presque horizontales, qui s'effacent par places.
        let y = o.y * lit + 0.25 * bruit(o * 0.5 + s, 5), rainure = pow(max(0, 1 - 5 * abs(bruit(V3(o.x * 0.12, y, o.z * 0.12) + s, 6))), 2)
        e += 0.07 * m.squareRoot() * rainure * lisse(-0.1, 0.45, bruit(o * 0.45 + s, 7) + 0.25)
        e -= 0.085 * m * fbm(o * (1.25 / m.squareRoot()) + s, 3, 11) + 0.018 * fbm(o * 5 + s, 2, 15)
        for (n, c, w) in cassures { let f = abs(simd_dot(o, n) - c + 0.16 * bruit(o * 0.8 + s, 8) + 0.03 * bruit(o * 4 + s, 9)); e = max(e, min(w * 1.6 - f, 0.55 * m + e) ) }
        if alveoles > 0 && e < 0.1 { let g = o * V3(3.4, 4.6, 3.4) + s, z = fentes(g + 0.4 * V3(bruit(g * 0.6), bruit(g * 0.6, 1), 0)), zone = lisse(0.05, 0.4, bruit(o * 0.7 + s, 12) + 0.35) * lisse(0.5, 0.1, t); e += alveoles * 0.16 * zone * min(1, z * 1.7) }
        return e }
}

// MARK: La scène

private extension Scene {
    /// Pose un objet, redressé pour le plan où il se trouve ; `profond` l'écrase en profondeur, pour qu'il n'en sorte pas.
    func plante(_ objet: Objet, _ x: Float, _ z: Float, y: Float? = nil, tour: Float = 0, penche: V2 = .zero, taille: Float = 1, profond: Float = 1, libre: V4 = .zero, ombre: Bool = false) {
        let k = ombre ? 1 : TRANCHES.first { z < $0.zb }!.z / z, r = tourne(V3(0, 0, 1), -penche.x) * tourne(V3(1, 0, 0), penche.y) * tourne(HAUT, tour)
        let t = simd_float3x3(diagonal: V3(k, 1, profond)) * r * simd_float3x3(diagonal: V3(repeating: taille))
        for o in objet { pose(o.maille, o.matiere, en: V3(x, y ?? relief(x, z), z), t, libre: libre, ombre: ombre) }
    }
}

func foret() -> Scene {
    let s = Scene()
    s.plans = [Plan(z: 6, za: 2.4, zb: 9, bas: 0.03, haut: 1.055, points: 820), Plan(z: 13, za: 9, zb: 19, bas: 0.33, haut: 1.055, points: 900), Plan(z: 25, za: 19, zb: 33, bas: 0.43, haut: 1.055, points: 820), Plan(z: 43, za: 33, zb: 60, bas: 0.46, haut: 1.055, points: 660), Plan(z: 86, za: 60, zb: 230, bas: 0.48, haut: 0.80, points: 600)]
    s.sol = 0.16
    var h = Hasard(11)

    // Le sol, plus fin de près. uv : la part de sable, puis, tout près, ce que les creux du sable retiennent
    // d'aiguilles ; plus loin, la part de mousse.
    for (x0, x1, z0, z1, nx, nz) in [(-9, 37, 2, 9.6, 1900, 420), (-24, 52, 9.6, 34, 1000, 420), (-110, 140, 34, 240, 700, 420)] as [(Float, Float, Float, Float, Int, Int)] {
        var m = Maille(); m.grille(nx, nz) { u, v in let x = mix(x0, x1, u), z = mix(z0, z1, pow(v, 1.4)), nu = sable(x, z); return V3(x, relief(x, z) + (z < 10 ? foulee(x, z) * nu + 0.012 * fbm(V3(x * 2.2, 1, z * 2.2), 4, 30) - 0.03 * (nu - 0.5) : 0), z) }
        for i in m.sommets.indices { let (x, z) = (m.sommets[i].x, m.sommets[i].z); m.sommets[i].u = sable(x, z); m.sommets[i].v = z < 9.6 ? min(1, -foulee(x, z) / 0.03) : 0.5 + 0.5 * onde(x, z, 0.45, 25) }
        s.pose(s.maille(m), Matiere.sol, en: .zero)
    }

    let arbre = { (p: (Maille, Maille), bois: Int, vert: Int) -> Objet in [(s.maille(p.0), bois), (s.maille(p.1), vert)] }
    let pinede = { (g: Int, q: Pin) in arbre(pin(g, q), Matiere.tronc, Matiere.aiguilles) }

    // Les pins. Grands : fût nu sur les deux tiers. Plus loin, moins d'aiguilles, plus larges.
    let grands = [Pin(haut: 21, rayon: 0.24, cime: 0.60, large: 3.4, branches: 15, pousses: 20, aiguilles: 40, fin: 0.010, long: 0.085), Pin(haut: 19, rayon: 0.19, cime: 0.66, large: 2.7, branches: 13, pousses: 20, aiguilles: 40, fin: 0.010, long: 0.085, penche: 0.06), Pin(haut: 23, rayon: 0.29, cime: 0.56, large: 3.9, branches: 17, pousses: 20, aiguilles: 40, fin: 0.010, long: 0.085, penche: 0.015), Pin(haut: 17, rayon: 0.16, cime: 0.62, large: 2.2, branches: 12, pousses: 20, aiguilles: 40, fin: 0.010, long: 0.085, penche: 0.08, tors: 1.5)].enumerated().map { pinede(100 + $0.offset, $0.element) }
    let tordus = [Pin(haut: 7.5, rayon: 0.19, cime: 0.42, large: 3.4, branches: 13, pousses: 28, aiguilles: 60, fin: 0.0055, long: 0.075, penche: 0.16, tors: 2.6, moignons: 6), Pin(haut: 6.2, rayon: 0.15, cime: 0.36, large: 2.8, branches: 12, pousses: 28, aiguilles: 60, fin: 0.0055, long: 0.075, penche: 0.10, tors: 3, moignons: 7)].enumerated().map { pinede(120 + $0.offset, $0.element) }
    let seul = pinede(131, Pin(haut: 10.2, rayon: 0.32, cime: 0.42, large: 5.4, branches: 18, bouquets: 1.15, pousses: 32, aiguilles: 70, fin: 0.005, long: 0.075, cotes: 20, plat: 0.42, penche: 0.09, tors: 2.2, moignons: 7))
    let jeunes = [(3.2, 0.05, 0.95, 30), (4.6, 0.075, 1.25, 38), (2.1, 0.035, 0.7, 22)].enumerated().map { (i, j) in pinede(140 + i, Pin(haut: Float(j.0), rayon: Float(j.1), cime: 0.08, large: Float(j.2), branches: j.3, pousses: 14, aiguilles: 40, fin: 0.006, long: 0.08, cotes: 6, jeune: true, moignons: 0)) }
    let brume = (0..<6).map { i in pinede(150 + i, Pin(haut: [18, 20, 16, 21, 17, 19][i], rayon: 0.2, cime: [0.58, 0.64, 0.5, 0.6, 0.68, 0.55][i], large: [3.2, 2.8, 3.4, 3.7, 2.4, 3.1][i], branches: 14, pousses: 16, aiguilles: 16, fin: 0.030, long: 0.11, cotes: 7, penche: 0.05, tors: 1.3)) }
    let loin = (0..<7).map { i in pinede(170 + i, Pin(haut: [15, 17, 13, 16, 14, 18, 12][i], rayon: 0.2, cime: [0.5, 0.58, 0.45, 0.55, 0.4, 0.6, 0.38][i], large: [3.0, 2.6, 3.2, 3.4, 2.6, 2.9, 2.8][i], branches: 13, bouquets: 0.8, pousses: 14, aiguilles: 9, fin: 0.06, long: 0.14, cotes: 4, tors: 1.3, moignons: 3)) }

    let bouleaux = [(9.5, 0.095, 40), (8, 0.075, 34), (10.8, 0.11, 44), (5.2, 0.045, 26)].enumerated().map { (i, b) in arbre(bouleau(200 + i, haut: Float(b.0), rayon: Float(b.1), branches: b.2, rameaux: 10, feuilles: 30, feuille: 0.05), Matiere.bouleau, Matiere.feuille) }
    let arbustes = [(2.6, 4), (1.7, 5), (3.4, 3)].enumerated().map { (i, b) in arbre(arbuste(220 + i, haut: Float(b.0), tiges: b.1, feuilles: 24), Matiere.tronc, Matiere.chene) }
    let frondes = (0..<8).map { i -> Objet in [(s.maille(fronde(300 + i, long: [1.9, 1.7, 2.1, 1.6, 1.85, 1.5, 2.0, 1.75][i], fine: 62)), Matiere.fougere)] }
    let molinies = (0..<4).map { i -> Objet in [(s.maille(touffe(320 + i, brins: 210, long: [0.55, 0.42, 0.62, 0.36][i], chaumes: [16, 8, 22, 4][i])), Matiere.molinie)] }
    let callunes = (0..<4).map { i -> Objet in [(s.maille(bruyere(330 + i, haut: [0.36, 0.28, 0.44, 0.32][i], large: [0.6, 0.5, 0.65, 0.8][i], tiges: 130)), Matiere.callune)] }
    let jonchees = (0..<4).map { i -> Objet in [(s.maille(jonchee(340 + i, 520, cones: 0)), Matiere.litiere)] }

    let cones: Objet = [(s.maille(jonchee(345, 0, cones: 1)), Matiere.litiere)]

    // Douze blocs : le grand, creusé d'alvéoles, puis des silhouettes qui ne se ressemblent pas.
    let blocs = [gres(401, V3(2.6, 1.95, 2.0), coupes: 5, fentes: 1, auvent: 0.35, alveoles: 0.6, pas: 0.034), gres(402, V3(1.5, 0.95, 1.3), coupes: 4, fentes: 0, auvent: 0.3, pas: 0.024), gres(403, V3(1.35, 1.6, 1.3), coupes: 5, fentes: 2, auvent: 0.15, rond: 0.5, pas: 0.024),
                 gres(411, V3(2.4, 0.46, 1.5), coupes: 6, fentes: 0, auvent: 0.5, rond: 0.30, biais: 0.06, pas: 0.026), gres(405, V3(2.1, 1.35, 1.7), coupes: 6, fentes: 1, auvent: 0.45, alveoles: 0.9, biais: 0.16, pas: 0.030),
                 gres(406, V3(0.8, 0.55, 0.7), coupes: 5, fentes: 0, rond: 0.35, biais: 0.25, pas: 0.016), gres(407, V3(0.6, 0.40, 0.5), coupes: 3, fentes: 0, rond: 0.8, dome: 0.8, pas: 0.014), gres(408, V3(1.0, 0.7, 0.85), coupes: 7, fentes: 0, rond: 0.25, biais: -0.3, pas: 0.018),
                 gres(418, V3(1.45, 1.25, 1.2), coupes: 3, fentes: 0, auvent: 1.15, rond: 0.6, alveoles: 0.5, biais: 0.12, pas: 0.024), gres(419, V3(2.0, 1.30, 1.35), coupes: 4, fentes: 0, auvent: 0.2, rond: 0.45, ouvert: 0.13, biais: -0.10, pas: 0.026),
                 gres(420, V3(2.1, 0.95, 1.6), coupes: 2, fentes: 0, auvent: 0, dome: 1, pas: 0.026), gres(421, V3(1.05, 1.65, 0.95), coupes: 8, fentes: 0, auvent: 0.1, rond: 0.22, biais: 0.45, pas: 0.022)].map { m -> Objet in [(s.maille(m), Matiere.gres)] }
    let futs = (0..<2).map { i -> Objet in [(s.maille(fut(i + 1, rayon: i == 0 ? 0.23 : 0.27, haut: 7.4)), Matiere.tronc)] }

    let ecart = { (h: inout Hasard, e: Float) in V2(h.normale(0, e), h.normale(0, e)) }
    let tirage = { (h: inout Hasard, y: Float) in V4(h.de(0, 1), y, h.de(0, 1), 0) }
    let hauts: (inout Hasard) -> Float = { $0.de(5.5, 8) } // là où l'écorce devient saumon

    for r in ROCHERS { s.plante(blocs[r.bloc], r.x, r.z, y: relief(r.x, r.z) + r.y, tour: r.tour, penche: r.penche, taille: r.taille, profond: r.z < 9 ? 0.5 : 0.85, libre: tirage(&h, 0)) }
    // De petits blocs au pied des grands, à demi enterrés.
    for _ in 0..<150 { let (x, z) = h.pile(0.6) ? (h.normale(10.8, 4), h.de(11, 17.5)) : (h.normale(11, 10), h.de(23, 31)); if x < -20 || x > 48 || (x > 15.5 && x < 25) { continue }; let b = h.un([5, 6, 7]); s.plante(blocs[b], x, z, y: relief(x, z) + h.de(-0.12, 0.18), tour: h.de(0, 6.28), penche: ecart(&h, 0.2), taille: h.de(0.25, 0.75), libre: tirage(&h, 0)) }
    // Des affleurements sur la pente d'en face.
    for _ in 0..<70 { let c = h.un([-38, -8, 16, 30, 62] as [Float]), x = h.normale(c, 5), z = h.normale(78 + abs(c) * 0.25, 6); if z < 62 { continue }; s.plante(blocs[h.un([0, 2, 4])], x, z, y: relief(x, z) + h.de(0, 2), tour: h.de(0, 6.28), taille: h.de(0.8, 2.1), libre: tirage(&h, 0)) }

    // Les pins. Trois vieux fûts tout proches ; derrière, la haute futaie de droite. L'heure se lit au milieu de
    // l'écran : devant elle, aucun fût, et les pins du chaos restent bas. Tout à droite, le bois seul : les cimes,
    // hors du cadre, arrêteraient le soleil du soir.
    for (i, x, z, p, g) in [(0, 8.15, 7.9, V2(0.045, 0), 1), (1, 25.0, 7.95, V2(-0.035, 0), 2), (0, 31.4, 8.0, V2(0.02, 0), 0)] as [(Int, Float, Float, V2, Int)] { let l = V4(h.de(0, 1), 4.6, h.de(0, 1), 0); s.plante(futs[i], x, z, y: relief(x, z) - 0.10, tour: h.de(0, 6.28), penche: p, libre: l); s.plante([grands[g][1]], x, z, tour: h.de(0, 6.28), penche: p, taille: 0.86, libre: l, ombre: true) }
    for (x, z, g, p) in [(26.3, 15.8, 0, V2(-0.015, 0)), (26.9, 17.4, 3, V2(-0.05, 0)), (27.6, 12.6, 1, V2(0.04, 0)), (28.9, 16.8, 2, V2(-0.02, 0)), (29.5, 17.5, 1, V2(0.015, 0)), (32.6, 13.1, 2, V2(0, 0)), (33.4, 16.4, 1, V2(0.03, 0)), (35.6, 14.2, 0, V2(0, 0)), (39, 15.2, 2, V2(0, 0)), (-10.8, 17.2, 3, V2(0.04, 0))] as [(Float, Float, Int, V2)] {
        s.plante(x > 33 ? [grands[g][0]] : grands[g], x, z, tour: h.de(0, 6.28), penche: p, taille: h.de(0.9, 1.08), profond: 0.55, libre: tirage(&h, hauts(&h))) }
    s.plante(seul, 28.4, 25.6, tour: 0.4, penche: V2(-0.03, 0), profond: 0.6, libre: V4(0.4, 1.8, 0.5, 0))
    // Des pins nains, nés dans une fente.
    for (g, x, z, y, a, t) in [(0, 12.4, 27.6, 1.2, 1, 0.62), (1, 18.6, 27.8, 1.6, 3.6, 0.66), (1, 1.2, 29.4, 0, 5, 0.85), (1, 9.3, 15.6, 0.7, 2.4, 0.38), (0, 17.0, 16.6, 0.2, 4.4, 0.36), (1, -9.0, 16.2, 0, 1.2, 0.5)] as [(Int, Float, Float, Float, Float, Float)] { s.plante(tordus[g], x, z, y: relief(x, z) + y, tour: a, taille: t, profond: 0.6, libre: V4(h.de(0, 1), 1.1, h.de(0, 1), 0)) }
    for (x, z, g) in [(34.2, 28.6, 1), (35.0, 25.0, 3), (36.6, 23.8, 2), (37.5, 29.0, 1), (38.6, 22.8, 0), (40.9, 27.4, 2), (42.2, 24.6, 1), (44.4, 29.2, 3), (46.0, 23.6, 0), (48.8, 27.0, 2), (52, 25, 1), (-17.4, 29.6, 3), (-24.6, 26.0, 0), (-26.3, 29.0, 1)] as [(Float, Float, Int)] { s.plante(x > 30 ? [grands[g][0]] : grands[g], x, z, tour: h.de(0, 6.28), penche: ecart(&h, 0.025), taille: h.de(0.88, 1.08) * (x > 30 ? 1.2 : 1), profond: 0.5, libre: tirage(&h, hauts(&h))) }
    for (x, z, g, t) in [(-1.6, 24.5, 1, 1), (-6.8, 27.4, 0, 1.1), (-8.0, 26.4, 2, 1), (10.2, 24.8, 2, 0.9), (16.0, 25.4, 0, 0.9), (22.6, 28.6, 0, 0.9), (-13.6, 22.4, 1, 0.9), (-21, 24, 1, 1.1), (31.4, 27.6, 0, 1.1), (-3.6, 15.4, 2, 0.9), (17.6, 17.2, 2, 0.85)] as [(Float, Float, Int, Float)] { s.plante(jeunes[g], x, z, tour: h.de(0, 6.28), penche: ecart(&h, 0.03), taille: t, profond: 0.8, libre: tirage(&h, 2)) }

    // La pinède dans la brume : dans la gorge, on n'en voit que les cimes ; à droite, elle est debout.
    var poses: [V2] = []
    let libre = { (x: Float, z: Float, d: Float) -> Bool in if poses.contains(where: { simd_length($0 - V2(x, z)) < d }) { return false }; poses.append(V2(x, z)); return true }
    for _ in 0..<900 { let x = h.de(-52, 78), haute = plateau(x) > 0.55, z = h.de(haute ? 41 : 45, 57.5), dense = (haute ? 0.42 : 0.75) + 0.9 * onde(x, z, 0.075, 40); if !h.pile(dense) || !libre(x, z, 2.7) { continue }; s.plante(h.un(brume), x, z, tour: h.de(0, 6.28), penche: ecart(&h, 0.03), taille: h.de(0.78, 1.1), profond: 0.7, libre: tirage(&h, 7)) }
    poses = []
    for _ in 0..<5200 { let x = h.de(-104, 132), z = 64 + 130 * pow(h.de(0, 1), 1.3), dense = 0.72 + 0.8 * onde(x, z, 0.04, 41); if !h.pile(dense) || !libre(x, z, 3.4) { continue }; s.plante(h.un(loin), x, z, tour: h.de(0, 6.28), penche: ecart(&h, 0.03), taille: h.de(0.75, 1.15), profond: 0.8, libre: tirage(&h, 6)) }

    // Les bouleaux, par deux ou trois ; quelques jeunes chênes près des rochers.
    for (x, z, t) in [(-10.2, 25.4, [0, 2, 1]), (-7.9, 28.8, [1, 3]), (-22.5, 27.0, [2, 1]), (9.0, 30.2, [3, 1]), (21.4, 30.0, [3, 3]), (-6.4, 14.8, [3])] as [(Float, Float, [Int])] { let a = h.de(0, 6.28)
        for (i, g) in t.enumerated() { let b = a + 2.2 * Float(i), d: Float = i == 0 ? 0 : 0.45; s.plante(bouleaux[g], x + d * cos(b), z + d * sin(b), tour: h.de(0, 6.28), penche: V2(0.09 * cos(b), 0.05 * sin(b)), taille: h.de(0.9, 1.08), profond: 0.8, libre: tirage(&h, 0)) } }
    for (x, z, g, t) in [(3.4, 16.4, 1, 1), (10.2, 17.2, 0, 0.8), (17.2, 16.2, 1, 1), (22.8, 17.0, 0, 0.9), (-2.4, 17.6, 1, 0.9), (32.0, 17.5, 0, 1), (15.4, 30.5, 2, 1), (23.8, 24.4, 1, 1.1), (-12.0, 21.5, 1, 1)] as [(Float, Float, Int, Float)] { s.plante(arbustes[g], x, z, tour: h.de(0, 6.28), taille: t, profond: 0.8, libre: tirage(&h, 2)) }

    // Fougères : en massifs, au pied des rochers et en lisière ; jamais sur le sable.
    let massif = { (x: Float, z: Float) -> Float in let ici = lisse(-1.5, 2, x) * lisse(8.5, 5, x) + 0.55 * lisse(15, 17, x) * lisse(20, 18, x) * lisse(14.5, 16, z) + 0.8 * lisse(23.5, 26, x); let n = min(1, ici) * lisse(-0.12, 0.25, onde(x, z, 0.38, 50) + 0.14); return n < 0.4 ? 0 : n } // une nappe, jamais un pied seul
    for i in 0..<9000 { let (x, z) = i % 6 == 0 ? (h.de(-8, 36), h.de(7.7, 8.6)) : i % 6 < 5 ? (h.de(-14, 42), h.de(9.4, 18.6)) : (h.de(-26, 52), h.de(20.5, 32)); if !h.pile(massif(x, z)) || sable(x, z) > 0.5 || (z < 9 && (abs(x - 14) < 8 || onde(x, 1, 0.5, 53) < 0.12)) { continue }; s.plante(h.un(frondes), x, z, y: relief(x, z) - 0.06, tour: h.de(0, 6.28), penche: ecart(&h, 0.09), taille: h.de(0.72, 1.02) * (z < 9 ? 0.62 : 1), libre: tirage(&h, 0)) }
    // Callune et molinie : la lande à gauche, des touffes ailleurs.
    let lande = { (x: Float) -> Float in lisse(3.5, -2.5, x) }
    for i in 0..<9000 { let (x, z) = i % 6 == 0 ? (h.de(-8, 36), h.de(7.85, 8.6)) : i % 6 < 3 ? (h.de(-16, 43), h.de(9.2, 18.8)) : (h.de(-29, 56), h.de(19.4, 32.6)); let n = onde(x, z, 0.42, 51), ici = max(lande(x), z < 9 ? 0.45 * langue(x) : 0); if sable(x, z) > 0.45 || !h.pile(ici * lisse(-0.3, 0.1, n) + 0.14 * lisse(0.1, 0.3, n)) { continue }; s.plante(h.un(callunes), x, z, tour: h.de(0, 6.28), penche: ecart(&h, 0.1), taille: h.de(0.7, 1.35), libre: tirage(&h, 0)) }
    for i in 0..<5200 { let (x, z) = i % 5 == 0 ? (h.de(-8, 36), h.de(7.85, 8.6)) : i % 5 < 3 ? (h.de(-16, 43), h.de(9.2, 18.8)) : (h.de(-29, 56), h.de(19.4, 32.6)); let n = onde(x, z, 0.33, 52); if sable(x, z) > 0.62 || !h.pile((0.34 + 0.4 * lande(x)) * lisse(-0.05, 0.25, n)) { continue }; s.plante(h.un(molinies), x, z, tour: h.de(0, 6.28), penche: ecart(&h, 0.06), taille: h.de(0.55, 1.2), libre: tirage(&h, 0)) }
    // Les aiguilles tombées : serrées sous les pins, retenues dans les creux du sable, rares ailleurs. Et quelques cônes.
    for _ in 0..<4600 { let x = h.de(-7.5, 35.5), z = h.de(2.8, 9), nu = sable(x, z); if !h.pile(max(1 - 0.93 * nu, 0.30 * min(1, -foulee(x, z) / 0.03))) { continue }; s.plante(h.un(jonchees), x, z, tour: h.de(0, 6.28), taille: h.de(0.8, 1.2), libre: tirage(&h, 0)) }
    for _ in 0..<160 { let x = h.de(-7, 35), z = h.de(7.7, 8.4); if !h.pile(1.1 * langue(x) - 0.15) { continue }; s.plante(cones, x, z, tour: h.de(0, 6.28), libre: tirage(&h, 0)) }

    // Des branches hors champ : à midi, leur ombre trouée tombe sur le sable, entre deux arrêts.
    for (x, z, g, t) in [(-4.4, 5.2, 0, 0.50), (2.5, 4.8, 1, 0.58), (12.3, 5.2, 0, 0.46), (17.8, 4.5, 1, 0.60), (22.7, 5.2, 0, 0.42), (29.3, 5.0, 1, 0.60)] as [(Float, Float, Int, Float)] { s.plante([tordus[g][1]], x, z, y: -2.3 - 0.6 * t, tour: h.de(0, 6.28), taille: t, ombre: true) }
    return s
}
