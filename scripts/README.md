# 脚本说明

`scripts/` 放仓库的开发与辅助脚本。Rust 构建与开发治理相关的 PowerShell 脚本在 [dev/README.md](dev/README.md)，UIA 读回脚本在 [uia/README.md](uia/README.md)；Python 工具放在 `scripts/tools/`。

## Python 工具

Python 部分由仓库根目录的 `pyproject.toml` 声明，用 uv 管理，要求 Python 3.14 及以上（`.python-version` 固定为 3.14），依赖锁在 `uv.lock`。以下命令都在仓库根目录运行：

- 同步环境：`uv sync`
- 运行测试：`uv run python -m unittest discover -s scripts/tests -v`

### sort-note：按时间戳整理笔记目录

`scripts/tools/sort_note.py` 扫描笔记目录顶层的文件，取每个文件名开头的时间戳，按日期在笔记目录下建同名子目录（如 `docs/notes/2026-12-26/`），再把文件原样移进去，文件名不改。移动之后它会修正相对链接：

- 仓库内所有 Markdown 文件中的行内链接、图片与引用式链接定义，按新位置重算相对路径；被移动笔记里指向其他文档的相对链接也会改，片段（`#锚点`）保留。
- 代码围栏与行内代码里的示例链接不改；外部 URL、纯 `#fragment`、原本就断掉的链接不改。
- 文本里直接写出的仓库相对路径（`docs/notes/<旧文件名>`，含反斜杠写法）会在 Markdown、Rust 注释、PowerShell 脚本与主题 CSS 注释中改到新位置。
- 文档守卫 `scripts/dev/check-docs.ps1` 递归扫描 notes 的日期子目录来核对索引覆盖。

默认扫描仓库的 `docs/notes`；也可以传入别的目录。先用 `--dry-run`（或 `-n`）预览：只打印将要移动的文件、将建目录与将改写的链接/路径数量，不改动任何文件：

```powershell
uv run sort-note --dry-run
uv run sort-note
uv run sort-note docs/notes
```

`--repository-root` 指定从哪个仓库根目录扫描并改写链接（默认当前仓库）。终端输出用 Rich 着色（日期青色、文件名绿色、跳过提示黄色、汇总加粗），不加面板或表格；输出被重定向时自动变成纯文本。已经位于子目录里的笔记不会被再次扫描；目标文件已存在时跳过并在 stderr 提示，不覆盖已有文件。没有时间戳开头的文件（如 `README.md`）留在原处并在 stderr 列出。

文件名必须以 `YYYY-MM-DD` 开头，日期后面是 `-`、`.` 或文件名结束（例如 `2026-12-28-docs-governance.md`）。脚本用 `^(?P<year>\d{4})-(?P<month>\d{2})-(?P<day>\d{2})(?:-|\.|$)` 匹配文件名开头，再用 `date(...)` 校验是否为真实存在的日期，`2026-02-30` 这类日期会被跳过。

## 文档站

文档站由 MkDocs Material 从 `docs/` 构建，配置在仓库根目录的 `mkdocs.yml`；指向 `docs/` 之外的相对链接（Rust 源码、脚本、图片、实验证据等）由 `scripts/tools/mkdocs_hooks.py` 在构建时改成 GitHub 链接，源 Markdown 不改。文档依赖放在 `pyproject.toml` 的 `docs` 组：

- 本地预览：`uv run --group docs mkdocs serve`
- 严格构建：`uv run --group docs mkdocs build --strict`（输出到被忽略的 `site/`）
- GitHub Actions：`.github/workflows/governance.yml` 运行 Python 测试、ruff、ty 与文档守卫；`.github/workflows/docs.yml` 严格构建文档并在 `main` 上部署到 GitHub Pages；机器检查、测试、构建、CodeQL 与标签机器人的分工见 [.github/README.md](../.github/README.md)。
