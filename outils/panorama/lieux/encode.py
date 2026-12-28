#!/usr/bin/env python3
"""Range les images de `peindre.sh` en AVIF : python3 encode.py lieu dossier [sortie] [qualité] [vitesse]

`plan` : la vraie teinte (sRGB) et la couverture. `jour` : matin, midi, soir et ciel, en racine, aux sept
dixièmes. `nuit` : les trois groupes de lampes, à moitié finesse, chaque plan réduit à ce qui y est éclairé,
tous dans une image ; leur place est écrite dans `src/pages/lands/<lieu>.js` (`nook`). `own` : le plan 5 s'il y en a
un, matin, midi, soir et couverture. Les points transparents
prennent la couleur de leur voisinage : aucun bord ne déteint. Demande Pillow 11.3 et numpy."""
import pathlib, re, sys
import numpy as np
from PIL import Image

KEYS = {"toits": "roofs", "foret": "forest", "sommets": "peaks"}
lieu, source = sys.argv[1], pathlib.Path(sys.argv[2])
root = pathlib.Path(__file__).resolve().parents[3]
out = pathlib.Path(sys.argv[3]) if len(sys.argv) > 3 and sys.argv[3] != "-" else root / "assets/home"
quality, speed = int(sys.argv[4]) if len(sys.argv) > 4 else 84, int(sys.argv[5]) if len(sys.argv) > 5 else 3
key, total = KEYS.get(lieu, lieu), 0
out.mkdir(parents=True, exist_ok=True)


def read(kind, k):
    found = sorted(source.glob(f"{lieu}-{kind}-{k}.*.rgba"), key=lambda f: f.stat().st_mtime)
    if not found:
        return None
    w, h = map(int, found[-1].name.split(".")[1].split("x"))
    return np.fromfile(found[-1], np.uint8).reshape(h, w, 4).astype(np.float32)


def fill(px, seen):
    """Du plus fin au plus grossier : chaque point vide prend la moyenne des points pleins autour."""
    h, w, n = px.shape
    out_, known, step = np.where(seen[..., None], px, 0), seen.copy(), 2
    base = np.concatenate([out_, seen[..., None].astype(np.float32)], 2)
    level = base
    while not known.all() and step <= 4096:
        hh, ww = -(-level.shape[0] // 2), -(-level.shape[1] // 2)
        pad = np.zeros((hh * 2, ww * 2, n + 1), np.float32)
        pad[: level.shape[0], : level.shape[1]] = level
        level = pad.reshape(hh, 2, ww, 2, n + 1).sum((1, 3))
        full = level[..., n] > 0
        mean = level[..., :n] / np.maximum(level[..., n:], 1e-6)
        yy, xx = np.nonzero(~known)
        good = full[yy // step, xx // step]
        yy, xx = yy[good], xx[good]
        out_[yy, xx], known[yy, xx] = mean[yy // step, xx // step], True
        step *= 2
    return out_


def save(name, px, alpha=True):
    global total
    img = Image.fromarray(np.rint(np.clip(px, 0, 255)).astype(np.uint8))
    path = out / f"{key}-{name}.avif"
    img.save(path, quality=quality, subsampling="4:4:4", range="full", speed=speed)
    total += path.stat().st_size
    print(f"{path.name:22} {img.width}x{img.height} {path.stat().st_size // 1024:5} Ko")


def shrink(px, by):
    w, h = round(px.shape[1] * by), round(px.shape[0] * by)
    bands = [Image.fromarray(px[..., i]).resize((w, h), Image.LANCZOS) for i in range(px.shape[2])]
    return np.stack([np.asarray(b) for b in bands], 2)


nights = []
for k in range(5):
    plan = read("plan", k)
    if plan is None:
        continue
    seen = plan[..., 3] > 6
    save(f"plan-{k}", np.concatenate([fill(plan[..., :3], seen), plan[..., 3:]], 2))
    save(f"jour-{k}", shrink(fill(read("jour", k), seen), 0.7))
    night = read("nuit", k)
    if night is not None:
        night = shrink(np.where(seen[..., None], night[..., :3], 0), 0.5)
        lit = night.max(2) > 5
        if lit.any():
            ys, xs = np.nonzero(lit.any(1))[0], np.nonzero(lit.any(0))[0]
            box = [max(0, xs[0] - 4), max(0, ys[0] - 4), min(night.shape[1], xs[-1] + 5), min(night.shape[0], ys[-1] + 5)]
            nights.append((k, night.shape[1], night.shape[0], box, night[box[1] : box[3], box[0] : box[2]]))
own = read("jour", 5)  # une image à part : matin, midi, soir, et sa couverture
if own is not None:
    cover = read("plan", 5)[..., 3:]
    save("own", np.concatenate([fill(own[..., :3], cover[..., 0] > 6), cover], 2))
nook = [[0, 0, 0, 0] for _ in range(5)]
if nights:
    W, H = max(n[4].shape[1] for n in nights), sum(n[4].shape[0] + 2 for n in nights)
    sheet, y = np.zeros((H, W, 3), np.float32), 0
    for k, w, h, (x0, y0, x1, y1), px in nights:
        sheet[y : y + px.shape[0], : px.shape[1]] = px
        # D'un point du plan (0 à 1, du bas) à un point de la feuille : place = q * échelle + départ.
        nook[k] = [-x0 / W, 1 - (y + (h - y0)) / H, w / W, h / H]
        y += px.shape[0] + 2
    save("nuit", sheet)
    land = root / f"src/pages/lands/{key}.js"
    if land.exists():
        text, line = land.read_text("utf8"), f"  nook: {[[round(float(v), 5) for v in n] for n in nook]},"
        land.write_text(re.sub(r"^  nook: .*$", line, text, flags=re.M), "utf8")
        print(line)
print(total // 1024, "Ko")
