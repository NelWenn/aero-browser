// Les toits de zinc de Paris, vus de la fenêtre d'un dernier étage.
//
// Tout est écrit en mètres, à partir de l'œil (y = 0, soit 23 m au-dessus de la rue). Un bâtiment se monte façade
// en z = 0, tournée vers l'œil, puis `pose` le met en place. L'image est à plat dans la largeur : pour garder les
// fuyantes d'une vraie vue, chaque bâtiment est resserré vers un point de vue à lui (`oeil`), l'endroit du voyage d'où on le regarde.
//
// Les arrêts du banc d'essai, tous les 7,75 m : 0 la cour, son pignon aveugle à gauche ; 1 les souches serrées ; 2 la rue qui
// s'enfonce ; 3 la verrière, la terrasse, et une colline au loin ; 4 les grands combles d'ardoise et le dôme.
// Le plan 5 est la neige des trois premiers plans, bout à bout : la page l'y trouve toute modelée (`Ville.enneige`).
import Foundation
import simd

private let U: Float = 0.7 // unités du monde par mètre
private let PLANS: [Float] = [6, 13, 25, 43, 86].map { $0 / U }, RUE: Float = -23
private let ZINC = 0, ARDOISE = 1, PIERRE = 2, ENDUIT = 3, BRIQUE = 4, TERRE = 5, VITRE = 6, FER = 7, BOIS = 8, VOLET = 9, FEUILLE = 10, SOL = 11, CIMENT = 12, GLACE = 13, MITOYEN = 14, INOX = 15, GLOBE = 16, AUTO = 17, NEIGE = 18
private let MUET = 32 // ajouté à une matière : le même objet dans la bande de neige, où il cache et fait de l'ombre sans rien recevoir
private let BANDE: [Float] = [100, 107.9, 113] // où commence chaque plan dans la bande de neige, en hauteurs de page
private func large(_ k: Int) -> Float { VOYAGE * PLANS[0] / PLANS[k] + LARGE + 0.2 } // ce qu'un plan montre en largeur, de même
private let X = V3(1, 0, 0), Y = V3(0, 1, 0), Z = V3(0, 0, 1)
private func rad(_ d: Float) -> Float { d * .pi / 180 }
private func tan(_ d: Float) -> Float { Foundation.tan(rad(d)) }
private func unit(_ v: V3) -> V3 { simd_normalize(v) }

// MARK: Ce dont un bâtiment est fait

/// Un objet posé tel quel : un mitron, un pot.
private struct Chose { var maille, matiere: Int; var p: V3; var r = matrix_identity_float3x3; var e = V3(1, 1, 1); var alea: Float }

/// Ce qui peut porter la neige : un rectangle, son coin du haut, et l'abscisse de son premier tasseau s'il en a.
private struct Nappe { var o, u: V3; var l: Float; var v: V3; var h: Float; var bord: Float? }

/// Une maille par matière. Les uv sont en mètres : le long, puis la distance depuis le haut (la pluie et la suie descendent).
private struct Corps {
    var par: [Int: Maille] = [:], choses: [Chose] = [], nappes: [Nappe] = []
    var foyers: [V3] = [] // là où une souche tiède fait fondre

    /// Une face, ses deux coins du haut d'abord.
    mutating func face(_ k: Int, _ a: V3, _ b: V3, _ c: V3, _ d: V3, de o: V2 = .zero) {
        let n = unit(simd_cross(c - a, d - b)), u = simd_length(b - a), w = simd_length(c - d), v = simd_length(d - a), v2 = simd_length(c - b)
        var m = par.removeValue(forKey: k) ?? Maille()
        let i = [m.point(a, n, o), m.point(b, n, o + V2(u, 0)), m.point(c, n, o + V2((u + w) / 2, v2)), m.point(d, n, o + V2(0, v))]
        m.indices += [i[0], i[1], i[2], i[0], i[2], i[3]]; par[k] = m
    }
    /// Un bloc : un coin du bas, puis sa largeur, sa hauteur, son épaisseur.
    mutating func bloc(_ k: Int, _ p: V3, _ u: V3, _ v: V3, _ w: V3, de o: V2 = .zero) {
        let h = p + v
        face(k, h, h + u, p + u, p, de: o); face(k, h + u + w, h + w, p + w, p + u + w, de: o)
        face(k, h + w, h, p, p + w, de: o); face(k, h + u, h + u + w, p + u + w, p + u, de: o)
        face(k, h + w, h + u + w, h + u, h, de: o); face(k, p, p + u, p + u + w, p + w, de: o)
    }
    /// Un mur percé : `o` en haut à gauche, les trous en mètres (gauche, haut, droite, bas).
    mutating func mur(_ k: Int, _ o: V3, _ u: V3, _ l: Float, _ h: Float, _ trous: [V4] = []) {
        let xs = Set(trous.flatMap { [$0.x, $0.z] } + [0, l]).sorted(), ys = Set(trous.flatMap { [$0.y, $0.w] } + [0, h]).sorted()
        for (x0, x1) in zip(xs, xs.dropFirst()) { for (y0, y1) in zip(ys, ys.dropFirst()) {
            let x = (x0 + x1) / 2, y = (y0 + y1) / 2; if trous.contains(where: { x > $0.x && x < $0.z && y > $0.y && y < $0.w }) { continue }
            face(k, o + u * x0 - Y * y0, o + u * x1 - Y * y0, o + u * x1 - Y * y1, o + u * x0 - Y * y1, de: V2(x0, y0)) } }
    }
    mutating func tube(_ k: Int, _ chemin: [V3], _ r: Float, cotes: Int = 8) { var m = par.removeValue(forKey: k) ?? Maille(); m.tube(chemin, chemin.map { _ in r }, cotes: cotes); par[k] = m }

    /// Du zinc à tasseaux : des feuilles de 65 cm qui descendent la pente `v`, chacune agrafée à la suivante là où elle finit,
    /// jamais au même endroit que ses voisines. uv : 65 cm par feuille, puis la distance depuis l'agrafe du dessus,
    /// négative sur les tasseaux d'un pan presque plat : au ras du toit, ils cachent les feuilles, et la neige doit s'y poser.
    mutating func zinc(_ o: V3, _ u: V3, _ l: Float, _ v: V3, _ h: Float, detail: Int, _ g: inout Hasard) {
        var n = unit(simd_cross(u, v)); if n.y < 0 { n = -n }
        let bord = g.de(0.1, 0.6)
        if n.y > 0.8 { nappes.append(Nappe(o: o, u: u, l: l, v: v, h: h, bord: bord)) }
        if detail == 0 { face(ZINC, o, o + u * l, o + u * l + v * h, o + v * h, de: V2(-bord, 0)); return }
        var x = bord - 0.65
        while x < l - 0.01 { let a = u * max(0, x), b = u * min(l, x + 0.65); var y: Float = 0, fin = g.de(0.8, 3.4)
            while y < h - 0.01 { if h - fin < 0.5 { fin = h }; let i = V2(0.65 * Float(g.next() % 997) + max(0, -x), 0), p = o + v * fin + n * 0.012
                face(ZINC, o + v * y + a, o + v * y + b, p + b, p + a, de: i); face(ZINC, p + a, p + b, p + b - n * 0.012, p + a - n * 0.012, de: V2(0.3, 0.4))
                y = fin; fin += g.de(2.4, 3.4) }
            if x > 0.03 { let p = o + u * x, q = p + v * h, w = u * 0.027, t = u * 0.018 + n * 0.046, s = -u * 0.018 + n * 0.046, i = V2(0.325, n.y > 0.8 ? -99 : 0.4)
                face(ZINC, p - w, p + s, q + s, q - w, de: i); face(ZINC, p + s, p + t, q + t, q + s, de: i); face(ZINC, p + t, p + w, q + w, q + t, de: i); face(ZINC, q + s, q + t, q + w, q - w, de: i) }
            x += 0.65 }
    }
}

private struct Souche { var x, z, long, haut: Float; var mat = ENDUIT; var echelle = false }

/// Un immeuble mansardé : ses cotes, en mètres et en degrés.
private struct Immeuble {
    var l: Float = 12, corniche: Float = -4.5, brisis: Float = 2.7, pente: Float = 75, terrasson: Float = 17
    var faite: Float = 5, arriere: Float = 1.2 // de la façade au faîtage, et ce qu'on bâtit derrière lui
    var mur = PIERRE, toit = ARDOISE, etages = 2, travee: Float = 2.4, lucarne = 1, balcon = false, detail = 2
    var eclaire: Float = 0.3, souches: [Souche] = [], pignons = (true, true)
}

private final class Ville {
    let s = Scene(); var h = Hasard(75), vitres = 0
    var mitrons: [Int] = [], tuyaux: [Int] = [], feuillage = 0, pigeon = 0, parabole = 0

    init() {
        s.plans = [Plan(z: 6, za: 2.6, zb: 9, bas: 0, haut: 0.665, points: 1050), Plan(z: 13, za: 9, zb: 19, bas: 0.30, haut: 0.84, points: 1050), Plan(z: 25, za: 19, zb: 33, bas: 0.31, haut: 0.74, points: 1050), Plan(z: 43, za: 33, zb: 60, bas: 0.33, haut: 0.70, points: 1050), Plan(z: 86, za: 60, zb: 300, bas: 0.37, haut: 0.68, points: 1050),
                   Plan(z: 6, za: 2.6, zb: 9, bas: 0, haut: 0.78, points: 480, bords: (BANDE[0], BANDE[2] + large(2)))]
        // Le mitron ordinaire et ses cousins : trapu, élancé, à collerette, cannelé, et un cassé.
        for (r, t, l) in [(0.15, 0.115, 0.50), (0.17, 0.14, 0.36), (0.13, 0.10, 0.68)] as [(Float, Float, Float)] {
            mitrons.append(s.maille { $0.tour([V2(r * 0.96, 0), V2(r, 0.05), V2(r * 0.97, 0.10), V2(mix(r, t, 0.6), l * 0.55), V2(t, l - 0.07), V2(t + 0.018, l - 0.06), V2(t + 0.02, l), V2(t - 0.012, l), V2(t - 0.02, l - 0.2)], cotes: 20) }) }
        mitrons.append(s.maille { $0.tour([V2(0.15, 0), V2(0.14, 0.30), V2(0.19, 0.33), V2(0.19, 0.38), V2(0.13, 0.41), V2(0.12, 0.56), V2(0.10, 0.56), V2(0.09, 0.4)], cotes: 20) })
        mitrons.append(s.maille { m in m.tour([V2(0.14, 0), V2(0.13, 0.46), V2(0.165, 0.50), V2(0.165, 0.56), V2(0.11, 0.56), V2(0.10, 0.4)], cotes: 20); for i in 0..<10 { let a = Float(i) / 10 * 2 * .pi; m.tube([V3(0.137 * cos(a), 0.04, 0.137 * sin(a)), V3(0.13 * cos(a), 0.45, 0.13 * sin(a))], [0.016, 0.016], cotes: 5) } })
        mitrons.append(s.maille { m in m.tour([V2(0.15, 0), V2(0.14, 0.34)], cotes: 20); m.tour([V2(0.125, 0.34), V2(0.13, 0)], cotes: 20); m.plier { V3($0.x, $0.y * (0.85 + 0.9 * $0.x + 0.3 * sin($0.z * 31)), $0.z) } })
        // Un tuyau de tôle et son chapeau, un tube d'acier tout droit, un autre à chapeau pointu.
        let chapeau = { (m: inout Maille, r: Float, y: Float) in m.tour([V2(r * 1.9, y + 0.08), V2(0.02, y + 0.17), V2(0, y + 0.17)], cotes: 16); for a in 0..<3 { let t = Float(a) * 2.1; m.tube([V3(r * 0.95 * cos(t), y - 0.05, r * 0.95 * sin(t)), V3(r * 1.35 * cos(t), y + 0.1, r * 1.35 * sin(t))], [0.008, 0.008], cotes: 5) } }
        for (r, y, coiffe) in [(0.09, 0.75, true), (0.07, 1.15, false), (0.075, 0.95, true)] as [(Float, Float, Bool)] { tuyaux.append(s.maille { $0.tour([V2(r, 0), V2(r, y), V2(r - 0.01, y), V2(r - 0.01, y - 0.25)], cotes: 16); if coiffe { chapeau(&$0, r, y) } }) }
        feuillage = s.maille { m in var g = Hasard(5); for _ in 0..<420 { let d = unit(V3(g.normale(), g.normale(), g.normale())), p = d * (0.35 + 0.65 * g.de(0, 1).squareRoot()), a = unit(simd_cross(d, V3(g.normale(), g.normale(), g.normale()))) * g.de(0.05, 0.11), b = unit(simd_cross(a, d + V3(g.normale(), g.normale(), g.normale()) * 0.6)) * g.de(0.05, 0.11); m.triangle(p - a - b, p + a, p + b) } }
        // Un pigeon au repos : un corps rebondi, la queue basse, la tête rentrée.
        pigeon = s.maille { m in m.tube([V3(-0.19, 0.03, 0), V3(-0.12, 0.06, 0), V3(-0.03, 0.10, 0), V3(0.05, 0.13, 0), V3(0.09, 0.17, 0), V3(0.10, 0.20, 0)], [0.012, 0.035, 0.065, 0.065, 0.042, 0.03], cotes: 10); m.tour([V2(0, -0.034), V2(0.024, -0.024), V2(0.034, 0), V2(0.024, 0.024), V2(0, 0.034)], cotes: 10, centre: V3(0.108, 0.215, 0)); m.tube([V3(0.13, 0.21, 0), V3(0.165, 0.20, 0)], [0.012, 0.002], cotes: 5) }
        parabole = s.maille { m in m.tour((0...6).map { i in let r = 0.36 * Float(i) / 6; return V2(r, r * r * 0.75) }, cotes: 24); m.tube([V3(0.3, 0.06, 0), V3(0, 0.36, 0)], [0.012, 0.012], cotes: 5); m.boite(V3(-0.04, 0.33, -0.04), V3(0.04, 0.42, 0.04)) }
    }

    // MARK: La mise en place

    /// Met un corps en place : en mètres, tourné de `angle` degrés (positif : sa droite s'éloigne), resserré vers l'abscisse
    /// `oeil` ; `fuite` : la part de cette perspective, 1 si elle est vraie ; en dessous, les fuyantes se couchent moins.
    func pose(_ c: Corps, en o: V3, angle: Float = 0, plan k: Int, oeil: Float, fuite: Float = 1, use: Float = 1) {
        let r = tourne(Y, -rad(angle)), zk = PLANS[k], alea = h.de(0, 1), g = Float(h.next() % 97), libre = V4(alea, k > 2 ? 1 : 0, zk * U, oeil * U)
        // L'âge : rien n'est tout à fait droit.
        let vieux = { (q: V3) -> V3 in use == 0 ? q : q + use * V3(0.035 * bruit(q * 0.21 + g), 0.06 * bruit(q * 0.17 + g + 9), 0) }
        let droit = { (q: V3) -> Float in oeil + (q.x - oeil) * (1 + fuite * (zk / q.z - 1)) }
        let plat = { (q: V3) -> V3 in V3(droit(q), q.y, q.z) * U }
        if k > 0 && (use != 0 || angle != 0) { let p = s.plans[k], zs = c.par.values.flatMap { $0.sommets.map { (r * V3($0.x, $0.y, $0.z) + o).z * U } }; if zs.contains(where: { $0 < p.za || $0 > p.zb }) { print("plan \(k) : un bâtiment dépasse sa tranche, en \(o)") } }
        let long: Float = k < 2 ? 2.6 : 60
        for (mat, m) in c.par.sorted(by: { $0.key < $1.key }) {
            var out = Maille(); out.sommets.reserveCapacity(m.sommets.count * 2)
            struct Coin { var p, n: V3; var uv: V2 }
            // On coupe une arête quand, droite dans le monde, elle ne le serait plus à l'écran.
            let trop = { (a: Coin, b: Coin) -> Float in let d = abs(droit((a.p + b.p) / 2) - (droit(a.p) + droit(b.p)) / 2) * 1.15 / zk; return max(d / 0.0004, simd_length(a.p - b.p) / long) }
            func coupe(_ a: Coin, _ b: Coin, _ c: Coin, _ n: Int) {
                let e = [trop(a, b), trop(b, c), trop(c, a)], i = e.firstIndex(of: e.max()!)!
                if e[i] > 1 && n < 22 { let t = [a, b, c], p = t[i], q = t[(i + 1) % 3], s = t[(i + 2) % 3], m = Coin(p: (p.p + q.p) / 2, n: p.n + q.n, uv: (p.uv + q.uv) / 2); coupe(p, m, s, n + 1); coupe(m, q, s, n + 1); return }
                out.indices += [a, b, c].map { let v = $0.n; return out.point(plat(vieux($0.p)), simd_length(v) > 0 ? unit(v) : Y, $0.uv) }
            }
            let coins = m.sommets.map { Coin(p: r * V3($0.x, $0.y, $0.z) + o, n: r * V3($0.nx, $0.ny, $0.nz), uv: V2($0.u, $0.v)) }
            for t in stride(from: 0, to: m.indices.count, by: 3) { coupe(coins[Int(m.indices[t])], coins[Int(m.indices[t + 1])], coins[Int(m.indices[t + 2])], 0) }
            s.pose(s.maille(out), mat, en: .zero, libre: libre)
            if k < BANDE.count { var m = out; m.plier { self.bande(k, $0) }; s.pose(s.maille(m), mat + MUET, en: .zero, libre: libre) }
        }
        for t in c.choses { let q = vieux(r * t.p + o), l = V4(t.alea, libre.y, libre.z, libre.w); s.poseEcran(t.maille, t.matiere, en: plat(q), plan: zk * U, r * t.r, echelle: t.e * U, libre: l)
            if k < BANDE.count, abs(plat(q).x / (zk * U) * FOCALE + 1.3 - large(k) / 2) < large(k) / 2 { s.poseEcran(t.maille, t.matiere + MUET, en: bande(k, plat(q)), plan: PLANS[0] * U, r * t.r, echelle: t.e * PLANS[0] / zk * U, libre: l) } }
        if k < BANDE.count { for n in c.nappes { enneige(n, c.foyers, k, r, o) { plat(vieux($0)) } } }
    }

    // MARK: La neige

    /// Un point du plan `k`, à sa place dans la bande : même direction du regard, ramené à la distance du premier plan, puis
    /// décalé loin de la ville. Rien n'y dépasse de l'image de son plan.
    private func bande(_ k: Int, _ p: V3) -> V3 {
        let f = PLANS[k] * U / FOCALE, x = min(max(p.x, -1.32 * f), (large(k) - 1.28) * f), e = PLANS[0] / PLANS[k]
        return V3(x * e + (BANDE[k] + 1.3) * PLANS[0] * U / FOCALE, p.y * e, p.z * e)
    }
    /// Quatre centimètres de neige sur une nappe : bombée sur les tasseaux, arrondie aux bords, fondue près des souches,
    /// partie par endroits en glissant. Là où sa hauteur est négative, le toit la cache.
    private func enneige(_ n: Nappe, _ foyers: [V3], _ k: Int, _ r: simd_float3x3, _ o: V3, _ plat: (V3) -> V3) {
        var haut = unit(simd_cross(n.u, n.v)); if haut.y < 0 { haut = -haut }
        let g = Int(h.next() % 997), pas = [0.03, 0.06, 0.12][k] as Float, nu = max(6, Int(n.l / pas)), nv = max(6, Int(n.h / pas / 2))
        var pts: [V3] = []; pts.reserveCapacity((nu + 1) * (nv + 1))
        for j in 0...nv { for i in 0...nu { let a = n.l * Float(i) / Float(nu), b = n.h * Float(j) / Float(nv), q = V3(a, b, 0), p = n.o + n.u * a + n.v * b
            var y = 0.045 + 0.030 * fbm(V3(a * 0.8, b * 0.45, 3), 3, g) + 0.006 * bruit(V3(a * 5, b * 4, 1), g)
            let e = min(min(a, n.l - a), min(b, n.h - b)); y -= 0.07 * (1 - lisse(0, 0.05 + 0.04 * bruit(q * 2.3, g), e))
            if let t = n.bord { let d = (fract((a - t) / 0.65 + 0.5) - 0.5) * 0.65; y += 0.032 * exp(-d * d / 0.0030)
                let f = Int(((a - t) / 0.65).rounded(.down)); if k > 0, f &* 7919 % 7 == g % 7 { let c = b - n.h * (0.5 + 0.4 * bruit(V3(Float(f) * 1.7, 2, 0), g)) - 0.10 * bruit(V3(a * 5, Float(f), 5), g); y -= 0.12 * lisse(0, 0.05, c) * lisse(0.24, 0.17, c) } // la plaque a glissé d'une main
                for f in foyers { let c = p - f; y -= 0.14 * exp(-(c.x * c.x + c.z * c.z) / 0.16) } }
            pts.append(r * (p + haut * y) + o) } }
        let m = s.maille { m in let l = nu + 1
            for j in 0...nv { for i in 0...nu { let x = pts[j * l + min(i + 1, nu)] - pts[j * l + max(i - 1, 0)], y = pts[min(j + 1, nv) * l + i] - pts[max(j - 1, 0) * l + i]; var n = unit(simd_cross(y, x)); if n.y < 0 { n = -n }; _ = m.point(bande(k, plat(pts[j * l + i])), n) } }
            for j in 0..<nv { for i in 0..<nu { let k = UInt32(j * l + i), l = UInt32(l); m.indices += [k, k + l, k + 1, k + 1, k + l, k + l + 1] } } }
        s.pose(m, NEIGE, en: .zero)
    }

    // MARK: Les morceaux

    /// Une fenêtre à deux vantaux, dans un trou du mur : `o` en haut à gauche. `etat` : 0 éteinte, 1 le soir, 2 tard.
    func fenetre(_ c: inout Corps, _ o: V3, _ u: V3, _ w: Float, _ haut: Float, mur: Int, fond: Float = 0.2, etat: Int, loin: Bool = false) {
        let n = unit(simd_cross(Y, u)), r = -n * fond // n : vers dehors
        if !loin { c.face(mur, o, o + u * w, o + u * w + r, o + r); c.face(mur, o - Y * haut + r, o + u * w - Y * haut + r, o + u * w - Y * haut, o - Y * haut)
            c.face(mur, o + r, o, o - Y * haut, o - Y * haut + r); c.face(mur, o + u * w, o + u * w + r, o + u * w - Y * haut + r, o + u * w - Y * haut) }
        vitres += 1; let g = o + (loin ? n * 0.02 : r), id = Float(vitres * 4 + etat); var m = c.par.removeValue(forKey: VITRE) ?? Maille()
        let i = [m.point(g - Y * haut, n, V2(id + 0.002, 0)), m.point(g + u * w - Y * haut, n, V2(id + 0.998, 0)), m.point(g + u * w, n, V2(id + 0.998, 1)), m.point(g, n, V2(id + 0.002, 1))]; m.indices += [i[0], i[1], i[2], i[0], i[2], i[3]]; c.par[VITRE] = m
        if loin { return }
        let b = g - Y * haut, e = n * 0.05
        for (x, t) in [(0, 0.07), (w - 0.07, 0.07), (w / 2 - 0.05, 0.10)] as [(Float, Float)] { c.bloc(BOIS, b + u * x, u * t, Y * haut, e) }
        c.bloc(BOIS, b, u * w, Y * 0.10, e); c.bloc(BOIS, b + Y * (haut - 0.07), u * w, Y * 0.07, e)
        for y in haut > 1.6 ? [0.36, 0.68] : [0.5] as [Float] { c.bloc(BOIS, b + Y * (haut * y), u * w, Y * 0.035, e * 0.7) }
    }
    func etat(_ p: Float) -> Int { h.pile(p) ? (h.pile(0.62) ? 1 : 2) : 0 }

    /// Une souche de cheminée : un mur étroit le long de `axe`, sa couronne, son rang de mitrons. `o` : le milieu du dessus.
    /// Le rang s'est usé : des trous, des pots dépareillés, un cassé, un tube d'acier là où une chaudière a remplacé le feu.
    func souche(_ c: inout Corps, _ o: V3, _ long: Float, _ haut: Float, ep: Float = 0.5, mat: Int = ENDUIT, axe: V3 = Z, echelle: Bool = false) {
        let t = unit(simd_cross(Y, axe)), a = o - axe * (long / 2) - t * (ep / 2), e: Float = 0.045
        c.bloc(mat, a - Y * haut, axe * long, Y * haut, t * ep)
        c.bloc(mat == BRIQUE ? PIERRE : mat, a - (axe + t) * e - Y * 0.14, axe * (long + 2 * e), Y * 0.14, t * (ep + 2 * e))
        c.bloc(CIMENT, a + (axe + t) * 0.05, axe * (long - 0.1), Y * 0.05, t * (ep - 0.1))
        c.nappes.append(Nappe(o: a - (axe + t) * e, u: axe, l: long + 2 * e, v: t, h: ep + 2 * e)); for i in 0...Int(long / 0.5) { c.foyers.append(o + axe * (min(0.5 * Float(i), long) - long / 2)) }
        if echelle { for i in 0..<Int((haut - 0.7) / 0.32) { let y = -0.5 - Float(i) * 0.32, m = o + Y * y - axe * (long * 0.32) // les barreaux du ramoneur
            for d in [-1, 1] as [Float] { let f = m + t * d * (ep / 2); c.tube(FER, [f - axe * 0.14, f - axe * 0.14 + t * d * 0.12, f + axe * 0.14 + t * d * 0.12, f + axe * 0.14], 0.011, cotes: 5) } } }
        var x: Float = h.de(0.2, 0.4); let commun = h.un(mitrons.dropLast(1) + [mitrons[0]])
        while x < long - 0.18 {
            let q = h.de(0, 1), g = h.de(0.86, 1.14), tube = q < 0.12, k = tube ? h.un(tuyaux) : q < 0.20 ? mitrons.last! : q < 0.62 ? commun : h.un(mitrons)
            c.choses.append(Chose(maille: k, matiere: tube ? (h.pile(0.6) ? INOX : FER) : TERRE, p: o - axe * (long / 2 - x) + t * h.de(-0.04, 0.04) + Y * 0.04, r: tourne(V3(h.normale(), 0, h.normale()), h.normale(0, h.pile(0.12) ? 0.12 : 0.035)) * tourne(Y, h.de(0, 6)), e: V3(g, g * h.de(0.88, 1.12), g), alea: h.de(0, 1)))
            x += h.pile(0.16) ? h.de(0.65, 1.1) : h.de(0.32, 0.46) }
    }

    /// Une lucarne dans un brisis : `o`, le bas à gauche de sa face, sur la ligne d'égout ; `fuite` : le recul du brisis par mètre.
    func lucarne(_ c: inout Corps, _ o: V3, _ w: Float, _ haut: Float, genre: Int, fuite: Float, mur: Int, etat e: Int, loin: Bool) {
        let j: Float = 0.15, f = genre == 1 ? mur : BOIS, x0 = o, z = { (y: Float) in Z * (y * fuite + 0.2) }
        c.bloc(f, x0, X * j, Y * haut, Z * 0.2); c.bloc(f, x0 + X * (w - j), X * j, Y * haut, Z * 0.2)
        c.bloc(f, x0 + Y * (haut - 0.17) + X * j, X * (w - 2 * j), Y * 0.17, Z * 0.2); c.bloc(f, x0 + X * j - Z * 0.05, X * (w - 2 * j), Y * 0.12, Z * 0.25)
        fenetre(&c, x0 + X * j + Y * (haut - 0.17), X, w - 2 * j, haut - 0.29, mur: f, fond: 0.1, etat: e, loin: loin)
        for x in [0, w] as [Float] { let p = x0 + X * x; c.face(ZINC, p + Y * haut, p + Y * haut + z(haut), p + z(0), p, de: V2(0.1, 0.3)) } // les jouées
        let d: Float = 0.10, t = x0 + Y * haut - Z * d, fond = z(haut + 0.5).z + d + 0.15
        switch genre {
        case 1: // fronton : deux versants, et son triangle
            let s = t + X * (w / 2) + Y * (w * 0.34), v = Z * fond
            c.face(f, s, s, t + X * (w + d), t - X * d); c.bloc(f, t - X * d - Y * 0.07, X * (w + 2 * d), Y * 0.07, Z * 0.12)
            c.face(ZINC, s + Y * 0.05, s + v + Y * 0.05, t - X * d + v, t - X * d, de: V2(0.1, 0.3)); c.face(ZINC, s + v + Y * 0.05, s + Y * 0.05, t + X * (w + d), t + X * (w + d) + v, de: V2(0.1, 0.3))
            for x in [-d, w + d] as [Float] { let b = t + X * x, u = s + Y * 0.05 - b; c.nappes.append(Nappe(o: s + Y * 0.05, u: Z, l: min(fond, 1), v: -unit(u), h: simd_length(u))) }
        case 2: // cintrée
            let arc = (0...8).map { i -> V3 in let a = (Float(i) / 8 - 0.5) * 2; return t + X * (w / 2 + a * (w / 2 + d)) + Y * (0.30 * (1 - a * a)) }
            for (a, b) in zip(arc, arc.dropFirst()) { c.face(f, a, b, V3(b.x, t.y - 0.02, b.z), V3(a.x, t.y - 0.02, a.z)); c.face(ZINC, a + Y * 0.04 + Z * fond, b + Y * 0.04 + Z * fond, b + Y * 0.04, a + Y * 0.04, de: V2(0.1, 0.3)); c.face(ZINC, a + Y * 0.04, b + Y * 0.04, b - Y * 0.03, a - Y * 0.03, de: V2(0.1, 0.3)) }
            c.nappes.append(Nappe(o: arc[2] + Y * 0.05, u: unit(arc[6] - arc[2]), l: arc[6].x - arc[2].x, v: Z, h: min(fond, 0.8)))
        default: // en capucine : un simple pan
            c.bloc(ZINC, t - X * d - Y * 0.02, X * (w + 2 * d), Y * 0.06, Z * 0.1, de: V2(0.1, 0.3)); c.face(ZINC, t - X * d + Z * fond + Y * 0.32, t + X * (w + d) + Z * fond + Y * 0.32, t + X * (w + d) + Y * 0.04, t - X * d + Y * 0.04, de: V2(0.1, 0.3))
            c.nappes.append(Nappe(o: t - X * d + Z * fond + Y * 0.33, u: X, l: w + 2 * d, v: unit(V3(0, -0.28, -fond)), h: simd_length(V2(0.28, fond))))
        }
    }

    /// Ce que ses habitants ont fait d'une lucarne : une persienne poussée ou close, une jardinière.
    func habille(_ c: inout Corps, _ o: V3, _ w: Float, _ haut: Float) {
        let q = h.de(0, 1), l = w - 0.3, b = o + V3(0.15, 0.12, -0.05)
        if q < 0.34 { for x in q < 0.20 ? [0] : [0, 1] as [Float] { c.bloc(VOLET, b + X * (x * l / 2 + 0.01), X * (l / 2 - 0.02), Y * (haut - 0.29), Z * 0.035) } }
        else if q < 0.56 { c.bloc(TERRE, b + V3(0.04, 0.02, -0.16), X * (l - 0.08), Y * 0.16, Z * 0.16); for i in 0..<Int(l / 0.13) { let g = h.de(0.12, 0.2); c.choses.append(Chose(maille: feuillage, matiere: FEUILLE, p: b + V3(0.1 + 0.13 * Float(i), 0.2 + g * 0.6, -0.08), r: tourne(Y, Float(i)), e: V3(0.12, g, 0.11), alea: 0.5)) } }
    }

    /// Un œil-de-bœuf de zinc, dans un comble : `o`, son centre sur la pente ; `z` : ce que dépasse sa capote.
    func oeil(_ c: inout Corps, _ o: V3, _ r: Float, _ z: Float, etat e: Int) {
        let n = 20, p = (0...n).map { i -> V3 in let a = 2 * .pi * Float(i) / Float(n); return V3(cos(a), sin(a), 0) }, a = o - Z * z
        for (p, q) in zip(p, p.dropFirst()) { c.face(ZINC, a + p * r, a + q * r, a + q * (r * 0.72), a + p * (r * 0.72), de: V2(0.2, 0.3)); c.face(ZINC, a + q * r, a + p * r, a + p * r + Z * (z + 0.6), a + q * r + Z * (z + 0.6), de: V2(0.2, 0.3)); c.face(ZINC, a + p * (r * 0.72), a + q * (r * 0.72), a + q * (r * 0.72) + Z * 0.08, a + p * (r * 0.72) + Z * 0.08, de: V2(0.2, 0.3)) }
        vitres += 1; let id = Float(vitres * 4 + e) + 0.5; var m = c.par.removeValue(forKey: VITRE) ?? Maille(); let k = r * 0.72
        for (p, q) in zip(p, p.dropFirst()) { let i = [.zero, p, q].map { m.point(a + $0 * k + Z * 0.07, -Z, V2(id + $0.x * 0.45, 0.5 + $0.y * 0.45)) }; m.indices += i }; c.par[VITRE] = m
        for u in [X, Y] { c.bloc(BOIS, a + Z * 0.05 - u * k - (X + Y - u) * 0.018, u * (2 * k), (X + Y - u) * 0.036, Z * 0.02) }
    }

    /// Un râteau de télévision, rouillé, sur son mât.
    func rateau(_ c: inout Corps, _ o: V3, _ haut: Float, _ angle: Float) {
        let u = V3(cos(rad(angle)), 0.05, sin(rad(angle))), t = unit(simd_cross(Y, u)), a = o + Y * haut
        c.tube(FER, [o, a + Y * 0.12], 0.017, cotes: 6); c.tube(FER, [a - u * 0.45, a + u * 0.85], 0.012, cotes: 5)
        for i in 0..<9 { let p = a + u * (-0.4 + 0.15 * Float(i)), l: Float = 0.34 - 0.018 * Float(i); c.tube(FER, [p - t * l, p + t * l], 0.007, cotes: 4) }
        c.tube(FER, [a - Y * 0.1, o + V3(0.05, 0.2, 0.02), o + V3(0.3, 0.02, -0.5)], 0.006, cotes: 4)
    }

    /// Un garde-corps de fonte, de `o` le long de `u`.
    func garde(_ c: inout Corps, _ o: V3, _ u: V3, _ l: Float, haut: Float = 0.95, pas: Float = 0.12) {
        let n = unit(simd_cross(Y, u)) * 0.03
        c.bloc(FER, o + Y * haut, u * l, Y * 0.045, n * 1.3); c.bloc(FER, o + Y * 0.08, u * l, Y * 0.03, n); c.bloc(FER, o + Y * (haut * 0.78), u * l, Y * 0.02, n * 0.7)
        var x: Float = 0.02; while x < l { c.bloc(FER, o + u * x + n * 0.2, u * 0.018, Y * haut, n * 0.6); x += pas }
    }

    func immeuble(_ q: Immeuble) -> Corps {
        var c = Corps(); let l = q.l, yc = q.corniche, loin = q.detail < 1, zb: Float = 0.32, yb = yc + 0.14, y1 = yb + q.brisis, z1 = zb + q.brisis / tan(q.pente), yf = y1 + (q.faite - z1) * tan(q.terrasson), fin = q.faite + q.arriere
        let n = max(1, Int((l - 0.9) / q.travee)), axes = (0..<n).map { l / 2 + (Float($0) - Float(n - 1) / 2) * q.travee }, cour = q.mur != PIERRE
        // La façade et ses fenêtres : d'aplomb sur la rue, plus libres côté cour.
        var trous: [V4] = []
        for i in 0..<q.etages { for x in axes { let g = Float(i) * 3.05, dx = cour ? h.de(-0.16, 0.16) : 0, court = i == 0 && !q.balcon; if cour && h.pile(0.12) { continue }
            let bas: Float = court ? 2.35 : 2.7, petite = cour && h.pile(0.14); trous.append(petite ? V4(x + dx - 0.3, 0.85 + g, x + dx + 0.3, 1.75 + g) : V4(x + dx - 0.53, 0.62 + g, x + dx + 0.53, bas + g)) } }
        c.mur(q.mur, V3(0, yc, 0), X, l, yc - RUE, loin ? [] : trous)
        for t in trous { let e = etat(q.eclaire), w = t.z - t.x, bas = yc - t.w; fenetre(&c, V3(t.x, yc - t.y, 0), X, w, t.w - t.y, mur: q.mur, etat: e, loin: loin); if loin { continue }
            c.bloc(q.mur, V3(t.x - 0.08, bas - 0.1, -0.09), X * (w + 0.16), Y * 0.1, Z * 0.12)
            if !cour { c.bloc(q.mur, V3(t.x - 0.16, yc - t.y, -0.06), X * (w + 0.32), Y * 0.22, Z * 0.08); for x in [t.x - 0.16, t.z] { c.bloc(q.mur, V3(x, bas, -0.04), X * 0.16, Y * (t.w - t.y), Z * 0.05) } }
            if !q.balcon || t.y > 2, w > 0.8, q.detail > 1 { garde(&c, V3(t.x, bas, -0.06), X, w, haut: 0.42) }
            if h.pile(cour ? 0.22 : 0.3), w > 0.8 { for x in [t.x - 0.56, t.z + 0.03] { c.bloc(VOLET, V3(x, bas, -0.075), X * 0.53, Y * (t.w - t.y), Z * 0.04) } } }
        if q.balcon { let y = yc - 2.72; c.bloc(q.mur, V3(0, y - 0.16, -0.8), X * l, Y * 0.16, Z * 0.8); c.bloc(q.mur, V3(0, y - 0.3, -0.62), X * l, Y * 0.14, Z * 0.62); for (o, u, w) in [(V3(0, y, -0.76), X, l), (V3(0.03, y, -0.76), Z, 0.76), (V3(l, y, -0.76), Z, 0.76)] { garde(&c, o, u, w, pas: q.detail > 1 ? 0.12 : 0.16) } }
        // La corniche, puis le chéneau.
        for (y, t, z) in cour ? [(0, 0.16, 0.22)] : [(0, 0.15, 0.48), (-0.13, 0.14, 0.34), (-0.27, 0.15, 0.16)] as [(Float, Float, Float)] { c.bloc(q.mur, V3(0, yc + y, -z), X * l, Y * t, Z * (z + 0.05)) }
        let av: Float = cour ? 0.2 : 0.42; c.bloc(ZINC, V3(0, yc + 0.16, -av), X * l, Y * 0.1, Z * 0.03, de: V2(0.1, 0.6)); c.face(ZINC, V3(0, yc + 0.17, zb), V3(l, yc + 0.17, zb), V3(l, yc + 0.17, -av), V3(0, yc + 0.17, -av), de: V2(0.1, 0.3)); c.nappes.append(Nappe(o: V3(0, yc + 0.19, zb), u: X, l: l, v: -Z, h: zb + av))
        // Le brisis, ses lucarnes, le terrasson, le faîtage.
        let v = unit(V3(0, yb - y1, zb - z1)), lb = simd_length(V2(yb - y1, zb - z1))
        if q.toit == ZINC { c.zinc(V3(0, y1, z1), X, l, v, lb, detail: q.detail, &h) } else { c.face(ARDOISE, V3(0, y1, z1), V3(l, y1, z1), V3(l, yb, zb), V3(0, yb, zb)) }
        let el = min(1.9, q.brisis - 0.35); for x in axes where !h.pile(cour ? 0.3 : 0.06) { let w = cour ? h.de(0.95, 1.3) : 1.18, d = cour ? h.de(-0.22, 0.22) : 0, o = V3(x + d - w / 2, yb + 0.12, zb - 0.12); lucarne(&c, o, w, el, genre: cour && h.pile(0.35) ? h.un([1, 2]) : q.lucarne, fuite: 1 / tan(q.pente), mur: q.mur, etat: etat(q.eclaire * 1.15), loin: loin); if q.detail > 1 { habille(&c, o, w, el) } }
        let w = unit(V3(0, y1 - yf, z1 - q.faite)), lt = simd_length(V2(y1 - yf, z1 - q.faite))
        c.zinc(V3(0, yf, q.faite), X, l, w, lt + 0.1, detail: q.detail, &h)
        if !loin { c.tube(ZINC, [V3(0, y1 - 0.02, z1 - 0.07), V3(l, y1 - 0.02, z1 - 0.07)], 0.075); c.tube(ZINC, [V3(0, yf + 0.03, q.faite), V3(l, yf + 0.03, q.faite)], 0.075) }
        let yz = yf - q.arriere * tan(q.terrasson); c.face(ZINC, V3(l, yf, q.faite), V3(0, yf, q.faite), V3(0, yz, fin), V3(l, yz, fin)); c.face(ENDUIT, V3(l, yz, fin), V3(0, yz, fin), V3(0, RUE, fin), V3(l, RUE, fin))
        // Les murs mitoyens, qui dépassent du toit : leurs conduits en saillie, un jour de souffrance ; et les souches.
        let profil = [V2(-0.02, yc + 0.12), V2(zb - 0.1, yb + 0.3), V2(z1 - 0.06, y1 + 0.24), V2(q.faite, yf + 0.26), V2(fin, yz + 0.24)]
        let crete = { (z: Float) -> Float in for (a, b) in zip(profil, profil.dropFirst()) where z <= b.x { return mix(a.y, b.y, (z - a.x) / (b.x - a.x)) }; return yz }
        for (x, oui, dehors) in [(0, q.pignons.0, -1), (l - 0.32, q.pignons.1, 1)] as [(Float, Bool, Float)] where oui { for (a, b) in zip(profil, profil.dropFirst()) {
            for d in [0, 0.32] as [Float] { let g = max(a.y, b.y); c.face(MITOYEN, V3(x + d, a.y, a.x), V3(x + d, b.y, b.x), V3(x + d, RUE, b.x), V3(x + d, RUE, a.x), de: V2(a.x, g - a.y)) }
            let o = V3(x - 0.04, b.y, b.x), u = X * 0.40, v = V3(0, a.y - b.y, a.x - b.x); c.bloc(loin ? CIMENT : ZINC, o + v, u, -v, Y * 0.035, de: V2(0.1, 0.4)); if b.x > 1 { c.nappes.append(Nappe(o: o + Y * 0.035, u: X, l: 0.40, v: unit(v), h: simd_length(v))) } }
            if loin { continue }
            let p = dehors < 0 ? x : x + 0.32; for (z, e) in [(q.faite * 0.42, 0.34), (q.faite * 0.42 + 0.62, 0.30), (q.faite * 0.97, 0.38)] as [(Float, Float)] { let y = min(crete(z), crete(z + e)) - 0.02; c.bloc(ENDUIT, V3(dehors < 0 ? p - 0.07 : p, RUE, z), X * 0.07, Y * (y - RUE), Z * e) }
            let j = V3(p + dehors * 0.012, crete(q.faite * 0.72) - 2.3, q.faite * 0.72); fenetre(&c, j, dehors > 0 ? Z : -Z, 0.5, 0.75, mur: MITOYEN, fond: 0.01, etat: etat(0.4)); c.bloc(PIERRE, j + V3(dehors > 0 ? 0 : -0.1, -0.83, dehors > 0 ? -0.05 : -0.55), X * 0.1, Y * 0.08, Z * 0.6) }
        for t in q.souches { souche(&c, V3(t.x, t.haut, t.z), t.long, t.haut - min(yf, y1 + 0.2) + 0.9, mat: t.mat, echelle: t.echelle) }
        return c
    }
}

// MARK: Le lieu

func toits() -> Scene {
    let v = Ville()
    var sol = Corps(); sol.face(SOL, V3(-400, RUE, 900), V3(500, RUE, 900), V3(500, RUE, 5), V3(-400, RUE, 5)); v.pose(sol, en: .zero, plan: 4, oeil: 19, use: 0)
    premier(v); second(v); troisieme(v); lointain(v); rue(v); colline(v)
    return v.s
}

/// Les toits d'en face, au ras de la fenêtre : un versant par immeuble, de largeurs, de hauteurs et de pentes inégales, qu'un
/// mur mitoyen sépare. Tous leurs tasseaux fuient vers le même point, au milieu du voyage. La page connaît ces cotes (`ROOFS`).
private let FACES: [(x: Float, y: Float, z: Float, pente: Float)] = [(-16, -1.3, 9.2, 16), (-4.9, -1.45, 9.2, 15), (5.5, -1.2, 9.5, 17), (17.9, -1.5, 9.0, 14), (25.9, -1.3, 9.4, 16), (35.2, -1.48, 9.1, 15), (64, 0, 0, 0)]
private func premier(_ v: Ville) {
    let met = { (c: Corps, x: Float) in v.pose(c, en: V3(x, 0, 0), plan: 0, oeil: 17, fuite: 0.145, use: 0.3) }
    for (q, r) in zip(FACES, FACES.dropFirst()) { var c = Corps(); let l = r.x - q.x, o = V3(0, q.y, q.z), w = V3(0, -sin(rad(q.pente)), -cos(rad(q.pente)))
        if q.x == 5.5 { for z in [8.7, 9.3, 9.9] as [Float] { c.foyers.append(V3(0, 0, z)) } }
        c.zinc(o, X, l, w, 5.9, detail: 2, &v.h); c.tube(ZINC, [o + Y * 0.03, o + Y * 0.03 + X * l], 0.08); c.face(ZINC, o, o + X * l, o + V3(l, -0.8, 2.4), o + V3(0, -0.8, 2.4), de: V2(0.1, 0.3))
        c.nappes.append(Nappe(o: o + V3(0, 0.09, 0.08), u: X, l: l, v: -Z, h: 0.16))
        if q.x == 5.5 { tabatiere(&c, o + X * 5.3 + w * 2.75, w); for x in [6.9, 7.35] as [Float] { c.choses.append(Chose(maille: v.pigeon, matiere: FER, p: o + V3(x, 0.10, 0), r: tourne(Y, x * 2.6), e: V3(1, 1, 1), alea: 0)) } }
        for (d, x, y) in [(-4.9, 1.9, 0.8), (17.9, 1.3, 1.0), (25.9, 7.4, 1.2)] as [(Float, Float, Float)] where d == q.x { chatiere(&c, o + X * x + w * y, w) }
        met(c, q.x) }
    // Un mitoyen : de l'enduit, un chaperon de zinc qui déborde, et au pied un solin que chaque toit relève contre lui.
    for (a, b) in zip(FACES, FACES.dropFirst().dropLast()) { var c = Corps()
        let toit = { (q: (x: Float, y: Float, z: Float, pente: Float), z: Float) in z < q.z ? q.y - (q.z - z) * tan(q.pente) : q.y - (z - q.z) / 3 }
        let zs: [Float] = [11.6, max(a.z, b.z), 3.9], e: Float = 0.11, hauts = zs.map { max(toit(a, $0), toit(b, $0)) + 0.30 }
        for i in 0..<2 { let (h0, h1) = (V3(0, hauts[i], zs[i]), V3(0, hauts[i + 1], zs[i + 1])), sous = Y * 1.6
            for (s, q) in [(-1, a), (1, b)] as [(Float, (x: Float, y: Float, z: Float, pente: Float))] { let p = X * (s * e), d = X * (s * (e + 0.05)), f = X * (s * (e + 0.012)), g = X * (s * (e + 0.10))
                c.face(ENDUIT, h0 + p, h1 + p, h1 + p - sous, h0 + p - sous); c.face(ZINC, h0 + Y * 0.05, h0 + d, h1 + d, h1 + Y * 0.05, de: V2(0.2, 0.3)); c.face(ZINC, h0 + d, h0 + d - Y * 0.05, h1 + d - Y * 0.05, h1 + d, de: V2(0.2, 0.3)); c.face(ZINC, h0 + d - Y * 0.05, h0 + p - Y * 0.04, h1 + p - Y * 0.04, h1 + d - Y * 0.05, de: V2(0.2, 0.3))
                let (t0, t1) = (V3(0, toit(q, zs[i]), zs[i]), V3(0, toit(q, zs[i + 1]), zs[i + 1])); c.face(ZINC, t0 + f + Y * 0.15, t0 + f, t1 + f, t1 + f + Y * 0.15, de: V2(0.2, 0.3)); c.face(ZINC, t0 + f + Y * 0.02, t0 + g + Y * 0.015, t1 + g + Y * 0.015, t1 + f + Y * 0.02, de: V2(0.2, 0.3)) }
            c.nappes.append(Nappe(o: h0 + V3(-e - 0.04, 0.04, 0), u: X, l: 2 * e + 0.08, v: unit(h1 - h0), h: simd_length(h1 - h0))) }
        if b.x == 5.5 { v.souche(&c, V3(0, 0.12, 9.55), 1.7, 2.2, ep: 0.52, mat: BRIQUE); c.bloc(ZINC, V3(-0.29, -1.62, 8.66), X * 0.58, Y * 0.62, Z * 0.05, de: V2(0.1, 0.3)) }
        met(c, b.x) }
}

/// Un châssis à tabatière, posé sur la pente `w`.
private func tabatiere(_ c: inout Corps, _ o: V3, _ w: V3) {
    let n = V3(0, -w.z, w.y), l: Float = 0.62, h: Float = 0.95
    c.bloc(ZINC, o, X * l, n * 0.10, w * h, de: V2(0.2, 0.4)); c.bloc(FER, o + n * 0.10, X * l, n * 0.03, w * h)
    let a = o + n * 0.135 + (X + w) * 0.05; c.face(GLACE, a, a + X * (l - 0.1), a + X * (l - 0.1) + w * (h - 0.1), a + w * (h - 0.1))
}

/// Une chatière : la petite capote de zinc par où le comble respire.
private func chatiere(_ c: inout Corps, _ o: V3, _ w: V3) {
    let n = V3(0, -w.z, w.y), arc = (0...8).map { i -> V3 in let a = Float.pi * Float(i) / 8; return X * (-0.15 * cos(a)) + n * (0.13 * sin(a)) }, h = o - w * 0.34
    for (a, b) in zip(arc, arc.dropFirst()) { c.face(ZINC, h, h, o + b, o + a, de: V2(0.2, 0.3)); c.face(FER, o + a * 0.86 - w * 0.02, o + b * 0.86 - w * 0.02, o, o) }
}

/// De l'autre côté de la cour, puis de la rue. Les souches du milieu finissent sous le champ de recherche ; les hautes sont au bord.
private func second(_ v: Ville) {
    // Le pignon aveugle, et sa façade sur cour qui fuit vers le fond.
    v.pose(v.immeuble(Immeuble(l: 11.5, corniche: -1.7, brisis: 2.5, terrasson: 16, faite: 6, arriere: 7, mur: ENDUIT, toit: ZINC, etages: 3, lucarne: 3, souches: [Souche(x: 0.4, z: 5.4, long: 3.0, haut: 2.8), Souche(x: 7, z: 5, long: 2.4, haut: 3.7)])), en: V3(-7.4, 0, 14.2), angle: 84, plan: 1, oeil: 0)
    // Le rang de cheminées.
    var c = v.immeuble(Immeuble(l: 11, corniche: -4.1, brisis: 2.6, terrasson: 17, faite: 5, mur: ENDUIT, toit: ZINC, etages: 1, lucarne: 3, eclaire: 0.45, souches: [Souche(x: 0.3, z: 3.6, long: 3.6, haut: 0.95), Souche(x: 3.0, z: 4.6, long: 1.5, haut: 0.75, mat: BRIQUE), Souche(x: 5.4, z: 3.9, long: 4.2, haut: 1.2, echelle: true), Souche(x: 8.2, z: 4.6, long: 1.6, haut: 0.65, mat: CIMENT), Souche(x: 10.7, z: 4.1, long: 3.2, haut: 1.3, mat: BRIQUE)]))
    v.rateau(&c, V3(10.7, 1.3, 5.2), 1.5, 5); c.choses.append(Chose(maille: v.parabole, matiere: BOIS, p: V3(2.98, 0.35, 3.7), r: tourne(V3(1, 0, 0.3), -1.25), alea: 0.3))
    v.pose(c, en: V3(5.1, 0, 14.0), angle: 33, plan: 1, oeil: 7.75)
    atelier(v)
    combles(v)
    v.pose(v.immeuble(Immeuble(l: 14, corniche: -4.6, brisis: 2.4, faite: 4.5, mur: ENDUIT, toit: ZINC, etages: 1, lucarne: 3, souches: [Souche(x: 5, z: 4, long: 3, haut: 1.0), Souche(x: 9.5, z: 4, long: 2.2, haut: 0.6, mat: BRIQUE)])), en: V3(50.5, 0, 17), angle: -9, plan: 1, oeil: 37)
}

/// L'immeuble d'angle : sa façade sur la rue, une verrière d'atelier tournée vers nous, une terrasse minuscule.
private func atelier(_ v: Ville) {
    let x0: Float = 21.5, l: Float = 5.4, oeil: Float = 19.8, z0: Float = 14.6
    v.pose(v.immeuble(Immeuble(l: 9.8, corniche: -3.8, brisis: 2.6, terrasson: 6, faite: 2, arriere: 0.3, balcon: true, pignons: (true, false))), en: V3(x0, 0, z0 + 12), angle: -90, plan: 1, oeil: oeil)
    var c = Corps(); let bas = V3(0, -3.0, 0), haut = V3(0, -0.35, 1.5), w = unit(bas - haut), lw = simd_length(bas - haut), n = 9, m = 4, pas = l / Float(n), vers = V3(0, -w.z, w.y)
    c.mur(ENDUIT, bas, X, l, 18); c.mur(PIERRE, bas + Z * 2.4, -Z, 2.4, 18)
    c.bloc(ZINC, bas + V3(-0.05, 0, -0.1), X * (l + 0.1), Y * 0.12, Z * 0.2, de: V2(0.1, 0.3))
    // Les carreaux ; deux châssis s'ouvrent, tenus par une crémaillère.
    for i in 0..<n { for j in 0..<m { let ouvert = (i, j) == (2, 1) || (i, j) == (6, 2), o = haut + X * (pas * Float(i)) + w * (lw * Float(j) / Float(m)), d = unit(w + vers * (ouvert ? 0.35 : 0)) * (lw / Float(m)), no = unit(vers + w * (ouvert ? -0.35 : 0))
        v.vitres += 1; let id = Float(v.vitres * 4 + 3), k = (Float(i) + 0.002) / Float(n), k1 = (Float(i) + 0.998) / Float(n), y = 1 - Float(j) / Float(m); var g = c.par.removeValue(forKey: VITRE) ?? Maille()
        let t = [g.point(o + d, no, V2(id + k, y - 1 / Float(m))), g.point(o + d + X * pas, no, V2(id + k1, y - 1 / Float(m))), g.point(o + X * pas, no, V2(id + k1, y)), g.point(o, no, V2(id + k, y))]; g.indices += [t[0], t[1], t[2], t[0], t[2], t[3]]; c.par[VITRE] = g
        if ouvert { for x in [0.01, pas - 0.04] as [Float] { c.bloc(FER, o + X * x, X * 0.03, d, no * 0.03) }; c.bloc(FER, o + d, X * pas, d * 0.03, no * 0.03); c.tube(FER, [o + d + X * (pas / 2), o + w * (lw / Float(m)) + X * (pas / 2)], 0.01, cotes: 4) } } }
    for i in 0...n { c.bloc(FER, bas + X * (pas * Float(i) - 0.02), X * (i % 3 == 0 ? 0.055 : 0.028), haut - bas, vers * 0.05) }
    for j in 0...m { c.bloc(FER, haut + w * (lw * Float(j) / Float(m)) - w * 0.02, X * l, w * 0.03, vers * 0.04) }
    for x in [0, l] as [Float] { c.face(ENDUIT, haut + X * x, haut + X * x + Z * 0.02, V3(x, bas.y, haut.z), bas + X * x) }
    c.bloc(ENDUIT, V3(-0.12, bas.y, -0.02), X * 0.12, haut - bas + Y * 0.12, V3(0, 0.02, 0.4)); c.bloc(ENDUIT, V3(l, bas.y, -0.02), X * 0.18, haut - bas + Y * 0.12, V3(0, 0.02, 0.4))
    // Le toit derrière elle, sur ses deux pignons, avec sa rive.
    let t = V3(0, sin(rad(9)), cos(rad(9))), prof: Float = 7.4, d = haut + V3(-0.16, 0.1, -0.05), f = d + t * prof
    c.zinc(f, X, l + 0.36, -t, prof, detail: 2, &v.h); c.tube(ZINC, [d + X * -0.03, d + X * (l + 0.4)], 0.07); c.tube(ZINC, [f + Y * 0.03, f + V3(l + 0.36, 0.03, 0)], 0.075)
    for x in [0, l + 0.32] as [Float] { c.bloc(ZINC, d + X * x - Y * 0.14, X * 0.04, Y * 0.17, t * prof, de: V2(0.2, 0.3)); let p = d + X * (x == 0 ? 0.08 : l + 0.24) - Y * 0.05; c.face(MITOYEN, p, p + t * prof, V3(p.x, -20, f.z), V3(p.x, -20, d.z)) }
    v.souche(&c, V3(3.7, 1.1, 5.4), 2.4, 2, mat: BRIQUE, axe: X); v.souche(&c, V3(0.4, 0.75, 6.4), 1.5, 1.8, mat: CIMENT)
    v.pose(c, en: V3(x0, 0, z0), plan: 1, oeil: oeil)
    // La terrasse, sur le toit plus bas, et le zinc qui la prolonge.
    var g = Corps(); let tx: Float = 4.3, ty: Float = -2.45, tz: Float = 3.6
    g.bloc(ENDUIT, V3(0, -21, 0), X * tx, Y * (ty + 21), Z * tz); g.bloc(ZINC, V3(-0.02, ty, -0.05), X * (tx + 0.07), Y * 0.05, Z * 0.2, de: V2(0.1, 0.3)); g.nappes.append(Nappe(o: V3(0, ty, tz), u: X, l: tx, v: -Z, h: tz))
    v.garde(&g, V3(0, ty, 0.03), X, tx, haut: 1.0, pas: 0.13); v.garde(&g, V3(tx, ty, 0.03), Z, tz, haut: 1.0, pas: 0.13)
    let pots: [(Float, Float, Float, Float)] = [(1.1, 0.75, 0.21, 0.62), (1.95, 0.6, 0.15, 0.36), (3.5, 1.1, 0.24, 0.85)]
    let pot = v.s.maille { $0.tour([V2(0.7, 0), V2(0.95, 1.5), V2(1.05, 1.5), V2(1.05, 1.75), V2(0.9, 1.75), V2(0.85, 1.6), V2(0, 1.6)], cotes: 20) }
    for (x, z, r, f) in pots { g.choses.append(Chose(maille: pot, matiere: TERRE, p: V3(x, ty, z), e: V3(r, r, r), alea: 0.04 + x * 0.1)); for i in 0..<Int(5 + f * 8) { let a = Float(i) * 2.4, q = Float(i) / (5 + f * 8); g.choses.append(Chose(maille: v.feuillage, matiere: FEUILLE, p: V3(x + cos(a) * r * 0.7 * (1 - q * 0.4), ty + r * 1.9 + q * f, z + sin(a) * r * 0.7), r: tourne(V3(1, a, 0.3), a), e: V3(0.24, 0.26, 0.24) * (1.1 - 0.3 * q), alea: 0.5)) } }
    let u = V3(0, -sin(rad(15)), -cos(rad(15))); g.zinc(V3(tx + 0.2, ty + 0.15, 5.6), X, 6, u, 5.6, detail: 2, &v.h); g.bloc(ENDUIT, V3(tx, -21, 0), X * 6.2, Y * (ty + 19.6), Z * 5)
    v.pose(g, en: V3(x0 + l + 0.3, 0, z0 + 1.2), angle: 4, plan: 1, oeil: 24)
}

/// Un grand comble d'ardoise à croupe, comme ceux d'une école ou d'une mairie : ses lucarnes de pierre, ses œils-de-bœuf.
private func combles(_ v: Ville) {
    var c = Corps(); let l: Float = 12, p: Float = 7.4, yc: Float = -3.9, h: Float = 5.0, a: Float = 66, r = h / tan(a), yb = yc + 0.4, yh = yb + h
    c.mur(PIERRE, V3(0, yc, 0), X, l, 18); c.mur(PIERRE, V3(0, yc, p), -Z, p, 18)
    for (y, t, e) in [(0, 0.16, 0.5), (-0.14, 0.14, 0.34), (-0.5, 0.36, 0.1)] as [(Float, Float, Float)] { c.bloc(PIERRE, V3(-e, yc + y, -e), X * (l + e), Y * t, Z * (p + e)) }
    c.bloc(ZINC, V3(-0.45, yc + 0.16, -0.45), X * (l + 0.45), Y * 0.14, Z * (p + 0.4), de: V2(0.1, 0.4)); c.nappes.append(Nappe(o: V3(-0.45, yc + 0.31, 0.1), u: X, l: l + 0.45, v: -Z, h: 0.55))
    c.face(ARDOISE, V3(r, yh, r), V3(l, yh, r), V3(l, yb, 0), V3(0, yb, 0)); c.face(ARDOISE, V3(r, yh, p), V3(r, yh, r), V3(0, yb, 0), V3(0, yb, p))
    c.bloc(ZINC, V3(r - 0.12, yh - 0.05, r - 0.12), X * (l - r + 0.12), Y * 0.2, Z * (p - r), de: V2(0.1, 0.4)); c.tube(ZINC, [V3(0, yb, 0), V3(r, yh, r)], 0.08); c.nappes.append(Nappe(o: V3(r - 0.12, yh + 0.16, r + 0.7), u: X, l: l - r, v: -Z, h: 0.8))
    for (x, e) in [(2.4, 2), (5.6, 0), (8.8, 1)] as [(Float, Int)] { v.lucarne(&c, V3(x, yb, 0.05), 1.35, 2.2, genre: 1, fuite: 1 / tan(a), mur: PIERRE, etat: e, loin: false) }
    c.bloc(VOLET, V3(5.76, yb + 0.12, 0), X * 0.5, Y * 1.91, Z * 0.04)
    for (x, e) in [(4.65, 0), (7.85, 1), (11, 0)] as [(Float, Int)] { v.oeil(&c, V3(x, yb + 3.45, 3.45 / tan(a)), 0.42, 0.24, etat: e) }
    v.souche(&c, V3(9.4, 2.3, 4.8), 2.2, 2.5, ep: 0.75, mat: BRIQUE, axe: X)
    v.pose(c, en: V3(36.9, 0, 15.4), angle: 17, plan: 1, oeil: 33)
}

/// La mer de toits, de près.
private func troisieme(_ v: Ville) {
    let rangs: [(x: Float, z: Float, angle: Float, oeil: Float, q: Immeuble)] = [
        (-40, 33, 12, 0, Immeuble(l: 14, corniche: -4, detail: 1)), (-26, 36, -10, 0, Immeuble(l: 13, corniche: -3.4, mur: ENDUIT, toit: ZINC, detail: 1)),
        (-13.5, 31.5, 7, 0, Immeuble(l: 11, corniche: -2.4, mur: ENDUIT, toit: ZINC, etages: 3, lucarne: 3, detail: 1, souches: [Souche(x: 0.4, z: 4, long: 4, haut: 2.6), Souche(x: 10.6, z: 4, long: 3, haut: 1.9, mat: CIMENT)])),
        (-2, 34.5, -14, 0, Immeuble(l: 12, corniche: -4.0, lucarne: 2, detail: 1, souches: [Souche(x: 6, z: 4, long: 3, haut: 0.7, mat: BRIQUE), Souche(x: 11.7, z: 4, long: 3.4, haut: 1.1)])),
        // La rue : à gauche, puis à droite.
        (12.5, 28, 90, 15.5, Immeuble(l: 18, corniche: -3.4, etages: 4, detail: 1, eclaire: 0.42, souches: [Souche(x: 0.4, z: 4, long: 3, haut: 1.5), Souche(x: 9, z: 4, long: 3.6, haut: 1.8, mat: CIMENT)])),
        (21.5, 46.5, -90, 15.5, Immeuble(l: 18.5, corniche: -3.2, etages: 4, balcon: true, detail: 1, eclaire: 0.42, souches: [Souche(x: 9, z: 4, long: 3.4, haut: 2.0), Souche(x: 18.1, z: 4, long: 3.4, haut: 2.1, mat: BRIQUE)])),
        (29.5, 38, 9, 27, Immeuble(l: 11, corniche: -5.6, mur: ENDUIT, toit: ZINC, detail: 1, souches: [Souche(x: 3.4, z: 4, long: 3, haut: -0.3)])), (41, 40, -12, 35, Immeuble(l: 13, corniche: -5.0, detail: 1, souches: [Souche(x: 12.6, z: 4, long: 3, haut: 0.7, mat: BRIQUE)])),
        (55, 36, 14, 38.8, Immeuble(l: 13, corniche: -4.6, mur: ENDUIT, toit: ZINC, detail: 1, souches: [Souche(x: 7, z: 4, long: 3, haut: 0.8)])), (69, 38, -8, 38.8, Immeuble(l: 14, corniche: -4.2, detail: 1)),
    ]
    for r in rangs { v.pose(v.immeuble(r.q), en: V3(r.x, 0, r.z), angle: r.angle, plan: 2, oeil: r.oeil) }
}

/// La mer de toits, jusqu'à la brume. Les îlots veillent plus ou moins tard : la nuit, leurs fenêtres vont par grappes.
private func lointain(_ v: Ville) {
    for (z, k) in [(49, 3), (60, 3), (72, 3), (89, 4), (106, 4), (124, 4), (148, 4), (176, 4), (210, 4), (250, 4)] as [(Float, Int)] {
        var x: Float = 19.4 - z * 1.5; let fin: Float = 19.4 + z * 1.5
        while x < fin { let n = 1 + Int(v.h.de(0, 3.4)), veille: Float = v.h.pile(0.4) ? 0.6 : 0.2; var a = v.h.de(8, 38); if v.h.pile(0.5) { a = -a }
            let mur = v.h.pile(0.6) ? PIERRE : v.h.pile(0.5) ? ENDUIT : CIMENT, base = v.h.normale(-6, 1.1); var o = V3(x, 0, z + (a < 0 ? 5 : 0))
            for _ in 0..<n { let l = v.h.de(6, 16), t = v.h.normale(base, 0.7), y = t + 2.7 + 1.4, (za, zb) = k == 3 ? (47.3, 85.6) : (85.9, 420) as (Float, Float)
                // Chaque immeuble tient dans la tranche de son plan : au bord, l'îlot tourne.
                let sort = { (a: Float) in let d = l * sin(rad(a)); return o.z + min(0, d) < za || o.z + max(0, d) + 6.4 > zb }; if sort(a) { a = -a }; if sort(a) { a = 0; o.z = min(max(o.z, za), zb - 6.5) }
                if o.x + l > 7 && o.x < 27 { o.x = 27.5; continue } // la rue
                var q = Immeuble(l: l, corniche: t, brisis: v.h.de(2.1, 3.3), terrasson: v.h.de(10, 24), mur: mur, toit: v.h.pile(0.5) ? ZINC : ARDOISE, etages: 3, lucarne: v.h.un([1, 2, 3, 3]), detail: 0, eclaire: veille)
                q.souches = [Souche(x: 0.4, z: 4, long: v.h.de(1.6, 4.6), haut: y + v.h.de(0.7, 2.8), mat: v.h.un([BRIQUE, ENDUIT, ENDUIT, CIMENT]))]; if l > 10 { q.souches.append(Souche(x: l * v.h.de(0.4, 0.7), z: 4.4, long: v.h.de(1.2, 3), haut: y + v.h.de(0.5, 2), mat: v.h.un([BRIQUE, ENDUIT, CIMENT]))) }
                v.pose(v.immeuble(q), en: o, angle: a, plan: k, oeil: 15.5, use: 0); o += V3(cos(rad(a)), 0, sin(rad(a))) * l }
            x = o.x + v.h.de(0, 5) }
    }
}

/// La rue qui s'enfonce, sur trois cents mètres : ses façades, sa chaussée, ses voitures garées, ses arbres, ses réverbères.
private func rue(_ v: Ville) {
    for gauche in [true, false] { var z: Float = 47.3
        while z < 300 { if let c = [150, 224].first(where: { z > $0 - 7 && z < $0 }) { z = c + 11 } // une rue de traverse, d'où tombe le soleil
            let k = z < 85 ? 3 : 4, l = k == 3 && z > 68 ? 85.6 - z : v.h.de(9, 17), t = v.h.normale(-3.9, 0.6)
            var q = Immeuble(l: l, corniche: t, brisis: v.h.de(2.4, 3), terrasson: 18, toit: v.h.pile(0.4) ? ZINC : ARDOISE, etages: 5, lucarne: v.h.un([1, 2, 3]), detail: k == 3 ? 1 : 0, eclaire: 0.4)
            q.balcon = k == 3 && v.h.pile(0.6); q.souches = [Souche(x: 0.4, z: 4, long: v.h.de(2.4, 4), haut: t + v.h.de(4.6, 6.2), mat: v.h.un([BRIQUE, ENDUIT, CIMENT]))]
            v.pose(v.immeuble(q), en: V3(gauche ? 12.5 : 21.5, 0, gauche ? z : z + l), angle: gauche ? 90 : -90, plan: k, oeil: 15.5, use: 0)
            if k == 4, v.h.pile(0.5) { var c = Corps(); let x: Float = gauche ? 12.5 : 21.5, s: Float = gauche ? 1 : -1; c.face(VOLET, V3(x, RUE + 3.4, z + 2), V3(x, RUE + 3.4, z + 6), V3(x + s * 1.4, RUE + 2.6, z + 6), V3(x + s * 1.4, RUE + 2.6, z + 2)); v.pose(c, en: .zero, plan: 4, oeil: 15.5, use: 0) } // un store
            z += l + (k == 3 && z > 68 ? 0.2 : 0.05) } }
    v.pose(v.immeuble(Immeuble(l: 26, corniche: -5, etages: 4, detail: 0, eclaire: 0.4, souches: [Souche(x: 9, z: 4, long: 3, haut: 1), Souche(x: 19, z: 4, long: 3, haut: 1.4)])), en: V3(5, 0, 318), angle: 4, plan: 4, oeil: 15.5, use: 0)
    let auto = v.s.maille { $0.boite(V3(-0.88, 0.25, 0), V3(0.88, 0.95, 4.3)); $0.boite(V3(-0.76, 0.95, 1.0), V3(0.76, 1.45, 3.6)) }, globe = v.s.maille { $0.tour([V2(0.02, -0.3), V2(0.26, -0.18), V2(0.3, 0), V2(0.2, 0.22), V2(0.02, 0.3)], cotes: 10) }
    var c = Corps()
    for x in [12.5, 19.9] as [Float] { c.bloc(CIMENT, V3(x, RUE, 88), X * 1.6, Y * 0.14, Z * 226) } // les trottoirs
    for x in [15.0, 19.0] as [Float] { var z: Float = 90; while z < 312 { if v.h.pile(0.72) { c.choses.append(Chose(maille: auto, matiere: AUTO, p: V3(x + v.h.de(-0.1, 0.1), RUE, z), e: V3(1, v.h.de(0.95, 1.25), 1), alea: v.h.de(0, 1))) }; z += v.h.de(5, 6.4) } }
    for z in [118, 171, 196, 262] as [Float] { c.choses.append(Chose(maille: auto, matiere: AUTO, p: V3(17, RUE, z), e: V3(1, 1.1, 1), alea: v.h.de(0, 1))) }
    for (x, z0) in [(14.0, 94), (20.0, 106)] as [(Float, Float)] { for i in 0..<8 { let z = z0 + 26 * Float(i); c.tube(FER, [V3(x, RUE, z), V3(x, RUE + 7, z)], 0.07, cotes: 5); c.choses.append(Chose(maille: globe, matiere: GLOBE, p: V3(x, RUE + 7.2, z), e: V3(1.2, 1.2, 1.2), alea: 0)) } }
    v.pose(c, en: .zero, plan: 4, oeil: 15.5, use: 0)
    // Un rang d'arbres de chaque côté, qui laisse voir la chaussée.
    for (cote, premier) in [(13.9, 52), (20.2, 63)] as [(Float, Float)] { var z = premier; while z < 290 { let k = z < 86 ? 3 : 4, h = v.h.de(-12, -9.5), r = v.h.de(1.7, 2.3)
        if !v.h.pile(0.2), abs(z - 86) > 3 { var c = Corps(); for _ in 0..<26 { let d = unit(V3(v.h.normale(), v.h.normale(), v.h.normale())) * v.h.de(0.3, 1); c.choses.append(Chose(maille: v.feuillage, matiere: FEUILLE, p: V3(d.x * r, h - r * 1.3 + d.y * r * 1.3, d.z * r), r: tourne(d, d.x * 9), e: V3(1, 0.8, 1) * v.h.de(0.8, 1.2), alea: v.h.de(0, 1))) }
            c.tube(BOIS, [V3(0, RUE, 0), V3(0, h - r * 2, 0)], 0.14); v.pose(c, en: V3(cote + v.h.de(-0.3, 0.3), 0, z), plan: k, oeil: 15.5, use: 0) }
        z += v.h.de(9, 14) } }
    // La lumière de la rue monte du pavé vers les façades, par longs bandeaux ; celle de deux autres rues, qu'on ne voit pas.
    for (x, l, z0, z1, f) in [(17, 2, 18, 47, 9), (17, 2, 47, 86, 11), (17, 2, 86, 180, 13), (17, 2, 180, 310, 13), (-3, 10, 26.6, 28.4, 6), (46, 16, 28.5, 31.5, 7), (30, 90, 88, 90, 7)] as [(Float, Float, Float, Float, Float)] {
        v.s.lampe(V3(x, RUE + 2, (z0 + z1) / 2) * U, X * l * U, Z * -(z1 - z0) / 2 * U, force: f, groupe: 0) }
}

/// Au loin, une colline toute bâtie, à l'échelle de la distance où on la pose, avec le clocher d'une paroisse ; et un dôme, plus près.
private func colline(_ v: Ville) {
    let ici: Float = 71.3, bas = V3(-60, 190, 0), l = PLANS[4] * U
    let haut = { (x: Float, z: Float) -> Float in let d = (x - ici - 4) / (x < ici + 4 ? 32 : 46); return -3 + 11.5 * exp(-d * d * 1.3) * lisse(262, 318, z) + 0.8 * bruit(V3(x * 0.12, z * 0.05, 3)) }
    v.s.pose(v.s.maille { $0.grille(300, 60) { a, b in let x = mix(bas.x, bas.y, a), z = mix(258, 345, b); return V3(x, haut(x, z), z) * U } }, SOL, en: .zero, libre: V4(0.2, 1, 0, 0))
    let corps = v.s.maille { $0.boite(V3(-0.5, -1, -0.4), V3(0.5, 0.8, 0.4)) }
    let toit = v.s.maille { m in let a = [V3(-0.51, 0.8, -0.41), V3(0.51, 0.8, -0.41), V3(0.51, 0.8, 0.41), V3(-0.51, 0.8, 0.41)], b = [V3(-0.47, 1.06, -0.26), V3(0.47, 1.06, -0.26), V3(0.47, 1.06, 0.26), V3(-0.47, 1.06, 0.26)]; for i in 0..<4 { m.face(a[i], a[(i + 1) % 4], b[(i + 1) % 4], b[i]) }; m.face(b[0], b[1], V3(0.47, 1.14, 0), V3(-0.47, 1.14, 0)); m.face(b[3], b[2], V3(0.47, 1.14, 0), V3(-0.47, 1.14, 0)); m.boite(V3(0.36, 0.9, -0.3), V3(0.44, 1.42, 0.25)) }
    let carreau = [1, 1, 2].map { e in v.s.maille { $0.face(V3(-0.5, 0, 0), V3(0.5, 0, 0), V3(0.5, 1, 0), V3(-0.5, 1, 0), uv: V2(0.99, 1)); v.vitres += 1; for i in $0.sommets.indices { $0.sommets[i].u += Float(v.vitres * 4 + e) + 0.004 } } }
    for r in 0..<13 { let z = mix(262, 318, Float(r) / 12); var x: Float = -30; let a = v.h.de(-20, 20)
        while x < 175 { let l = v.h.de(2.2, 5.4), h = v.h.de(2.8, 5.2) * (v.h.pile(0.08) ? 1.3 : 1); x += l * 1.02; if v.h.pile(0.08) { x += v.h.de(1, 3) }; if abs(x - ici) < 4 && r > 8 { continue }
            let p = V3(x, haut(x, z) + 0.6, z + v.h.de(-1.5, 1.5)), t = tourne(Y, -rad(a + v.h.de(-14, 14))), l4 = V4(v.h.de(0, 1), 1, 0, 0)
            v.s.poseEcran(corps, v.h.un([PIERRE, PIERRE, ENDUIT, CIMENT]), en: p * U, plan: PLANS[4] * U, t, echelle: V3(l, h, 4) * U, libre: l4); v.s.poseEcran(toit, v.h.pile(0.6) ? ZINC : ARDOISE, en: p * U, plan: PLANS[4] * U, t, echelle: V3(l, h, 4) * U, libre: l4)
            for _ in 0..<3 where v.h.pile(0.4) { v.s.poseEcran(v.h.un(carreau), VITRE, en: (p + t * V3(v.h.de(-0.38, 0.38) * l, v.h.de(-0.1, 0.6) * h, -1.68)) * U, plan: PLANS[4] * U, t, echelle: V3(0.42, 0.6, 1) * U, libre: V4(0, 0, PLANS[4] * U, 15.5 * U)) } } }
    // Une église de quartier : la nef sous son ardoise, et à côté une tour carrée, ses baies ouvertes, sa flèche courte.
    let nef = v.s.maille { m in m.boite(V3(-6, -14, 0), V3(6, 11, 34)); m.boite(V3(-9, -14, 4), V3(9, 6, 34)); m.face(V3(-6, 11, 0), V3(6, 11, 0), V3(0, 19, 0), V3(0, 19, 0))
        m.boite(V3(7, -14, -2), V3(14, 26, 5)); for (x, z) in [(7, -2), (12, -2), (7, 3), (12, 3)] as [(Float, Float)] { m.boite(V3(x, 26, z), V3(x + 2, 33, z + 2)) }; m.boite(V3(9.9, 26, -2), V3(11.1, 33, -1)); m.boite(V3(6.6, 33, -2.4), V3(14.4, 34.4, 5.4)) }
    let combles = v.s.maille { m in for s in [-1, 1] as [Float] { m.face(V3(0, 19.2, 0), V3(0, 19.2, 34), V3(s * 6.6, 10.6, 34), V3(s * 6.6, 10.6, 0)); m.face(V3(s * 6, 9, 4), V3(s * 6, 9, 34), V3(s * 9.4, 5.8, 34), V3(s * 9.4, 5.8, 4)) }
        let p = [V3(6.8, 34.4, -2.2), V3(14.2, 34.4, -2.2), V3(14.2, 34.4, 5.2), V3(6.8, 34.4, 5.2)]; for i in 0..<4 { m.triangle(p[i], p[(i + 1) % 4], V3(10.5, 43, 1.5)) } }
    for (m, k) in [(nef, PIERRE), (combles, ARDOISE)] { v.s.poseEcran(m, k, en: V3(ici, haut(ici, 316) - 0.6, 312) * U, plan: l, tourne(Y, rad(24)), echelle: V3(1, 1, 1) * 0.30 * U, libre: V4(0.3, 1, 0, 0)) }
    // Le dôme : un tambour à pilastres, une calotte d'ardoise à côtes, un lanternon.
    let murs = v.s.maille { m in m.boite(V3(-11, -20, -9), V3(11, -4.5, 12)); m.boite(V3(-8.6, -5, -8.6), V3(8.6, -2.6, 8.6)); m.tour([V2(7, -3), V2(7, 2.6), V2(7.5, 2.6), V2(7.5, 3.2), V2(6.9, 3.3)], cotes: 40); for i in 0..<16 { let a = Float(i) / 16 * 2 * .pi; m.tube([V3(7.1 * cos(a), -2.6, 7.1 * sin(a)), V3(7.1 * cos(a), 2.7, 7.1 * sin(a))], [0.45, 0.45], cotes: 8) }; m.tour([V2(1.5, 9.4), V2(1.35, 12), V2(1.7, 12), V2(1.6, 12.4)], cotes: 14) }
    let calotte = v.s.maille { m in m.tour((0...16).map { i in let a = Float(i) / 16 * 1.42; return V2(6.8 * cos(a), 3.3 + 6.4 * sin(a)) }, cotes: 48); for i in 0..<16 { let b = Float(i) / 16 * 2 * .pi; m.tube((0...10).map { j in let a = Float(j) / 10 * 1.35, r = 6.85 * cos(a); return V3(r * cos(b), 3.3 + 6.45 * sin(a), r * sin(b)) }, [Float](repeating: 0.16, count: 11), cotes: 6) }; m.tour([V2(1.6, 12.4), V2(1.2, 13.4), V2(0.3, 14), V2(0.05, 16.5)], cotes: 12) }
    for (m, k) in [(murs, PIERRE), (calotte, ARDOISE)] { v.s.poseEcran(m, k, en: V3(49.2, -1.5, 222) * U, plan: l, tourne(Y, 0.4), echelle: V3(1, 1, 1) * U, libre: V4(0.35, 1, 0, 0)) }
}
