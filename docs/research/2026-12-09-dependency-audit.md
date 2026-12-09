# 依赖审计与 CI 拆分

审计日期为 2026-12-09，覆盖 `Cargo.toml`、`Cargo.lock`、所有功能与目标平台的 SQLite 依赖树，以及 CI 使用的 Actions。在线更新 RustSec 数据库后，扫描了 418 项锁定依赖。

## 已修复的问题

首次 GitHub CI 审计发现 5 条漏洞公告和 4 个已撤回的依赖版本。本地旧缓存仅包含 1,349 条公告，更新后为 1,630 条，因此 CI 的在线审计保留独立运行。

| 依赖 | 原版本 | 修复版本 | 原因 |
| --- | --- | --- | --- |
| `ctutils` | 0.4.3 | 0.4.6 | RUSTSEC-2026-0385，常量时间运算实现问题 |
| `rusqlite` / `libsqlite3-sys` | 0.31.0 / 0.28.0 | 0.41.1 / 0.39.1 | RUSTSEC-2026-0459，bundled SQLite 更新至 3.54.1 |
| `serde_json` | 1.0.154 | 1.0.157 | RUSTSEC-2026-0649、0650、0659，解析与反序列化问题 |
| `serde`、`serde_core`、`serde_derive` | 1.0.229 | 1.0.230 | 原版本已撤回 |
| `pin-project-lite` | 0.2.17 | 0.2.19 | 原版本已撤回 |

修复版本依据 RustSec 公告和上游发布记录。 [SQLite 公告](https://rustsec.org/advisories/RUSTSEC-2026-0459)、[ctutils 修复](https://github.com/RustCrypto/utils/pull/1569)、[JSON 栈溢出公告](https://rustsec.org/advisories/RUSTSEC-2026-0650)、[JSON 校验公告](https://rustsec.org/advisories/RUSTSEC-2026-0649)、[JSON 错误消息公告](https://rustsec.org/advisories/RUSTSEC-2026-0659)。

## SQLite 与词典兼容

所有平台统一启用 `bundled`，使用锁文件中的已修复 SQLite。`fallible_uint` 保留现有 `usize`、`u64` 数据库参数的受检转换。

已发布的 Stardict 0.2.3 仍要求 Rusqlite 0.38，与修复版本的原生 SQLite 链接约束冲突。项目通过 `vendor/stardict` 保存当前使用的 0.2.2 源码，仅修改依赖清单以兼容 Rusqlite 0.41.1。上游源码、许可证、版本来源和后续替换条件均随补丁保存。上游发布兼容版本后，可移除此本地补丁。 [上游依赖清单](https://raw.githubusercontent.com/zangloo/stardict/master/Cargo.toml)。

跨平台依赖树确认应用和词典共用一套 `libsqlite3-sys 0.39.1`。回归测试覆盖旧批注数据库迁移、FTS5 检索，以及真实词典创建 SQLite 缓存后重新打开查询。词典补丁的源码与发布版逐文件比对一致，并人工检查了 RustSec 数据库中有关 Stardict 的记录。

## 剩余维护警告

`cargo audit --deny yanked` 通过，剩余 5 条停止维护警告来自以下依赖。

| 依赖 | 引入路径 |
| --- | --- |
| `fxhash 0.2.1` | Scraper / Lightning CSS 的选择器依赖 |
| `paste 1.0.15` | Lightning CSS |
| `rustybuzz 0.13.0` | Resvg → Usvg |
| `ttf-parser 0.20.0` | SVG 与字体解析链 |
| `ttf-parser 0.25.1` | Ab_glyph → Owned TTF Parser |

后续更新需要分别验证 HTML/CSS 语义、SVG 渲染和字体度量。维护状态警告仍由审计输出。 [fxhash](https://rustsec.org/advisories/RUSTSEC-2025-0057)、[paste](https://rustsec.org/advisories/RUSTSEC-2024-0436)、[rustybuzz](https://rustsec.org/advisories/RUSTSEC-2026-0206)、[ttf-parser](https://rustsec.org/advisories/RUSTSEC-2026-0192)。

## CI 的 7 个任务

| 任务 | 环境 | 检查内容 |
| --- | --- | --- |
| Format | Ubuntu 24.04 | Rustfmt |
| Clippy | Ubuntu 24.04 + GTK | 所有目标与功能，警告视为错误 |
| Tests (all-features) | Ubuntu 24.04 + GTK | 桌面与公共核心测试 |
| Tests (no-default-features) | Ubuntu 24.04 | 纯终端与公共核心测试 |
| Terminal build (ubuntu-24.04) | Ubuntu 24.04 | 纯终端构建，警告视为错误 |
| Terminal build (windows-latest) | Windows | 纯终端构建，警告视为错误 |
| Dependency audit | Ubuntu 24.04 | 在线更新 RustSec，拒绝已知漏洞与已撤回版本 |

任务独立调度，矩阵使用 `fail-fast: false` 保留其他组合的结果。构建和测试使用 `--locked`。GTK 仅在 Clippy 与全功能测试中安装。缓存按任务区分，同分支新提交会取消旧 CI，支持手动触发。

Checkout 更新至 v7，与仓库现有发布工作流一致。 [Checkout 上游说明](https://github.com/actions/checkout)。

## 本地验证

- `cargo test --locked --all-features` 通过，36 项单元测试与 1 项集成测试。
- `cargo test --locked --no-default-features` 通过，30 项单元测试与 1 项集成测试。
- 全功能 Clippy、Rustfmt、纯终端警告拒绝构建和默认桌面构建通过。
- 在线 `cargo audit --deny yanked` 通过，剩余上述 5 条维护警告。
- YAML 结构检查通过，跨平台依赖树仅含 `libsqlite3-sys 0.39.1`。
