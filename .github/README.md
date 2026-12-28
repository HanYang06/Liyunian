# GitHub 自动化

仓库的 GitHub 配置都在这里：Actions 工作流、标签定义与自动标签规则、Dependabot。核心分界线是**机器检查管代码，脚本治理管仓库与文档**。

## 工作流

| 工作流 | 触发条件 | 做什么 |
| --- | --- | --- |
| `machine-checks.yml` | 改动 Rust 代码、Cargo 清单、依赖、主题或资源 | `cargo fmt --check`、`cargo clippy -D warnings`；依赖变更时 `cargo deny check`；PR 上运行依赖审查 |
| `tests.yml` | 改动 Rust 代码、Cargo 清单、主题或资源 | 轻测试自动跑：`gelv-token`、`gelv-theme`、`p99` 各自的测试，加上全 workspace 的 `--lib` 单元测试；按变更的 crate 用条件跳过无关任务 |
| `tests.yml` 重测试 | 手动 `workflow_dispatch` 并勾选 `heavy` | `gelv-ui`、`gelv-components`、`gelv-gallery`、`gelv-samples` 的集成测试（真实窗口、截图基线与 trybuild）；默认在 `windows-latest` 上运行 |
| `build.yml` | 改动 Rust 代码或 Python 包相关文件 | `cargo build --workspace --locked`；`uv build` 构建 wheel/sdist 并上传 `python-dist` 工件 |
| `governance.yml` | 改动脚本、文档、`mkdocs.yml`、pyproject/uv.lock | Python 单元测试、`ruff check`、`ruff format --check`、`ty check`、文档守卫 `scripts/dev/check-docs.ps1` |
| `docs.yml` | 改动文档、MkDocs 配置、链接 Hook 或文档依赖 | `mkdocs build --strict`；`main` 上部署 GitHub Pages |
| `codeql.yml` | push/PR 到 `main`、每周一次、手动 | CodeQL 分析 `rust` 与 `python` |

重测试里的截图与几何基线绑定固定的 Windows 显示/GPU 配置（见 [engineering-foundation.md](../docs/design/liyunian-gelv/engineering-foundation.md) 与 `gelv/ui/tests/baselines/README.md`），在 `windows-latest` 上可能因跨机像素差而失败；需要固定 runner 时，在仓库变量里设置 `HEAVY_RUNNER`（例如 `self-hosted`），重测试任务会改用它。轻测试不依赖真实窗口与基线，在 PR 与 `main` 上自动运行。

## 标签与机器人

- `labels.yml`：仓库标签的唯一清单；`labels` 工作流在它或自身改动时把它同步到仓库（不删除清单外的其他标签）。
- `labeler.yml` + `pr-labeler.yml`：按 PR 改动的文件路径自动添加 `rust`、`scripts`、`documentation`、`ci`、`tests`、`dependencies` 标签。
- `issue-labeler.yml` + `issue-labeler.yml` 工作流：按 issue 标题与正文里的关键词自动添加 `bug`、`documentation`、`enhancement`、`question`、`scripts`、`rust` 标签；标签名必须在 `labels.yml` 中存在。
- `stale.yml`：每周处理长期没有活动的 issue（90 天标记、30 天后关闭）与 PR（60 天标记、30 天后关闭）；`pinned` 与 `good first issue` 豁免。
- `welcome.yml`：首次提交 issue 或 PR 时发欢迎提示。
- `dependabot.yml`：每周更新 GitHub Actions、Cargo 与 uv 依赖，按组打开 PR 并带上 `dependencies` 与对应领域标签。

新增或修改标签时，先改 `labels.yml` 再改对应规则；工作流本身的权限只申请需要的范围，所以新增机器人时照这个边界写。分支保护暂不配置。

`pr-labeler.yml` 与 `welcome.yml` 使用 `pull_request_target`；公开仓库从 2026-12-02 起默认的 Actions 事件策略会拦截这个事件，所以在仓库设置里创建了一条作用域为这两个工作流的 Actions policy（允许 `issues` 与 `pull_request_target`）。换仓库或迁移设置时要重新创建这条 policy，否则这两个工作流会以 `startup_failure` 结束。
