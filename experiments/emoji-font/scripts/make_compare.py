#!/usr/bin/env python3
"""把三个 fixtures 场景的左侧 emoji 列拼成并排对照图，供人眼核对。

输入：evidence/screenshots/{colr-fixtures,twemoji-fixtures,mono-fixtures}.png；
输出：evidence/screenshots/compare-fixtures.png。需要 Pillow。"""

from pathlib import Path

from PIL import Image, ImageDraw

COLUMNS = [
    ("colr-fixtures.png", "COLRv1 Noto: blank rows"),
    ("twemoji-fixtures.png", "COLRv0 Twemoji: 11 color"),
    ("mono-fixtures.png", "Mono Noto Emoji: outlines"),
]


def main():
    root = Path(__file__).resolve().parent.parent
    shots = root / "evidence" / "screenshots"
    crop = (20, 24, 130, 690)
    scale = 2
    tiles = []
    for filename, label in COLUMNS:
        image = Image.open(shots / filename).convert("RGB")
        tile = image.crop(crop)
        tile = tile.resize((tile.width * scale, tile.height * scale), Image.NEAREST)
        tiles.append((tile, label))
    label_height = 30
    width = sum(tile.width for tile, _ in tiles) + 20 * (len(tiles) - 1)
    height = max(tile.height for tile, _ in tiles) + label_height
    canvas = Image.new("RGB", (width, height), (255, 255, 255))
    draw = ImageDraw.Draw(canvas)
    x = 0
    for tile, label in tiles:
        draw.text((x + 4, 8), label, fill=(20, 20, 20))
        canvas.paste(tile, (x, label_height))
        x += tile.width + 20
    out = shots / "compare-fixtures.png"
    canvas.save(out)
    print(f"wrote {out} {canvas.width}x{canvas.height}")


if __name__ == "__main__":
    main()
