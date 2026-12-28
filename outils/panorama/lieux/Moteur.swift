// Peint un lieu de la page d'accueil par lancer de rayons, sur la carte graphique du Mac :
//   ./peindre.sh toits dossier [échelle] [regards] [plans] [gauche,droite]
// écrit des images brutes (RGBA, première ligne en haut) que `../encode.py` range dans assets/home.
//
// Le monde est en vraies trois dimensions. L'œil est à l'origine des hauteurs (y = 0 à l'horizon), regarde vers
// z croissant, et glisse vers la droite de 0 à `COURSE`. Chaque plan est une tranche de profondeur, vue droit
// devant : une abscisse du monde tombe toujours sur la même colonne de l'image, que la page n'a plus qu'à
// déplacer. Un objet plus près ou plus loin que son plan y paraîtrait donc trop étroit ou trop large :
// `Scene.pose` le corrige.
import Foundation
import Metal
import simd

typealias V2 = SIMD2<Float>
typealias V3 = SIMD3<Float>
typealias V4 = SIMD4<Float>
let FOCALE: Float = 1.15, HORIZON: Float = 0.55, LARGE: Float = 2.4, VOYAGE: Float = 5.2
let COURSE: Float = VOYAGE * 6 / FOCALE // ce que parcourt l'œil, en unités du monde : 27,13

// MARK: Hasard et bruits, reproductibles

struct Hasard: RandomNumberGenerator {
    var s: UInt64
    init(_ graine: Int) { s = UInt64(bitPattern: Int64(graine)) &* 0x9E37_79B9_7F4A_7C15 ^ 0xD1B5_4A32_D192_ED03 }
    mutating func next() -> UInt64 { s &+= 0x9E37_79B9_7F4A_7C15; var z = s; z = (z ^ (z >> 30)) &* 0xBF58_476D_1CE4_E5B9; z = (z ^ (z >> 27)) &* 0x94D0_49BB_1331_11EB; return z ^ (z >> 31) }
    mutating func de(_ a: Float, _ b: Float) -> Float { a + (b - a) * Float(next() >> 40) / 16_777_216 }
    mutating func normale(_ m: Float = 0, _ e: Float = 1) -> Float { m + e * (-2 * log(max(1e-7, de(0, 1)))).squareRoot() * cos(2 * .pi * de(0, 1)) }
    mutating func un<T>(_ a: [T]) -> T { a[Int(next() % UInt64(a.count))] }
    mutating func pile(_ p: Float) -> Bool { de(0, 1) < p }
}
func fract(_ x: Float) -> Float { x - x.rounded(.down) }
func mix(_ a: Float, _ b: Float, _ t: Float) -> Float { a + (b - a) * t }
func mix(_ a: V3, _ b: V3, _ t: Float) -> V3 { a + (b - a) * t }
func lisse(_ a: Float, _ b: Float, _ x: Float) -> Float { let t = min(1, max(0, (x - a) / (b - a))); return t * t * (3 - 2 * t) }
private func grain(_ x: Int, _ y: Int, _ z: Int, _ g: Int) -> V3 {
    var h = UInt64(bitPattern: Int64(x &* 73_856_093 ^ y &* 19_349_663 ^ z &* 83_492_791 ^ g &* 2_654_435_761)); h ^= h >> 31; h = h &* 0xBF58_476D_1CE4_E5B9; h ^= h >> 29; h = h &* 0x94D0_49BB_1331_11EB; h ^= h >> 32
    return V3(Float(h & 0xFFFF), Float((h >> 16) & 0xFFFF), Float((h >> 32) & 0xFFFF)) / 32767.5 - 1
}
/// Bruit de gradient, de -1 à 1 environ.
func bruit(_ p: V3, _ graine: Int = 0) -> Float {
    let i = p.rounded(.down), f = p - i, u = f * f * f * (f * (f * 6 - 15) + 10), a = (Int(i.x), Int(i.y), Int(i.z))
    var r: Float = 0
    for k in 0..<8 { let c = (k & 1, (k >> 1) & 1, k >> 2), v = V3(Float(c.0), Float(c.1), Float(c.2)), w = mix3(V3(repeating: 1) - u, u, v); r += w.x * w.y * w.z * simd_dot(grain(a.0 + c.0, a.1 + c.1, a.2 + c.2, graine), f - v) }
    return 1.6 * r
}
private func mix3(_ a: V3, _ b: V3, _ t: V3) -> V3 { a + (b - a) * t }
func fbm(_ p: V3, _ n: Int, _ graine: Int = 0) -> Float { var a: Float = 0, b: Float = 0.5, q = p; for i in 0..<n { a += b * bruit(q, graine + i); q *= 2.03; b *= 0.5 }; return a }

// MARK: Mailles

struct Sommet { var x, y, z, nx, ny, nz, u, v: Float }

/// Une maille de triangles. Les normales sont lissées par `lisser`, ou à plat pour les faces ajoutées telles quelles.
struct Maille {
    var sommets: [Sommet] = [], indices: [UInt32] = []
    mutating func point(_ p: V3, _ n: V3 = .zero, _ uv: V2 = .zero) -> UInt32 { sommets.append(Sommet(x: p.x, y: p.y, z: p.z, nx: n.x, ny: n.y, nz: n.z, u: uv.x, v: uv.y)); return UInt32(sommets.count - 1) }
    mutating func triangle(_ a: V3, _ b: V3, _ c: V3, _ ua: V2 = .zero, _ ub: V2 = .zero, _ uc: V2 = .zero) { let n = simd_normalize(simd_cross(b - a, c - a)); indices += [point(a, n, ua), point(b, n, ub), point(c, n, uc)] }
    /// Quatre coins dans l'ordre ; uv de (0,0) à (1,1), ou à l'échelle donnée.
    mutating func face(_ a: V3, _ b: V3, _ c: V3, _ d: V3, uv e: V2 = V2(1, 1)) { let n = simd_normalize(simd_cross(b - a, d - a)); let i = [point(a, n, .zero), point(b, n, V2(e.x, 0)), point(c, n, e), point(d, n, V2(0, e.y))]; indices += [i[0], i[1], i[2], i[0], i[2], i[3]] }
    /// Boîte entre deux coins.
    mutating func boite(_ a: V3, _ b: V3) {
        let (x, y, z, X, Y, Z) = (a.x, a.y, a.z, b.x, b.y, b.z), d = b - a
        face(V3(x, y, z), V3(X, y, z), V3(X, Y, z), V3(x, Y, z), uv: V2(d.x, d.y)); face(V3(X, y, Z), V3(x, y, Z), V3(x, Y, Z), V3(X, Y, Z), uv: V2(d.x, d.y))
        face(V3(x, y, Z), V3(x, y, z), V3(x, Y, z), V3(x, Y, Z), uv: V2(d.z, d.y)); face(V3(X, y, z), V3(X, y, Z), V3(X, Y, Z), V3(X, Y, z), uv: V2(d.z, d.y))
        face(V3(x, Y, z), V3(X, Y, z), V3(X, Y, Z), V3(x, Y, Z), uv: V2(d.x, d.z)); face(V3(x, y, Z), V3(X, y, Z), V3(X, y, z), V3(x, y, z), uv: V2(d.x, d.z))
    }
    /// Corps de révolution autour de y : des couples (rayon, hauteur). `lissee` faux : arêtes vives entre anneaux.
    mutating func tour(_ profil: [V2], cotes: Int = 24, centre: V3 = .zero) {
        for k in 0..<(profil.count - 1) { let (p, q) = (profil[k], profil[k + 1]), t = q - p, n2 = simd_normalize(V2(t.y, -t.x) + V2(1e-6, 0)); var ligne: [UInt32] = []
            for i in 0...cotes { let a = 2 * .pi * Float(i) / Float(cotes), s = V2(cos(a), sin(a)), n = V3(n2.x * s.x, n2.y, n2.x * s.y); ligne += [point(centre + V3(p.x * s.x, p.y, p.x * s.y), n, V2(Float(i) / Float(cotes), p.y)), point(centre + V3(q.x * s.x, q.y, q.x * s.y), n, V2(Float(i) / Float(cotes), q.y))] }
            for i in 0..<cotes { let j = 2 * i; indices += [ligne[j], ligne[j + 1], ligne[j + 2], ligne[j + 2], ligne[j + 1], ligne[j + 3]] } }
    }
    /// Tube le long d'un chemin ; un rayon par point ; u : tour, v : longueur.
    mutating func tube(_ chemin: [V3], _ rayons: [Float], cotes: Int = 10) {
        guard chemin.count > 1 else { return }
        var base = UInt32(0), avant = V3(0, 0, 1), long: Float = 0
        for (k, p) in chemin.enumerated() { let t = simd_normalize(chemin[min(k + 1, chemin.count - 1)] - chemin[max(k - 1, 0)]); if abs(simd_dot(t, avant)) > 0.98 { avant = V3(1, 0, 0) }; let s = simd_normalize(simd_cross(t, avant)), b = simd_cross(s, t); avant = b; if k > 0 { long += simd_length(p - chemin[k - 1]) }
            for i in 0...cotes { let a = 2 * .pi * Float(i) / Float(cotes), n = s * cos(a) + b * sin(a), j = point(p + n * rayons[k], n, V2(Float(i) / Float(cotes), long)); if k == 0 && i == 0 { base = j } } }
        let n = UInt32(cotes + 1); for k in 0..<UInt32(chemin.count - 1) { for i in 0..<UInt32(cotes) { let j = base + k * n + i; indices += [j, j + 1, j + n, j + n, j + 1, j + n + 1] } }
    }
    /// Un relief : `f(u, v)` rend un point pour u et v de 0 à 1. Normales lissées.
    mutating func grille(_ nu: Int, _ nv: Int, _ f: (Float, Float) -> V3) {
        var pts = [V3](repeating: .zero, count: (nu + 1) * (nv + 1)); pts.withUnsafeMutableBufferPointer { b in let c = b; DispatchQueue.concurrentPerform(iterations: nv + 1) { j in for i in 0...nu { c[j * (nu + 1) + i] = f(Float(i) / Float(nu), Float(j) / Float(nv)) } } }
        let base = UInt32(sommets.count), l = nu + 1
        for j in 0...nv { for i in 0...nu { let dx = pts[j * l + min(i + 1, nu)] - pts[j * l + max(i - 1, 0)], dy = pts[min(j + 1, nv) * l + i] - pts[max(j - 1, 0) * l + i]; var n = simd_normalize(simd_cross(dy, dx)); if n.y < 0 { n = -n }; _ = point(pts[j * l + i], n, V2(Float(i) / Float(nu), Float(j) / Float(nv))) } }
        for j in 0..<nv { for i in 0..<nu { let k = base + UInt32(j * l + i), m = UInt32(l); indices += [k, k + m, k + 1, k + 1, k + m, k + m + 1] } }
    }
    /// Normales moyennées entre sommets confondus : pour une forme molle faite de faces.
    mutating func lisser() {
        struct Cle: Hashable { var x, y, z: Int32 }; func cle(_ s: Sommet) -> Cle { Cle(x: Int32((s.x * 8192).rounded()), y: Int32((s.y * 8192).rounded()), z: Int32((s.z * 8192).rounded())) }
        var somme: [Cle: V3] = [:]
        for t in stride(from: 0, to: indices.count, by: 3) { let s = (0..<3).map { sommets[Int(indices[t + $0])] }, p = s.map { V3($0.x, $0.y, $0.z) }, n = simd_cross(p[1] - p[0], p[2] - p[0]); for q in s { somme[cle(q), default: .zero] += n } }
        for i in sommets.indices { let n = simd_normalize(somme[cle(sommets[i])] ?? V3(0, 1, 0)); sommets[i].nx = n.x; sommets[i].ny = n.y; sommets[i].nz = n.z }
    }
    mutating func joindre(_ m: Maille) { let b = UInt32(sommets.count); sommets += m.sommets; indices += m.indices.map { $0 + b } }
    /// Déplace chaque sommet, sans toucher aux normales.
    mutating func plier(_ f: (V3) -> V3) { for i in sommets.indices { let p = f(V3(sommets[i].x, sommets[i].y, sommets[i].z)); sommets[i].x = p.x; sommets[i].y = p.y; sommets[i].z = p.z } }
}

// MARK: Le monde

struct Pose { var a, b, c, d: V4; var maille, matiere, masque, libre: UInt32 }
struct Lampe { var centre, u, v: V4 }
/// Distance, tranche de profondeur, bas et haut dans la page, points par hauteur de page. `bords` : les abscisses
/// de l'image, si ce n'est pas un plan du voyage mais une image à part (plan 5 : `u_own` dans la page).
struct Plan { var z, za, zb, bas, haut: Float; var points: Float; var bords: (Float, Float)? = nil }

func tourne(_ axe: V3, _ angle: Float) -> simd_float3x3 { simd_float3x3(simd_quatf(angle: angle, axis: simd_normalize(axe))) }

final class Scene {
    var mailles: [Maille] = [], poses: [Pose] = [], lampes: [Lampe] = []
    var plans: [Plan] = []
    var sol: Float = 0.25 // ce que renvoie le vide sous l'horizon
    func maille(_ m: Maille) -> Int { mailles.append(m); return mailles.count - 1 }
    func maille(_ f: (inout Maille) -> Void) -> Int { var m = Maille(); f(&m); return maille(m) }
    /// Pose une maille. `libre` : l'aléa, puis trois nombres que la matière peut lire. `ombre` : invisible, mais fait de l'ombre.
    func pose(_ m: Int, _ matiere: Int, en p: V3, _ r: simd_float3x3 = matrix_identity_float3x3, echelle e: V3 = V3(1, 1, 1), libre l: V4 = .zero, ombre: Bool = false) {
        let (a, b, c) = (r.columns.0 * e.x, r.columns.1 * e.y, r.columns.2 * e.z)
        poses.append(Pose(a: V4(a, l.x), b: V4(b, l.y), c: V4(c, l.z), d: V4(p, l.w), maille: UInt32(m), matiere: UInt32(matiere), masque: ombre ? 2 : 1, libre: 0))
    }
    /// La même, redressée pour un plan de distance `z` : à la profondeur p.z, l'objet garde ses vraies proportions à l'écran.
    func poseEcran(_ m: Int, _ matiere: Int, en p: V3, plan z: Float, _ r: simd_float3x3 = matrix_identity_float3x3, echelle e: V3 = V3(1, 1, 1), libre l: V4 = .zero) {
        let k = z / p.z; var (a, b, c) = (r.columns.0 * e.x, r.columns.1 * e.y, r.columns.2 * e.z); a.x *= k; b.x *= k; c.x *= k
        poses.append(Pose(a: V4(a, l.x), b: V4(b, l.y), c: V4(c, l.z), d: V4(p, l.w), maille: UInt32(m), matiere: UInt32(matiere), masque: 1, libre: 0))
    }
    /// Un quadrilatère qui éclaire du côté de u × v. Trois groupes : 0, 1, 2.
    func lampe(_ centre: V3, _ u: V3, _ v: V3, force: Float, groupe: Int) { lampes.append(Lampe(centre: V4(centre, force), u: V4(u, Float(groupe)), v: V4(v, 0))) }
}

// MARK: La peinture

struct Cadre { var cadre: V4; var z, za, zb, sol: Float; var w, h, x, y, large, regards, graine, rebonds, lampes: UInt32; var l0: UInt32 = 0, l1: UInt32 = 0, l2: UInt32 = 0 }

func attends(_ b: MTLCommandBuffer) { b.commit(); b.waitUntilCompleted(); if let e = b.error { fatalError("\(e)") } }

final class Peintre {
    let carte = MTLCreateSystemDefaultDevice()!, file: MTLCommandQueue, calcul: MTLComputePipelineState, scene: Scene
    var tampons: [MTLBuffer] = [], prims: [MTLAccelerationStructure] = [], monde: MTLAccelerationStructure!
    init(_ scene: Scene, lieu: String) throws {
        self.scene = scene; file = carte.makeCommandQueue()!
        let ici = URL(fileURLWithPath: #filePath).deletingLastPathComponent(), lis = { try String(contentsOf: ici.appendingPathComponent($0), encoding: .utf8) }
        let lui = try lis("\(lieu).metal"), reglages = MTLCompileOptions(); if lui.contains("float densite(") { reglages.preprocessorMacros = ["NUEES": NSNumber(value: 1)] }
        let biblio = try carte.makeLibrary(source: lis("moteur.metal") + "\n#line 1 \"\(lieu).metal\"\n" + lui, options: reglages)
        calcul = try carte.makeComputePipelineState(function: biblio.makeFunction(name: "peint")!)
        batit()
    }
    private func tampon<T>(_ a: [T]) -> MTLBuffer { a.isEmpty ? carte.makeBuffer(length: 256)! : a.withUnsafeBytes { carte.makeBuffer(bytes: $0.baseAddress!, length: $0.count, options: .storageModeShared)! } }
    private func structure(_ d: MTLAccelerationStructureDescriptor) -> MTLAccelerationStructure {
        let t = carte.accelerationStructureSizes(descriptor: d), s = carte.makeAccelerationStructure(size: t.accelerationStructureSize)!, brouillon = carte.makeBuffer(length: max(t.buildScratchBufferSize, 16), options: .storageModePrivate)!
        let b = file.makeCommandBuffer()!, e = b.makeAccelerationStructureCommandEncoder()!; e.build(accelerationStructure: s, descriptor: d, scratchBuffer: brouillon, scratchBufferOffset: 0); e.endEncoding(); attends(b); return s
    }
    private func batit() {
        var sommets: [Sommet] = [], indices: [UInt32] = [], table: [SIMD2<UInt32>] = []
        for m in scene.mailles { table.append(SIMD2(UInt32(sommets.count), UInt32(indices.count))); sommets += m.sommets; indices += m.indices }
        tampons = [tampon(sommets), tampon(indices), tampon(table), tampon(scene.poses), tampon(scene.lampes)]
        for (k, m) in scene.mailles.enumerated() {
            let g = MTLAccelerationStructureTriangleGeometryDescriptor(); g.vertexBuffer = tampons[0]; g.vertexBufferOffset = Int(table[k].x) * 32; g.vertexStride = 32; g.vertexFormat = .float3; g.indexBuffer = tampons[1]; g.indexBufferOffset = Int(table[k].y) * 4; g.indexType = .uint32; g.triangleCount = m.indices.count / 3; g.opaque = true
            let d = MTLPrimitiveAccelerationStructureDescriptor(); d.geometryDescriptors = [g]; prims.append(structure(d))
        }
        var liste = [MTLAccelerationStructureInstanceDescriptor](repeating: MTLAccelerationStructureInstanceDescriptor(), count: scene.poses.count)
        for (i, p) in scene.poses.enumerated() { let f = { (v: V4) in MTLPackedFloat3Make(v.x, v.y, v.z) }; liste[i].transformationMatrix = MTLPackedFloat4x3(columns: (f(p.a), f(p.b), f(p.c), f(p.d))); liste[i].mask = p.masque; liste[i].options = .opaque; liste[i].accelerationStructureIndex = p.maille }
        let d = MTLInstanceAccelerationStructureDescriptor(); d.instancedAccelerationStructures = prims; d.instanceCount = liste.count; d.instanceDescriptorBuffer = tampon(liste); monde = structure(d)
        print("monde : \(scene.mailles.count) mailles, \(indices.count / 3) triangles, \(scene.poses.count) poses, \(scene.lampes.count) lampes")
    }
    /// Un plan, en trois images : `plan` (teinte, couverture), `jour` (matin, midi, soir, ciel, en racine) et `nuit` (trois groupes de lampes, en racine).
    func peint(_ k: Int, dossier: URL, lieu: String, echelle: Float, regards: Int, bornes: (Float, Float)?) throws {
        let p = scene.plans[k]; var (x0, x1) = p.bords ?? (-LARGE / 2 - 0.1, VOYAGE * 6 / p.z + LARGE / 2 + 0.1); if let b = bornes, p.bords == nil { (x0, x1) = (max(x0, b.0 * 6 / p.z - LARGE / 2 - 0.1), min(x1, b.1 * 6 / p.z + LARGE / 2 + 0.1)) }
        let dens = p.points * echelle, W = Int(((x1 - x0) * dens).rounded()), H = Int(((p.haut - p.bas) * dens).rounded()), pas = 256, debut = Date()
        var sorties = [[UInt8]](repeating: [UInt8](repeating: 0, count: W * H * 4), count: 3), graine = UInt32(1)
        for y in stride(from: 0, to: H, by: pas) { for x in stride(from: 0, to: W, by: pas) {
            let acc = (0..<3).map { _ in carte.makeBuffer(length: pas * pas * 16, options: .storageModeShared)! }; acc.forEach { memset($0.contents(), 0, $0.length) }
            var fait = 0, lot = 2
            while fait < regards { lot = min(lot, regards - fait); graine += 1
                var c = Cadre(cadre: V4(x0, p.bas, x1 - x0, p.haut - p.bas), z: p.z, za: p.za, zb: p.zb, sol: scene.sol, w: UInt32(W), h: UInt32(H), x: UInt32(x), y: UInt32(y), large: UInt32(pas), regards: UInt32(lot), graine: graine, rebonds: 4, lampes: UInt32(scene.lampes.count))
                let b = file.makeCommandBuffer()!, e = b.makeComputeCommandEncoder()!; e.setComputePipelineState(calcul); e.setBytes(&c, length: MemoryLayout<Cadre>.stride, index: 0); e.setAccelerationStructure(monde, bufferIndex: 1); e.useResources(prims, usage: .read)
                for (i, t) in (tampons + acc).enumerated() { e.setBuffer(t, offset: 0, index: 2 + i) }
                e.dispatchThreads(MTLSize(width: pas, height: pas, depth: 1), threadsPerThreadgroup: MTLSize(width: 8, height: 8, depth: 1)); e.endEncoding(); let t0 = Date(); attends(b); fait += lot
                let ms = Date().timeIntervalSince(t0); if ms < 0.08 { lot *= 2 } else if ms > 0.35 { lot = max(1, lot / 2) } } // l'écran du Mac reste vivant
            let lu = acc.map { $0.contents().bindMemory(to: V4.self, capacity: pas * pas) }
            for j in 0..<min(pas, H - y) { for i in 0..<min(pas, W - x) { let s = j * pas + i, a = lu[0][s], n = max(a.w, 1), q = ((H - 1 - y - j) * W + x + i) * 4; if a.w == 0 { continue }
                let sort = { (v: Float) -> UInt8 in UInt8(min(255, max(0, (v * 255 + 0.5)))) }, srgb = { (v: Float) in v <= 0.0031308 ? 12.92 * v : 1.055 * pow(v, 1 / 2.4) - 0.055 }
                for v in 0..<3 { sorties[0][q + v] = sort(srgb(a[v] / n)); sorties[2][q + v] = sort((lu[2][s][v] / n).squareRoot()) }; sorties[0][q + 3] = sort(a.w / Float(fait)); sorties[2][q + 3] = 255
                for v in 0..<4 { sorties[1][q + v] = sort((lu[1][s][v] / n).squareRoot()) } } }
        } }
        for (nom, px) in zip(["plan", "jour", "nuit"], sorties) where nom != "nuit" || px.enumerated().contains(where: { $0.offset % 4 != 3 && $0.element > 3 }) { try Data(px).write(to: dossier.appendingPathComponent("\(lieu)-\(nom)-\(k).\(W)x\(H).rgba")) }
        print("\(lieu) plan \(k) : \(W) × \(H), \(regards) regards, \(String(format: "%.1f", Date().timeIntervalSince(debut))) s"); fflush(stdout)
    }
}

@main struct Atelier {
    static func main() throws {
        let a = CommandLine.arguments; guard a.count > 2 else { print("usage : peindre.sh lieu dossier [échelle] [regards] [plans] [gauche,droite]"); exit(2) }
        let lieux: [String: () -> Scene] = LIEUX, lieu = a[1]; guard let monter = lieux[lieu] else { print("lieux : \(lieux.keys.sorted())"); exit(2) }
        let dossier = URL(fileURLWithPath: a[2]); try FileManager.default.createDirectory(at: dossier, withIntermediateDirectories: true)
        let echelle = a.count > 3 ? Float(a[3])! : 1, regards = a.count > 4 ? Int(a[4])! : 128
        let debut = Date(), scene = monter(); print("modelé en \(String(format: "%.1f", Date().timeIntervalSince(debut))) s")
        let plans = a.count > 5 && a[5] != "-" ? a[5].split(separator: ",").map { Int($0)! } : Array(scene.plans.indices), bornes = a.count > 6 ? a[6].split(separator: ",").map { Float($0)! } : []
        let peintre = try Peintre(scene, lieu: lieu)
        for k in plans { try peintre.peint(k, dossier: dossier, lieu: lieu, echelle: echelle, regards: regards, bornes: bornes.count == 2 ? (bornes[0], bornes[1]) : nil) }
    }
}
