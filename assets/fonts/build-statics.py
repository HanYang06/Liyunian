#!/usr/bin/env python3
"""从官方可变字体生成 assets/fonts 下随应用分发的静态字重文件。

只在需要复核或重新生成字体资产时运行，不参与应用构建，也不在安装/打包阶段运行。
依赖 fontTools==4.60.1（`pip install fonttools==4.60.1`）。

用法：
    python assets/fonts/build-statics.py <sources-dir>

<sources-dir> 需要包含三个官方可变字体（来源 URL 与 SHA-256 见 README.md）：
    InterVariable.ttf   Inter v4.1，docs/font-files/InterVariable.ttf
    NotoSansSC-VF.ttf   notofonts/noto-cjk Sans/Variable/TTF/Subset/NotoSansSC-VF.ttf
    NotoEmoji-VF.ttf    google/fonts ofl/notoemoji/NotoEmoji[wght].ttf

输出：覆盖本目录 inter/、noto-sans-sc/、noto-emoji/ 下的 TTF；不改许可证文件，也不触碰
其余取自上游的静态字体。脚本固定 head.modified 并关闭 recalcTimestamp，因此相同 fontTools
版本与相同源文件重复运行应得到逐字节相同的结果（可用 SHA-256 清单核对）。
"""

import os
import subprocess
import sys
import time

from fontTools.ttLib import TTFont

HERE = os.path.dirname(os.path.abspath(__file__))


def run_instancer(src: str, axes: list[str], out: str) -> None:
    """调用 fontTools 的 varLib.instancer 在指定轴上把可变字体钉成静态字体。"""
    cmd = [sys.executable, "-m", "fontTools.varLib.instancer", src, *axes, "-o", out]
    started = time.time()
    result = subprocess.run(cmd, capture_output=True, text=True, check=False)
    print("instancer", os.path.basename(out), "exit", result.returncode, "sec", round(time.time() - started, 1))
    if result.returncode != 0:
        print(result.stdout[-2000:])
        print(result.stderr[-2000:])
        raise SystemExit(1)


def normalize_names(path: str, family: str, style: str, weight: int, version: str) -> None:
    """统一名称表、字重与时间戳，让静态字体能被注册表按“字体族 + 字重”索引。

    name ID 16/17 是排版家族与子族，注册表优先用它们分组；没有 ID 16 的字体会以 ID 1 为家族，
    此时权重 500/600 的 ID 1 仍写成“Family Style”，以免覆盖 Regular 家族。
    """
    font = TTFont(path)
    name = font["name"]
    legacy_family = family if style == "Regular" else f"{family} {style}"
    full = f"{family} {style}"
    postscript = f"{family.replace(' ', '')}-{style}"
    for name_id in (1, 2, 3, 4, 6, 16, 17, 21, 22, 25):
        name.removeNames(nameID=name_id)
    for platform, encoding, language in ((3, 1, 0x409), (1, 0, 0)):
        name.setName(legacy_family, 1, platform, encoding, language)
        name.setName("Regular", 2, platform, encoding, language)
        name.setName(f"{full};{version}", 3, platform, encoding, language)
        name.setName(full, 4, platform, encoding, language)
        name.setName(postscript, 6, platform, encoding, language)
        name.setName(family, 16, platform, encoding, language)
        name.setName(style, 17, platform, encoding, language)
        name.setName(family, 21, platform, encoding, language)
        name.setName(style, 22, platform, encoding, language)
        name.setName(f"{full};Liyunian static instance", 25, platform, encoding, language)
    os2_version = font["OS/2"].version
    font["OS/2"].usWeightClass = weight
    # OS/2 v3 未定义 bit 7（USE_TYPO_METRICS），只有 v4 及以上才同时置 REGULAR 与 USE_TYPO_METRICS。
    font["OS/2"].fsSelection = 0x00C0 if os2_version >= 4 else 0x0040
    font["head"].macStyle = 0
    # 固定时间戳，使重复运行得到逐字节相同的产物（head.modified=0 即 1904-01-01）。
    font.recalcTimestamp = False
    font["head"].modified = 0
    # 静态实例不再需要可变轴与 STAT；删掉以免旧工具误判为可变字体。
    if "fvar" in font:
        del font["fvar"]
    if "STAT" in font:
        del font["STAT"]
    font.save(path)


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit("usage: python build-statics.py <sources-dir>")
    sources = os.path.abspath(sys.argv[1])
    inter_src = os.path.join(sources, "InterVariable.ttf")
    sc_src = os.path.join(sources, "NotoSansSC-VF.ttf")
    emoji_src = os.path.join(sources, "NotoEmoji-VF.ttf")
    for src in (inter_src, sc_src, emoji_src):
        if not os.path.exists(src):
            raise SystemExit(f"missing source: {src}")

    # Inter v4.1：opsz 14 是 Text 光学尺寸，供 12–22dp 的 UI 字号使用；wght 分别钉在 400/500/600。
    for weight, style in ((400, "Regular"), (500, "Medium"), (600, "SemiBold")):
        out = os.path.join(HERE, "inter", f"Inter-{style}.ttf")
        run_instancer(inter_src, [f"wght={weight}", "opsz=14"], out)
        normalize_names(out, "Inter", style, weight, "4.1")
        print("done", os.path.relpath(out, HERE))

    # Noto Sans SC 2.004：wght 轴 100–900，静态字重取 400/500/600；TTF 全量字符集不裁剪。
    for weight, style in ((400, "Regular"), (500, "Medium"), (600, "SemiBold")):
        out = os.path.join(HERE, "noto-sans-sc", f"NotoSansSC-{style}.ttf")
        run_instancer(sc_src, [f"wght={weight}"], out)
        normalize_names(out, "Noto Sans SC", style, weight, "2.004")
        print("done", os.path.relpath(out, HERE))

    # Noto Emoji 3.002：wght 轴 300–700，Emoji 回退只需要 Regular（400）。
    out = os.path.join(HERE, "noto-emoji", "NotoEmoji-Regular.ttf")
    run_instancer(emoji_src, ["wght=400"], out)
    normalize_names(out, "Noto Emoji", "Regular", 400, "3.002")
    print("done", os.path.relpath(out, HERE))


if __name__ == "__main__":
    main()
