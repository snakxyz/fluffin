# Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
from pathlib import Path
from PIL import Image, ImageDraw

OUT = Path(__file__).parent.parent / "src-tauri" / "icons"
PLATE, EDGE, LIGHT, ACCENT, CELL = "#1b1b1a", "#3a3a37", "#f5f4f0", "#ffd23f", "#4a4a46"
BARS = [(0, 0, 3, 12), (4, 0, 6.5, 3), (4, 4.5, 4.5, 3)]
SS = 8


def mark(d, x, y, u, s=SS):
    for i, (l, t, w, h) in enumerate(BARS):
        box = [(x + l * u) * s, (y + t * u) * s, (x + (l + w) * u) * s - 1, (y + (t + h) * u) * s - 1]
        d.rounded_rectangle(box, radius=0.7 * u * s, fill=ACCENT if i == 2 else LIGHT)


def icon(n):
    u = {16: 0.75, 20: 1, 24: 1, 32: 1.5, 40: 2, 48: 2, 64: 3}.get(n, round(n * 0.045))
    im = Image.new("RGBA", (n * SS, n * SS))
    d = ImageDraw.Draw(im)
    r = n * SS * 0.2
    d.rounded_rectangle([0, 0, n * SS - 1, n * SS - 1], radius=r, fill=EDGE)
    e = SS * max(1, round(n / 128))
    d.rounded_rectangle([e, e, n * SS - 1 - e, n * SS - 1 - e], radius=r - e, fill=PLATE)
    mark(d, round((n - 10.5 * u) / 2), round((n - 12 * u) / 2), u)
    return im.resize((n, n), Image.BOX)


def memory(d, x0, y0, cols, rows, fill, tall=22, pitch=6):
    for i in range(cols * rows):
        x, y = x0 + (i // rows) * pitch, y0 - (i % rows) * (tall + 6)
        h = tall if i < fill else 5
        d.rectangle([x, y - h + 1, x + 2, y], fill=ACCENT if i < fill else CELL)


def art(w, h, place, field):
    im = Image.new("RGB", (w * SS, h * SS), PLATE)
    mark(ImageDraw.Draw(im), *place)
    im = im.resize((w, h), Image.BOX)
    memory(ImageDraw.Draw(im), *field)
    return im


if __name__ == "__main__":
    for name, n in {"32x32": 32, "64x64": 64, "128x128": 128, "128x128@2x": 256, "icon": 512}.items():
        icon(n).save(OUT / f"{name}.png")
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    ims = [icon(n) for n in sizes]
    ims[-1].save(OUT / "icon.ico", sizes=[(n, n) for n in sizes], append_images=ims[:-1])
    art(164, 314, (22, 26, 4), (22, 290, 20, 5, 58)).save(OUT / "installer-side.bmp")
    art(150, 57, (112, 16, 2), (14, 39, 11, 1, 6)).save(OUT / "installer-top.bmp")
