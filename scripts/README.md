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

### liyunian-review：项目代码治理度量

`scripts/tools/liyunian_review/` 是面向整个 Liyunian 仓库的只读代码治理工具，不限于 Gelv；用同一个命令行入口度量仓库的规模、语义关系与重复情况，结果写到 `artifacts/liyunian-review/`（已被 git 忽略）。工具分四个阶段：

- `history`：按每个可达提交统计其树中全部 `.rs` 与 `.md` 文件的行数，产出 `history/metrics.csv`（每提交一行）、`history/summary.json` 与带 SVG 曲线的 `history/index.html`。行数按换行符计：空文件 0 行，没有结尾换行的最后一行也算一行；合并提交同样计入。指标包括每个提交的文件数、总行数、每文件平均行数、中位数、p90、最大文件，以及超过 500/1000/2000/5000 行的文件数。
- `graph`：用 `rust-analyzer scip` 生成并读取 SCIP 语义索引（定义、引用、符号种类、所属包与范围），再用 `tree-sitter-rust` 语法树补出可见性、属性和测试上下文，产出 `graph/graph.json`（files、items、edges 节点边数据）与可交互的 `graph/index.html`。边只有 `contains`（文件到条目）与 `reference`（条目到条目、文件级引用与跨文件聚合引用）；引用解析、宏展开与名字解析交给 rust-analyzer，本工具只做索引读取与报告渲染。
- `dead-code`：同一套 SCIP 图谱里没有来自其他条目或文件级引用、且不属于测试、trait 实现成员、入口或导出符号的条目列为候选，连同 `#[allow(dead_code)]` / `#[expect(dead_code)]` 标记写入 `dead-code/report.json` 与 `dead-code/index.html`。宏生成或语法树未匹配到（visibility 为 unknown）的条目不进入候选；公开条目仍列为候选，需要人工确认。
- `clones`：通过固定版本外部工具 `jscpd` 5.5.0（`npx --yes jscpd@5.5.0`，需要 Node.js/npx）做 token 级重复检测，最少 `--min-tokens`（默认 50）个 token；本模块把 jscpd 的 JSON 报告映射成统一的 `clones/report.json` 并渲染 `clones/index.html`，原始报告保存在 `clones/jscpd-report.json`。

```powershell
uv run liyunian-review all
uv run liyunian-review history --ref main
uv run liyunian-review graph --out artifacts/liyunian-review
uv run liyunian-review clones --min-tokens 80
uv run liyunian-review graph --rebuild-index
```

`--repo` 指定仓库根目录（默认本仓库），`--out` 指定输出目录（默认 `artifacts/liyunian-review`），`--ref` 只影响 `history`，`--rust-analyzer` 指定 rust-analyzer 可执行文件，`--rebuild-index` 强制重新生成 SCIP 索引。每个阶段只写自己的子目录，`all` 还会写顶层 `index.html` 与 `index_summary.json` 把四个阶段的摘要汇总到一页。

Python 依赖（`protobuf`、`tree-sitter`、`tree-sitter-rust`）声明在 `pyproject.toml` 并由 `uv.lock` 锁定；此外需要 PATH 上有 `rust-analyzer` 与 Node.js/npx。SCIP 索引保存在 `artifacts/liyunian-review/graph/index.scip`，默认按受跟踪的 `.rs`、`Cargo.toml` 与工具链配置的修改时间复用缓存；工作区首次生成或源码变化后需要重新跑 rust-analyzer（本机冷启动约 1–2 分钟），`graph` 与 `dead-code` 共用同一份索引。`scip.proto` 与 `scip_pb2.py` 来自 SCIP 项目（Apache-2.0），重新生成用 `uvx --from grpcio-tools python -m grpc_tools.protoc -I scripts/tools/liyunian_review --python_out=scripts/tools/liyunian_review scripts/tools/liyunian_review/scip.proto`。

## 文档站

文档站由 MkDocs Material 从 `docs/` 构建，配置在仓库根目录的 `mkdocs.yml`；指向 `docs/` 之外的相对链接（Rust 源码、脚本、图片、实验证据等）由 `scripts/tools/mkdocs_hooks.py` 在构建时改成 GitHub 链接，源 Markdown 不改。文档依赖放在 `pyproject.toml` 的 `docs` 组：

- 本地预览：`uv run --group docs mkdocs serve`
- 严格构建：`uv run --group docs mkdocs build --strict`（输出到被忽略的 `site/`）
- GitHub Actions：`.github/workflows/governance.yml` 运行 Python 测试、ruff、ty 与文档守卫；`.github/workflows/docs.yml` 严格构建文档并在 `main` 上部署到 GitHub Pages；机器检查、测试、构建、CodeQL 与标签机器人的配置分布在 `.github/workflows/` 下（轻量测试与手动重测试见 [tests.yml](../.github/workflows/tests.yml)，周期性全量测试见 [full-tests.yml](../.github/workflows/full-tests.yml)）。
