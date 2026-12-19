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

- GTK 桌面阅读器、轻量终端阅读器和正在迁移中的 Tauri 桌面预览版。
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

### tbr++ 3.0 桌面预览版

新版位于 [apps/desktop](apps/desktop)，使用 Tauri 2、Vue 3、TypeScript、Pinia、Reka UI 与 Tailwind CSS。三个入口都使用 [tbr-core](crates/tbr-core) 解析书籍。GTK 仍是默认桌面入口。

在 Windows 上准备 Rust stable、MSVC C++ 构建工具、WebView2、Node.js 24 和 pnpm 11。在仓库根目录运行以下命令。

```powershell
pnpm install --frozen-lockfile
pnpm desktop
```

按 `Ctrl+O` 打开本地文件。在右上角「阅读排版」中切换连续滚动或分页，调整字号和横竖排。用空格、左右方向键或 `PageUp` / `PageDown` 翻动正文。分页模式按窗口尺寸重新排版，底部显示当前分段页码和本章进度。切换书籍和关闭窗口时会保存阅读位置，写入失败会保留窗口并提示重试。

选中文字可添加高亮、笔记和标签。在「批注」中点击摘录可回到正文，也可编辑、收藏和导出 Markdown。打开书籍后会自动在后台建立索引，修改批注后只更新受影响的内容。可在「搜索」中查看进度并输入关键词检索，必要时点击「重建本书索引」。

预览版默认共用原有的 `tbr.toml`、`history.sqlite` 和 `tbr-plus.sqlite`。如需独立试读，可在启动前设置以下环境变量，关闭该 PowerShell 窗口后设置即失效。

```powershell
$env:TBR_DATA_DIR = "$PWD\target\preview-profile"
$env:TBR_BOOK = "$PWD\tests\fixtures\annotations.txt"
pnpm desktop
```

生成嵌入前端资源的 Windows 调试程序后，可以直接传入文件路径。

```powershell
pnpm desktop:build --debug
.\apps\desktop\src-tauri\target\debug\tbr-desktop.exe .\tests\fixtures\annotations.txt
```

正文按段加载，每段最多 64 行或 12,288 个字符。滚动模式最多保留三段，分页模式只显示当前段。UTF-8 TXT 打开时会扫描一次文件以计算书籍标识和分段位置，之后按需读取。其他编码会先转码到临时文件。

EPUB 支持书内图片、嵌入字体、标题、引用和强调等排版。阅读器按支持的语义和样式重排正文，不执行书内脚本或加载远程资源。合订本切换和词典仍请使用 GTK 版。

### GTK 桌面版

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

根 Cargo 工作区包含旧版入口和共享核心。Tauri 的 Cargo 工作区和锁文件独立，终端构建无需安装 Node.js 或 WebView。两份锁文件都将 `parcel_selectors` 保持在与 `lightningcss 1.0.0-alpha.55` 兼容的 0.26.4。升级时需要一起验证。

```powershell
cargo test --locked -p tbr-core
pnpm test
pnpm build
cargo clippy --locked --manifest-path apps/desktop/src-tauri/Cargo.toml --all-targets -- -D warnings
```

若已安装 Playwright CLI，可用 `pnpm --filter @tbr/desktop dev` 启动本地页面，再在另一个终端运行以下命令。浏览器测试模拟 Tauri 通信，验证分段滚动、横竖排分页、关闭保存和出错重试。

```powershell
playwright-cli -s=reader open http://localhost:1420
playwright-cli -s=reader run-code --filename=apps/desktop/tests/reading.browser.js
playwright-cli -s=reader close
```

CI 还在 Windows 上单独检查预览版。旧版依赖修复记录见 [依赖审计报告](docs/research/2026-12-09-dependency-audit.md)。

## 本地优先

批注与书库索引保存在本机 SQLite 数据库中。tbr++ 不需要账号，不上传阅读内容，也不提供云同步。

Windows 默认目录为 `%APPDATA%\tbr-plus`，其中 `tbr.toml` 保存配置，`history.sqlite` 保存阅读进度，`tbr-plus.sqlite` 保存批注和书库索引。备份阅读数据时，关闭程序后复制整个目录。

## 许可证

[GPL-2.0-only](LICENSE)
