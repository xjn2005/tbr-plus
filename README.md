# tbr++

> 为值得重访的书而读：一个本地优先的中文阅读、摘录与检索工具。

[![CI](https://github.com/xjn2005/tbr-plus/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/xjn2005/tbr-plus/actions/workflows/ci.yml)
[![Rust 2024](https://img.shields.io/badge/Rust-2024-ea5b0c?style=flat&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![许可证：GPL-2.0-only](https://img.shields.io/badge/许可证-GPL--2.0--only-5e5e5e?style=flat)](LICENSE)

## 适合你，如果……

- 你想读 EPUB、TXT、HTML、Haodoo 或 Markdown，并重视中文横排与竖排体验。
- 你希望高亮、批注、标签和阅读记录只留在自己的电脑上。
- 你想在读完之后，按正文、批注或标签重新找到一本书里的段落。

## 当前支持

- GTK 桌面阅读器与轻量终端阅读器。
- EPUB、TXT、HTML、Haodoo、Markdown。
- 高亮、批注、标签、收藏、待整理、Markdown 摘录导出与书库检索。

暂不支持 PDF、账号、云同步、移动端和 AI 总结。

## 快速开始

使用 Rust 1.92 或更新版本。克隆项目后，在项目目录中运行以下命令，即可用仓库内的文本样例预览终端阅读器。

```powershell
git clone https://github.com/xjn2005/tbr-plus.git
cd tbr-plus
cargo run --locked --no-default-features -- .\tests\fixtures\annotations.txt
```

按空格翻页，按 `/` 搜索，按 `Ctrl+X` 切换横排和竖排，按 `q` 退出。

### 桌面预览

桌面版需要 GTK 4.12 或更新版本的开发文件、`pkg-config` 和对应运行库。在已配置好 GTK 的终端中运行以下命令。

```powershell
cargo run --locked -- .\tests\fixtures\annotations.txt
```

Windows 上，如果 GTK 位于 `C:\msys64\ucrt64`，可在 PowerShell 中先配置当前会话。

```powershell
$env:PATH = "C:\msys64\ucrt64\bin;$env:PATH"
pkg-config --modversion gtk4
cargo run --locked -- .\tests\fixtures\annotations.txt
```

`pkg-config` 应输出至少 `4.12`。其他安装位置请使用对应的 `bin` 目录。Windows 发布构建的 CLANG64 配置见 [发布工作流](.github/workflows/binary.yaml)。

### 打开自己的书

将样例路径换成书籍的实际路径，含空格的路径需要加引号。

```powershell
cargo run --locked -- "D:\Books\我的书.epub"
```

在已安装 GTK 的环境中，也可通过 `cargo run --locked -- --terminal "D:\Books\我的书.epub"` 启动终端界面。使用纯终端构建时，运行 `cargo run --locked --no-default-features -- "D:\Books\我的书.epub"`。

省略书籍路径会恢复最近一次阅读。桌面版可用 `Ctrl+O` 打开文件。需要更多页面测试翻页时，可以把样例路径换成 `README.md`。

## 怎么使用

1. 在桌面阅读器中拖动选中文字，右键选择「高亮与批注」。输入批注和标签后，点击颜色按钮保存。
2. 打开侧栏的「批注」页，回看、编辑、收藏或标记待整理的摘录。点击摘录可回到原文。
3. 在「批注」页点击「导出 Markdown」，选择位置保存摘录。
4. 打开书籍后会在后台建立全文索引。待状态栏显示「书库已索引」后，打开侧栏的「书库」页，输入正文、批注或标签中的关键词并按 `Enter`，点击结果回到书中。

### 终端快捷键

| 按键 | 操作 |
| --- | --- |
| 空格、`PageDown` / `PageUp` | 下一页 / 上一页 |
| `↓` / `↑` | 下一行 / 上一行 |
| `/`，输入后按 `Enter` | 搜索 |
| `n` / `N` | 下一个 / 上一个搜索结果 |
| `Ctrl+X` | 切换横排 / 竖排 |
| `c` | 章节目录 |
| `h` | 阅读历史 |
| `t` | 切换明暗主题 |
| `q` | 退出并保存阅读进度 |

高亮、批注、书库检索和 Markdown 摘录导出通过桌面界面使用。

### 开发验证

```powershell
cargo fmt --check
cargo test --locked --no-default-features
cargo test --locked --all-features
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo audit --deny yanked
```

全功能测试和 Clippy 需要 GTK 开发环境。`cargo audit` 需要先安装 `cargo-audit`。终端界面需要在交互式终端中运行。

GUI 布局测试还需要显示环境。Linux 无桌面环境下可安装 Xvfb，并运行 `xvfb-run -a cargo test --locked --all-features`。测试覆盖窄侧栏、浅深色主题和控件边界，预览截图输出到 `target/gui-preview/`。

CI 将格式、Clippy、两种功能组合测试、Linux / Windows 终端构建和依赖审计拆为 7 个独立任务。依赖修复和剩余维护警告见 [依赖审计报告](docs/research/2026-12-09-dependency-audit.md)。

## 本地优先

批注与书库索引保存在本机 SQLite 数据库中。tbr++ 不需要账号，不上传阅读内容，也不提供云同步。

Windows 默认目录为 `%APPDATA%\tbr-plus`，其中 `tbr.toml` 保存配置，`history.sqlite` 保存阅读进度，`tbr-plus.sqlite` 保存批注和书库索引。备份阅读数据时，关闭程序后复制整个目录。

## 许可证

[GPL-2.0-only](LICENSE)
