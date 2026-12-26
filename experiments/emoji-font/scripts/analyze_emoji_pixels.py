#!/usr/bin/env python3
"""对 emoji COLR 探针截图做逐行像素分析。

输入：evidence/screenshots/<scenario>.png 与探针写的 evidence/analysis/<scenario>.json；
输出：evidence/analysis/<scenario>-pixels.json 与 evidence/screenshots/<scenario>-zoom.png。

行定位：探针视图是固定布局（上内距 24、行间距 12、每行高度 = 字号 × 1.4，逻辑像素），
因此由 metadata 的 scale_factor 与每行 size_px 可算出每一行在物理像素中的纵向区间；
按区间统计该行墨迹，能把“整行为空”的行也正确对应到它的夹具（仅按连续墨迹切带做不到）。
同时仍记录连续墨迹带的检测结果与越界扫描线数作为布局假设的交叉核对。

判定口径：
- 背景取 (0,0) 像素（探针固定纯白 #FFFFFF）；
- ink：任一通道与背景差超过 12 的像素；
- chromatic：ink 且 RGB 最大最小通道差 > 32；
- solid_color（真正彩色字形填充）：chromatic 且色差 > 40，且 8 邻域里至少 6 个邻居也是
  相近的 chromatic 像素（每通道差 ≤ 40）。单色字形的 ClearType 次像素抗锯齿会产生
  彩色边缘，但笔画只有 1–3 像素宽，几乎不会形成 3×3 的实心同色块——实测单色 Noto Emoji 13 行
  的 solid_color 全为 0，而 Twemoji COLRv0 的每个彩色 emoji 为 113–392。
需要 Pillow。"""

import argparse
import json
from pathlib import Path

from PIL import Image

INK_THRESHOLD = 12
CHROMA_THRESHOLD = 32
SOLID_COLOR_CHROMA = 40
SOLID_COLOR_NEIGHBORS = 6
SOLID_COLOR_PIXEL_THRESHOLD = 20
PADDING = 24.0
GAP = 12.0
LINE_HEIGHT_FACTOR = 1.4
MERGE_GAP = 6


def expected_row_boxes(metadata):
    """按探针布局公式算出每行在物理像素中的 [y_start, y_end)。"""
    scale = float(metadata.get("window", {}).get("scale_factor", 1.0))
    boxes = []
    y = PADDING
    for row in metadata.get("rows", []):
        height = float(row["size_px"]) * LINE_HEIGHT_FACTOR
        boxes.append((round(y * scale), round((y + height) * scale)))
        y += height + GAP
    return boxes


def find_bands(pixel, width, height, background):
    """按纵向 ink 扫描线切出连续墨迹带（仅作交叉核对，不用于行对应）。"""
    occupied = []
    for y in range(height):
        count = 0
        for x in range(width):
            r, g, b = pixel[x, y]
            if max(abs(r - background[0]), abs(g - background[1]), abs(b - background[2])) > 8:
                count += 1
        occupied.append(count > 0)
    bands = []
    start = None
    for y, is_ink in enumerate(occupied + [False]):
        if is_ink and start is None:
            start = y
        elif not is_ink and start is not None:
            bands.append((start, y))
            start = None
    merged = []
    for band in bands:
        if merged and band[0] - merged[-1][1] < MERGE_GAP:
            merged[-1] = (merged[-1][0], band[1])
        else:
            merged.append(band)
    return merged


def analyze_zone(pixel, width, height, y0, y1, background):
    """统计纵向区间 [y0, y1) 内的墨迹、彩色边缘、实心彩色块、包围盒与主要颜色。"""
    ink = chromatic = flat_color = gray = 0
    min_x, max_x, min_y, max_y = width, -1, y1, y0
    color_sum = [0, 0, 0]
    colors = {}
    for y in range(max(0, y0), min(y1, height)):
        for x in range(width):
            r, g, b = pixel[x, y]
            if max(abs(r - background[0]), abs(g - background[1]), abs(b - background[2])) <= INK_THRESHOLD:
                continue
            ink += 1
            min_x, max_x = min(min_x, x), max(max_x, x)
            min_y, max_y = min(min_y, y), max(max_y, y)
            chroma = max(r, g, b) - min(r, g, b)
            if chroma <= CHROMA_THRESHOLD:
                gray += 1
                continue
            chromatic += 1
            color_sum[0] += r
            color_sum[1] += g
            color_sum[2] += b
            key = f"{r >> 4:x}{g >> 4:x}{b >> 4:x}"
            colors[key] = colors.get(key, 0) + 1
            if chroma > SOLID_COLOR_CHROMA:
                same_neighbors = 0
                for dx in (-1, 0, 1):
                    for dy in (-1, 0, 1):
                        if dx == 0 and dy == 0:
                            continue
                        nx, ny = x + dx, y + dy
                        if not (0 <= nx < width and 0 <= ny < height):
                            continue
                        nr, ng, nb = pixel[nx, ny]
                        if (
                            max(nr, ng, nb) - min(nr, ng, nb) > SOLID_COLOR_CHROMA
                            and max(abs(nr - r), abs(ng - g), abs(nb - b)) <= 40
                        ):
                            same_neighbors += 1
                if same_neighbors >= SOLID_COLOR_NEIGHBORS:
                    flat_color += 1
    top_colors = [
        {"rgb_bucket": key, "count": count}
        for key, count in sorted(colors.items(), key=lambda item: -item[1])[:6]
    ]
    bbox = None if ink == 0 else [min_x, min_y, max_x + 1, max_y + 1]
    mean = None if chromatic == 0 else [round(value / chromatic, 1) for value in color_sum]
    return {
        "ink_pixels": ink,
        "chromatic_pixels": chromatic,
        "flat_color_pixels": flat_color,
        "gray_pixels": gray,
        "ink_bbox": bbox,
        "mean_chromatic_rgb": mean,
        "top_colors": top_colors,
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--scenario", required=True)
    parser.add_argument("--root", default=None, help="experiments/emoji-font 目录；默认脚本上一级")
    args = parser.parse_args()
    root = Path(args.root) if args.root else Path(__file__).resolve().parent.parent
    shot = root / "evidence" / "screenshots" / f"{args.scenario}.png"
    meta_path = root / "evidence" / "analysis" / f"{args.scenario}.json"
    out_path = root / "evidence" / "analysis" / f"{args.scenario}-pixels.json"
    zoom_path = root / "evidence" / "screenshots" / f"{args.scenario}-zoom.png"
    meta = json.loads(meta_path.read_text(encoding="utf-8"))
    image = Image.open(shot).convert("RGB")
    width, height = image.size
    pixel = image.load()
    background = pixel[0, 0]
    boxes = expected_row_boxes(meta)
    bands = find_bands(pixel, width, height, background)
    rows = []
    expected_rows = meta.get("rows", [])
    for index, (box, expected) in enumerate(zip(boxes, expected_rows)):
        y0, y1 = box
        stats = analyze_zone(pixel, width, height, y0, y1, background)
        overlapping_bands = [list(band) for band in bands if band[1] > y0 and band[0] < y1]
        stats.update({
            "index": index,
            "text": expected.get("text"),
            "family": expected.get("family"),
            "fallbacks": expected.get("fallbacks"),
            "size_px": expected.get("size_px"),
            "weight": expected.get("weight"),
            "row_box_y": [y0, y1],
            "overlapping_bands": overlapping_bands,
            "shaped_tofu_glyphs": sum(run.get("tofu_glyphs", 0) for run in expected.get("runs", [])),
            "shaped_families": [run.get("family") for run in expected.get("runs", [])],
            "shaped_glyph_ids": [glyph.get("id") for run in expected.get("runs", []) for glyph in run.get("glyphs", [])],
            "shaped_is_emoji": [glyph.get("is_emoji") for run in expected.get("runs", []) for glyph in run.get("glyphs", [])],
            "has_ink": stats["ink_pixels"] > 0,
            "has_chromatic_pixels": stats["chromatic_pixels"] > 0,
            "has_solid_color_ink": stats["flat_color_pixels"] >= SOLID_COLOR_PIXEL_THRESHOLD,
        })
        rows.append(stats)
    ink_outside_rows = 0
    for band in bands:
        for y in range(band[0], band[1]):
            if not any(y0 <= y < y1 for (y0, y1) in boxes):
                ink_outside_rows += 1
    summary = {
        "expected_row_count": len(expected_rows),
        "detected_band_count": len(bands),
        "detected_bands": [list(band) for band in bands],
        "rows_with_ink": sum(1 for row in rows if row["has_ink"]),
        "rows_with_solid_color_ink": sum(1 for row in rows if row["has_solid_color_ink"]),
        "rows_with_chromatic_pixels": sum(1 for row in rows if row["has_chromatic_pixels"]),
        "blank_rows": [row["index"] for row in rows if not row["has_ink"]],
        "no_solid_color_rows": [row["index"] for row in rows if not row["has_solid_color_ink"]],
        "total_ink_pixels": sum(row["ink_pixels"] for row in rows),
        "total_flat_color_pixels": sum(row["flat_color_pixels"] for row in rows),
        "all_shaped_tofu_zero": all(row["shaped_tofu_glyphs"] == 0 for row in rows),
        "ink_scanlines_outside_row_boxes": ink_outside_rows,
    }
    result = {
        "scenario": args.scenario,
        "screenshot": str(shot.relative_to(root)).replace("\\", "/"),
        "image": [width, height],
        "background_rgb": list(background),
        "thresholds": {
            "ink": INK_THRESHOLD,
            "chromatic": CHROMA_THRESHOLD,
            "solid_color_chroma": SOLID_COLOR_CHROMA,
            "solid_color_neighbors": SOLID_COLOR_NEIGHBORS,
            "solid_color_pixel_threshold": SOLID_COLOR_PIXEL_THRESHOLD,
            "row_layout": {"padding": PADDING, "gap": GAP, "line_height_factor": LINE_HEIGHT_FACTOR},
        },
        "summary": summary,
        "rows": rows,
        "zoom": str(zoom_path.relative_to(root)).replace("\\", "/"),
    }
    out_path.write_text(json.dumps(result, ensure_ascii=False, indent=2), encoding="utf-8")
    inked = [row["ink_bbox"] for row in rows if row["ink_bbox"]]
    if inked:
        min_x = min(bbox[0] for bbox in inked)
        max_x = max(bbox[2] for bbox in inked)
        min_y = min(bbox[1] for bbox in inked)
        max_y = max(bbox[3] for bbox in inked)
        margin = 10
        crop = image.crop((max(0, min_x - margin), max(0, min_y - margin), min(width, max_x + margin), min(height, max_y + margin)))
        scale = 2
        crop.resize((crop.width * scale, crop.height * scale), Image.NEAREST).save(zoom_path)
    print(
        f"{args.scenario}: rows={len(expected_rows)} bands={len(bands)} ink={summary['rows_with_ink']} "
        f"solid_color={summary['rows_with_solid_color_ink']} blank={summary['blank_rows']} "
        f"tofu_zero={summary['all_shaped_tofu_zero']}"
    )


if __name__ == "__main__":
    main()
