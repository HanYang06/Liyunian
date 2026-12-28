# 擂台（arena）结论的源码依据

版本：`gpui 0.3.0`、`gpui_platform_windows 0.3.0`、`gpui_renderer_d3d11 0.3.0`（crates.io，`experiments/gpui/Cargo.lock` 固定）。行号对应 Cargo 解出的源码（本机在 `experiments/gpui/.cargo-home/registry/src/index.crates.io-1949cf8c6b5b557f/`；用默认 `~/.cargo` 时路径前缀不同，内容相同）。能力预检阶段的源码引证另见 `evidence/analysis/source-audit.md`。

## 1. 打包字体注册与回退

- `gpui_platform_windows-0.3.0/src/direct_write.rs:300-335 add_fonts`：把传入的字体字节建成 `IDWriteFontSet` → `IDWriteFontCollection1`，存进 `custom_font_collection`（字段在 107 行）。
- `direct_write.rs:1099-1107 all_font_names`：先列系统集合、再列自定义集合的家族名。DirectWrite 的 `GetFontNames` 返回排版家族名（name ID 16）：Inter / Noto Sans SC / JetBrains Mono 各为一族，`Inter Medium`、`Inter SemiBold`、`Noto Sans SC Medium`、`Noto Sans SC SemiBold` 不是独立家族（`fonts.json` 的 `legacy_weight_family_names_present` 全为 false）。
- `direct_write.rs:254-270 select_and_cache_font`：主字体先在 `custom_font_collection` 里找，再在 `system_font_collection` 里找（260 行）。所以打包字体可以作 primary；系统里同名的 Noto Sans SC 也会被命中。
- `direct_write.rs:405-461 make_font_from_font_collection`：`GetMatchingFonts(family, weight, stretch, style)`（428-434 行）按字重挑字面，`fallbacks` 交给 `generate_font_fallbacks`（444 行）。→ 400/500/600 静态字重被真实匹配：Inter 塑形宽度 213.98/215.94/217.87、`H` 轮廓包围盒宽 9.078/9.336/9.586；Noto Sans SC 211.89/216.24/219.02 与 8.432/8.752/8.976；JetBrains Mono 等宽 advance 恒为 182.4，但 `H` 轮廓包围盒宽 6.624/6.752/6.880（`typographic_bounds` 读的是选中字面的实际轮廓）。
- `direct_write.rs:338-394 generate_font_fallbacks`：`let font_set = &system_font_collection.GetFontSet()?;`（349 行）只查系统字体集合；对回退列表里每个家族 `GetMatchingFonts`（353-363 行）→ `AddMapping`（381-388 行），最后再叠加系统 fallback（390-391 行）。→ **经 `add_fonts` 注册的打包 Noto 字体不会进入回退映射**。实测（`--mode fonts`）：`font.ui` 链塑形 emoji 时用到的家族只有 `Inter`、`Segoe UI Symbol`、`Segoe UI Emoji`，打包的 Noto Sans Math / Noto Sans Symbols 2 / Noto Color Emoji / Noto Emoji 没有任何一个出现在回退里。
- `gpui-0.3.0/src/text_system.rs:348-361 resolve_font`：按 `Font`（家族、字重、回退列表）解析字体 id；GPUI 不按码位做 emoji 呈现路由（源码中没有 `Emoji_Presentation`、VS16、ZWJ 判定）。实测 `❤️`（U+2764 U+FE0F）走 `font.ui` 链由 Inter 的 U+2764 单色字形渲染（`is_emoji=false`），1️⃣ 拆成 Inter 的 `1` + Segoe UI Symbol 的键帽，🇨🇳 用 Segoe UI Symbol 两个字形，👨‍👩‍👧‍👦 用 Segoe UI Symbol 七个字形，只有 🧑‍💻 命中 Segoe UI Emoji（`is_emoji=true`）。

## 2. Emoji 彩色字形与 CBDT

- `direct_write.rs:1470`：`color_font = font_face.IsColorFont()`；`1511-1512`：`is_emoji = color_font && is_color_glyph(font_face, id, factory)`。`NotoColorEmoji_WindowsCompatible.ttf` 带 CBDT/CBLC，`IsColorFont()` 为真，`is_color_glyph` 也返回真（实测 `font.emoji` 链全部 emoji 的 `is_emoji=true`）。
- `direct_write.rs:1875-1911 is_color_glyph`：`TranslateColorGlyphRun(..., DWRITE_GLYPH_IMAGE_FORMATS_COLR | DWRITE_GLYPH_IMAGE_FORMATS_SVG | DWRITE_GLYPH_IMAGE_FORMATS_PNG | DWRITE_GLYPH_IMAGE_FORMATS_JPEG | DWRITE_GLYPH_IMAGE_FORMATS_PREMULTIPLIED_B8G8R8A8, ...)`（1896-1908 行）。
- `direct_write.rs:797-853 color_layers`：只请求 `DWRITE_GLYPH_IMAGE_FORMATS_COLR`（810 行）；`DWRITE_E_NOCOLOR` 返回空层（817 行）；只保留 `image_format == DWRITE_GLYPH_IMAGE_FORMATS_COLR` 的 run（825 行）。→ 纯 CBDT 彩色字体没有 COLR 层，`layers` 为空。
- `direct_write.rs:855-894 raster_bounds`：`params.is_emoji` 时先取 `color_layers`；为空则回退到单色 `glyph_analysis`（868-869 行），再取 `GetAlphaTextureBounds` 的并集（884-892 行）。Noto Color Emoji（WindowsCompatible）的 `glyf` 轮廓为空（直接解析该 TTF：`glyf`/`loca` 存在，但 U+2764→gid 168、U+1F44D→gid 569、U+2B50→gid 182、U+2705→gid 143 的轮廓长度都是 0 字节）→ 边界为空 → 返回默认空 bounds。
- `direct_write.rs:909-934 rasterize_glyph`：glyph bounds 为空时直接 `anyhow::bail!("glyph bounds are empty")`（915-917 行）；否则 `is_emoji` 先 `rasterize_color`、失败再 `rasterize_monochrome`（919-931 行）。`rasterize_color` 在 `1008` 行 `ensure!(!layers.is_empty(), "the glyph has no color layers")`。→ CBDT 字形一层也画不出来，连单色回退都没有。
- 实测（`--mode pixels` 对 `light-100.png`）：`font.emoji` 行标签（x 422-689）右侧 x≥697 的区域墨迹 **0** 像素（`emoji_role_line.ink_pixels_right_of_label = 0`）；`font.ui` 链的“Emoji 夹具”行墨迹 3343 像素，彩色字形只有 1 个实心色块（62 px，bbox (733,282)-(740,290)，平均 RGB (242,182,66)，即 Segoe UI Emoji 的 🧑‍💻）。放大图 `screenshots/emoji-band-zoom.png`、`screenshots/emoji-role-line.png`。

## 3. 合成输入、重入与帧节拍

- `gpui-0.3.0/src/window.rs:6561-6586 dispatch_keystroke`：先 `with_simulated_ime()`（6564 行，给可打印键补 `key_char`），再 `dispatch_event(KeyDown)`（6565-6572 行）；事件未被绑定消费且 `key_char` 有值时交给 platform input handler（6577-6583 行）→ 进入 TextInput 的 `EntityInputHandler::replace_text_in_range`。arena bench 的 40 次 `a`/`backspace` 交替合成按键确实进入输入框：capture 文本长度 0 → 1 → 0（`bench.json` 的 `typing_reached_input = true`）。
- `gpui-0.3.0/src/window.rs:7032-7035 dispatch_key_event`：`if self.invalidator.is_dirty() { self.draw(cx).clear(cx); }` → 在事件派发里同步渲染。
- `gpui-0.3.0/src/window.rs:8450-8465 WindowHandle::update`：在 `view.update(cx, ...)` 的租约内调用回调；回调里 dispatch 时若窗口为脏，会同步 `draw` → `gpui-0.3.0/src/view.rs:329-382` 的 `request_layout` → `any_view::render` → 再次 `Entity<ArenaView>::update` → panic（`gpui-0.3.0/src/app/entity_map.rs:192`：`cannot update ... while it is already being updated`）。arena bench 因此改用 `AnyWindowHandle::update`（`window.rs:8580-8589`，只借窗口、不借根视图）来派发按键与滚动事件；进入 `on_next_frame` 的帧计时仍用根视图 update 外的 `window.on_next_frame`。首次 panic 的 backtrace 留在 `evidence/logs/arena-bench-debug.log`。
- 帧节拍：`window.rs:3369 on_next_frame`（首帧/下一帧回调）、`3031 refresh`（标脏重绘）。bench 的 `frame_cadence` 在每帧回调里再挂一帧并 `refresh`，48 帧相邻回调间隔 avg 16.67 ms、p95 17.80 ms（≈60 Hz vsync）。

## 4. 无障碍（UIA 实测，非源码引证）

- `uia-tree.txt` 只出现带 role / aria_label 的节点（Pane、List、ListItem、Button、Group、Edit），没有任何 `ControlType.Text` 节点：静态文本（收件箱标题、正文等）默认不可被 UIA 读到（`uia.initial_no_static_text_nodes` 为观察项）。
- `aria_selected` 映射为 ListItem 的 `SelectionItemPattern.Current.IsSelected=True`（`initial_first_item_selected`）。
- `Role::Dialog` 在 UIA 树中表现为一个顶层 `ControlType.Window`（`uia-tree-palette.txt` 的“命令面板”、`uia-tree-modal.txt` 的“删除确认对话框”）；模态取消后该节点消失、事件日志记录 `modal_closed`。

## 5. 不在本轮重新引证的已知结论

- 圆角裁剪下子内容漏色、Windows D3D11 渲染器忽略 `NativeViews`（邮件正文原生嵌入不成立）、多层阴影 / 浮层 / 列表 / DPI 的预检结论仍以 `evidence/analysis/source-audit.md` 与 `docs/notes/2026-12-26/2026-12-26-gpui-precheck.md` 为准。擂台按这些结论搭页面：圆角容器内子内容自担圆角/遮罩；邮件正文用 GPUI 原生文本渲染，不嵌原生 WebView；模态与 Toast 用 `deferred` + `anchored` 自建图层。
