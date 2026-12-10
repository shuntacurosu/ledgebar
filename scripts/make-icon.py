"""Draw the Ledgebar icon: three status chips sitting on a ledge.

Usage:
    uv run --with pillow scripts/make-icon.py

Writes assets/ledgebar.ico (16-256 px, embedded into the exe by build.rs) and docs/icon.png (README header).
Drawn at 1024 px and scaled down. The shapes are kept bold so it still reads at 16 px:
a white bar with three colored dots.
"""

from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
S = 1024


def vertical_gradient(size, top, bottom):
    g = Image.new("RGBA", (1, size))
    for y in range(size):
        t = y / (size - 1)
        g.putpixel((0, y), tuple(int(a + (b - a) * t) for a, b in zip(top, bottom)) + (255,))
    return g.resize((size, size))


def draw() -> Image.Image:
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle((40, 40, S - 40, S - 40), radius=230, fill=255)
    img.paste(vertical_gradient(S, (64, 78, 132), (24, 28, 46)), (0, 0), mask)

    d = ImageDraw.Draw(img)
    # 棚 (= タスクバー)。下に少し影を落として浮いて見せる
    d.rounded_rectangle((150, 640, S - 150, 728), radius=44, fill=(10, 12, 22, 150))
    d.rounded_rectangle((150, 610, S - 150, 700), radius=44, fill=(236, 240, 248, 255))
    # 棚の上のチップ (= プラグインの表示)
    chips = [((196, 404, 404, 580), (52, 199, 89)), ((440, 444, 604, 580), (255, 204, 0)), ((640, 380, 828, 580), (10, 132, 255))]
    for box, color in chips:
        d.rounded_rectangle(box, radius=48, fill=color + (255,))
    return img


def main():
    big = draw()
    (ROOT / "assets").mkdir(exist_ok=True)
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    big.resize((256, 256), Image.LANCZOS).save(ROOT / "assets" / "ledgebar.ico", sizes=[(s, s) for s in sizes])
    big.resize((256, 256), Image.LANCZOS).save(ROOT / "docs" / "icon.png")
    preview = Image.new("RGBA", (sum(sizes) + 10 * len(sizes), 256), (32, 34, 40, 255))
    x = 0
    for s in sizes:
        preview.paste(big.resize((s, s), Image.LANCZOS), (x, 256 - s))
        x += s + 10
    preview.save(ROOT / "assets" / "_preview.png")
    print("wrote assets/ledgebar.ico, docs/icon.png")


if __name__ == "__main__":
    main()
