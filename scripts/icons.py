"""Draws the app icon and the installer artwork. Needs Pillow: python scripts/icons.py

Every size is drawn on its own pixel grid instead of being scaled down, so the five bars stay
sharp in the taskbar.
"""
from pathlib import Path
from PIL import Image, ImageDraw

OUT = Path(__file__).parent.parent / "src-tauri" / "icons"
PLATE, EDGE, LIGHT, ACCENT, CELL = "#1b1b1a", "#3a3a37", "#f5f4f0", "#ffd23f", "#4a4a46"
# Top and height of each bar in twelfths of the letter, matching Mark in brand.tsx.
BARS = [(0, 12), (0, 7), (3, 7), (0, 7), (0, 12)]
SS = 8


def bars(d, x, y, w, gap, height, s=SS):
    for i, (top, h) in enumerate(BARS):
        l, t = x + i * (w + gap), y + round(top * height / 12)
        b = y + round((top + h) * height / 12)
        d.rounded_rectangle([l * s, t * s, (l + w) * s - 1, b * s - 1], radius=w * s * 0.28, fill=ACCENT if i == 2 else LIGHT)


def icon(n):
    # Whole-pixel bar and gap widths for this size.
    w, gap = {16: (1, 1), 20: (2, 1), 24: (2, 1), 32: (3, 1), 40: (3, 2), 48: (4, 2), 64: (5, 3)}.get(n, (round(n * 0.082), round(n * 0.041)))
    im = Image.new("RGBA", (n * SS, n * SS))
    d = ImageDraw.Draw(im)
    r = n * SS * 0.2
    d.rounded_rectangle([0, 0, n * SS - 1, n * SS - 1], radius=r, fill=EDGE)
    e = SS * max(1, round(n / 128))
    d.rounded_rectangle([e, e, n * SS - 1 - e, n * SS - 1 - e], radius=r - e, fill=PLATE)
    width = 5 * w + 4 * gap
    height = round(width * 0.86)
    bars(d, (n - width + 1) // 2, (n - height + 1) // 2, w, gap, height)
    return im.resize((n, n), Image.BOX)


def memory(d, x0, y0, cols, rows, fill, tall=22, pitch=6):
    """The app's memory picture: tall bars belong to the model, short ones are free."""
    for i in range(cols * rows):
        x, y = x0 + (i // rows) * pitch, y0 - (i % rows) * (tall + 6)
        h = tall if i < fill else 5
        d.rectangle([x, y - h + 1, x + 2, y], fill=ACCENT if i < fill else CELL)


def art(w, h, mark, field):
    """Installer pictures: the mark over the memory picture."""
    im = Image.new("RGB", (w * SS, h * SS), PLATE)
    bars(ImageDraw.Draw(im), *mark)
    im = im.resize((w, h), Image.BOX)
    memory(ImageDraw.Draw(im), *field)
    return im


if __name__ == "__main__":
    for name, n in {"32x32": 32, "64x64": 64, "128x128": 128, "128x128@2x": 256, "icon": 512}.items():
        icon(n).save(OUT / f"{name}.png")
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    ims = [icon(n) for n in sizes]
    ims[-1].save(OUT / "icon.ico", sizes=[(n, n) for n in sizes], append_images=ims[:-1])
    art(164, 314, (22, 26, 8, 4, 48), (22, 290, 20, 5, 58)).save(OUT / "installer-side.bmp")
    art(150, 57, (102, 17, 4, 2, 24), (14, 39, 11, 1, 6)).save(OUT / "installer-top.bmp")
