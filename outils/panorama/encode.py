#!/usr/bin/env python3
"""Range les images de la côte, peintes par `peindre.mjs`, dans assets/home : python3 encode.py dossier [qualité]

`coast-plan-*` : lumière du matin, ciel reçu, matière, couverture. `coast-jour-*` : lumière du soir et de midi. Ces canaux
sont des mesures, pas des couleurs : 4:4:4, et des points transparents remplis de leur voisinage pour
qu'aucun bord ne déteigne. Demande Pillow 11.3 et numpy."""
import pathlib, sys
import numpy as np
from PIL import Image

source, quality = pathlib.Path(sys.argv[1]), int(sys.argv[2]) if len(sys.argv) > 2 else 88
out = pathlib.Path(__file__).resolve().parents[2] / "assets/home"
out.mkdir(parents=True, exist_ok=True)
total = 0
for raw in sorted(source.glob("*.rgba")):
    name, size = raw.name.split(".")[:2]
    w, h = map(int, size.split("x"))
    px = np.fromfile(raw, np.uint8).reshape(h, w, 4).astype(np.float32)
    plan = name[:4] in ("plan", "jour")
    if plan:
        a = px[..., 3:] / 255
        flat = np.where(a > 0, px[..., :3] / np.maximum(a, 1 / 255), 0)
        # Du plus fin au plus grossier : chaque point vide prend la moyenne des points pleins autour.
        rgb, known, step = flat.copy(), a[..., 0] > 0.02, 2
        while not known.all() and step <= 1024:
            hh, ww = -(-h // step), -(-w // step)
            pad = np.zeros((hh * step, ww * step, 4), np.float32)
            pad[:h, :w, :3], pad[:h, :w, 3] = flat * (a > 0.02), a[..., 0] > 0.02
            s = pad.reshape(hh, step, ww, step, 4).sum((1, 3))
            mean = s[..., :3] / np.maximum(s[..., 3:], 1)
            up = np.repeat(np.repeat(mean, step, 0), step, 1)[:h, :w]
            full = np.repeat(np.repeat(s[..., 3] > 0, step, 0), step, 1)[:h, :w]
            new = full & ~known
            rgb[new], step = up[new], step * 2
            known |= full
        px[..., :3] = np.clip(rgb, 0, 255)
    img = Image.fromarray(np.rint(px).astype(np.uint8))
    if name[:4] in ("jour", "nuag"):
        img.putalpha(255)
    path = out / f"{'coast-' * plan}{name}.avif"
    img.save(path, quality=quality, subsampling="4:4:4", range="full", speed=3)
    back = np.asarray(Image.open(path).convert("RGBA")).astype(np.float32)
    seen = px[..., 3] > 8 if name[:4] == "plan" else np.ones((h, w), bool)
    error = [float(np.sqrt(np.mean((back[..., i] - px[..., i])[seen] ** 2))) for i in range(2 if name[:4] in ("jour", "nuag") else 4)]
    total += path.stat().st_size
    print(f"{name:7} {w}x{h} {path.stat().st_size // 1024:5} Ko  écart type {' '.join(f'{e:.2f}' for e in error)}")
print(total // 1024, "Ko")
