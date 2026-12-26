# 待办

相关：[开发路线图](roadmap.md) · [格律设计文档](design/liyunian-gelv/README.md)

> 只列当前阶段（M0、M1、M2）的动作；完成一项勾一项。里程碑定义和完成判据见路线图，不在这里重复。

## M0 · 决策与仓库骨架（先做）

已完成：

- [x] 固定工具链：`rust-toolchain.toml`（1.99.0；clippy、rustfmt、rust-analyzer、llvm-tools、rust-src）
- [x] 工作区 lints（unsafe_code forbid、missing_docs、clippy all + pedantic）与 `deny.toml`（cargo-deny）
- [x] 移除根目录占位 Cargo 项目和 `src/main.rs`；`.gitignore` 忽略任意层级 `target/`
- [x] 建 `gelv/token/` crate（包名 `gelv-token`）并加入根 workspace；用标准 Cargo 命令跑 fmt / clippy / test / deny
- [x] `gelv-token` 的 dev-dependencies：proptest、insta
- [x] 安装 cargo-nextest、cargo-insta、cargo-machete、cargo-llvm-cov（可选开发工具；构建只依赖 Rust 工具链）
- [x] 根 README 指向文档索引与路线图

仍待拍板：

- [ ] 确认目标平台与首发窗口形态，写入 `docs/decisions/`
- [ ] 确认三对象边界（tokens.md §2）与需求集合收集方式（建议：显式登记 + builder 累积）
- [ ] 底座能力预检（1–2 天）：GPUI 0.3.0 与 iced 0.14 在目标平台上的中文排版、IME、AccessKit / UI Automation、DPI、截图确定性；记录结论与风险
- [ ] 决定真实主题的规范格式（JSON 或 TOML），另一种只做兼容测试
- [x] 决定 Token 标量值类型放在哪个 crate：v0 放在 `gelv-token` 内

## M1 · Token 核（第一段实代码）

- [x] 值类型归属（v0 在 `gelv-token`）与需求集合 API（显式登记 + builder 累积 + `DemandSet`）
- [x] key 语法校验与单元测试
- [x] `RawValue`、`KvBatch`、诊断结构
- [x] JSON adapter、TOML adapter；同内容同结果测试
- [x] `SourceToken`；挂载顺序、同源重复报错、跨源覆盖
- [x] `Token<T>` 常量句柄（`const fn new`、不实现 Deref）与类型化 `get`
- [x] 引用解析：前向/后向、成环报错、类型一致
- [x] `TokenValue` trait 与标量转换器：Color、Length、Number、Duration、Easing、FontWeight、FontFamily
- [x] `TokenStore` builder：挂载 → 读取 → 合并 → 需求 → 预热 → 冻结
- [x] `ThemeSnapshot`：只读 `get`、缓存、未预热/跨快照错误
- [x] 需求集合收集 API（异构句柄的类型擦除方案）
- [x] 错误模型：源、阶段、key、期望类型、原始值摘要
- [x] tokens.md §9 验收逐条有测试
- [x] 属性测试（固定种子）覆盖 key 语法、引用环与覆盖顺序
- [x] 诊断/错误输出的 insta 快照回归
- [x] 公开 API 文档注释（`missing_docs` 零警告）
- [x] compile-fail 测试：`ThemeSnapshot::get` 拒绝类型不匹配的句柄
- [ ] 可选：一个最小 CLI/示例，加载主题并打印取值，便于人工检查

## M2 · 最小主题数据（可与 M1 并行）

- [ ] 选色板，填齐四个 profile 的全部 `color.*` 语义角色
- [ ] 字体族选型与许可证核实（含中文回退）
- [ ] elevation 四级配方数值
- [ ] motion 曲线值；`layer.*`、`layout.*` 断点、`opacity.*`
- [ ] `themes/` 下 base 与 light / dark / light-high / dark-high
- [ ] 复合类型（Shadow、TextStyle 等）转换与预热
- [ ] 对比度自动检查
- [ ] 导出 token 值清单，供陈列室与擂台使用

## 暂不做（防止提前开工）

- 不写业务页面；不搭陈列室 UI（等 M3 底座拍板）；不预研 HTML 邮件正文渲染（放到产品期）；不引入第二套 UI 框架。
