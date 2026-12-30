# tbr++

> 为值得重访的书而读：一个本地优先的中文阅读、摘录与检索工具。

[![CI](https://github.com/xjn2005/tbr-plus/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/xjn2005/tbr-plus/actions/workflows/ci.yml)
[![Rust 2024](https://img.shields.io/badge/Rust-2024-ea5b0c?style=flat&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![许可证：GPL-2.0-only](https://img.shields.io/badge/许可证-GPL--2.0--only-5e5e5e?style=flat)](LICENSE)

## 桌面阅读器

tbr++ 3.0 使用 Tauri 2、Vue 3、TypeScript 和 Pinia。桌面版与独立的终端阅读器共享 [Rust 阅读核心](crates/tbr-core)。Windows 桌面版使用 WebView2，原有 GTK 界面已移除。

- 打开 EPUB、TXT、Markdown、HTML 和 Haodoo。书库展示所有仍可访问的历史书籍，按需加载 EPUB 封面。
- 在网格和列表间切换，按书名筛选，按最近阅读、书名或格式排序，收藏常读书籍。
- 切换横排或竖排、滚动或分页，调整字号、字体、行距、段落间距、版心宽度和首行缩进。可选素白、暖纸或夜间主题。
- 在有目录的书中按标题跳转，选中文字添加高亮、笔记和标签。
- 按关键词、收藏或待整理筛选本书批注，点击摘录回到正文，导出 Markdown。
- 在本书或整个本地书库中搜索正文、批注和标签，支持中文单字和中英文混排。

目前不支持 PDF、云同步和移动端。原 GTK 版的词典、合订本分册切换及专有排版选项尚未迁移。终端版仍可单独安装和使用。

### 在 Windows 上启动

如果使用打包版本，运行安装程序或解压便携包后打开 `tbr-desktop.exe`。便携包中的 `tbr-plus.exe` 是终端阅读器。

从源码运行时，请准备 Rust stable（至少 1.92）、MSVC C++ 构建工具、WebView2、Node.js 24 和 pnpm 11。仓库在 `package.json` 中指定了 pnpm 版本。

```powershell
git clone https://github.com/xjn2005/tbr-plus.git
cd tbr-plus
pnpm install --frozen-lockfile
pnpm dev
```

`pnpm desktop` 也可启动桌面应用。直接运行 Vite 只能预览界面，访问本机书籍需要 Tauri。

| 操作 | 快捷键 |
| --- | --- |
| 打开本地书籍 | `Ctrl+O` |
| 搜索本书 | `Ctrl+F` |
| 搜索整个书库 | `Ctrl+K` |
| 下一页 | 空格、`→`、`PageDown` |
| 上一页 | `←`、`PageUp` |
| 切换专注阅读 | `F8` |
| 退出专注、取消编辑或收起侧栏 | `Esc` |

打开书籍后自动在后台建立全文索引。正文每段最多 64 行或 12,288 个字符，滚动模式最多保留三段，分页模式只显示当前段。UTF-8 TXT 打开时扫描一次，其他编码先转码到临时文件。EPUB 读取书内图片和字体，按支持的语义重排正文。

### 数据与迁移

Windows 默认沿用 `%APPDATA%\tbr-plus`。其中 `tbr.toml` 保存配置，`history.sqlite` 保存进度和书籍收藏，`tbr-plus.sqlite` 保存批注和索引。桌面排版偏好由 WebView 本地存储保存。升级前建议关闭旧版并备份整个数据目录。

首次升级会在事务中从本机已有的索引正文重建搜索词，书库较大时首次启动可能较慢。旧配置中的 `[gui]` 字段会保留。桌面端打开改名或移动过的 TXT 时，若原文件已不存在且能唯一匹配原内容，会尝试恢复原书的批注与进度。内容已改变或存在多个候选时，请保留原书和备份。

可在单独的 PowerShell 会话中指定测试数据目录和初始书籍。

```powershell
$env:TBR_DATA_DIR = "$PWD\target\preview-profile"
$env:TBR_BOOK = "$PWD\tests\fixtures\annotations.txt"
pnpm dev
```

## 终端版

根 Cargo 工作区只编译终端和共享核心，无需安装 Node.js 或桌面开发库。

```powershell
cargo run --locked -- .\tests\fixtures\annotations.txt
```

省略书籍路径会恢复最近阅读，按 `q` 退出并保存进度。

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

## 构建与验证

桌面端在 [apps/desktop](apps/desktop)，使用独立 Cargo 工作区和锁文件。打包命令会自动检查 TypeScript 并构建前端。

```powershell
pnpm desktop:build --debug
node apps/desktop/tests/native.mjs debug
.\apps\desktop\src-tauri\target\debug\tbr-desktop.exe .\tests\fixtures\annotations.txt
pnpm desktop:package --bundles nsis '--' --locked
```

正式安装包输出到 `apps/desktop/src-tauri/target/release/bundle/nsis/`。首次打包需要下载 NSIS 工具。发布工作流见 [Windows release](.github/workflows/binary.yaml)。

```powershell
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
pnpm test
pnpm build
pnpm test:browser
cargo fmt --manifest-path apps/desktop/src-tauri/Cargo.toml --check
cargo clippy --locked --manifest-path apps/desktop/src-tauri/Cargo.toml --all-targets -- -D warnings
cargo audit --deny yanked
cargo audit --deny yanked --file apps/desktop/src-tauri/Cargo.lock
```

依赖审计需安装 `cargo-audit`。两份锁文件中的 `parcel_selectors` 保持在与 `lightningcss 1.0.0-alpha.55` 兼容的 0.26.4，升级时需一起验证。

浏览器测试通过 Playwright 启动临时本地服务，在构建产物上模拟 Tauri 通信。Windows 默认使用 Edge，其他系统默认使用 Chrome，可以用 `BROWSER_CHANNEL` 指定已安装的浏览器通道。修改前端后先执行 `pnpm build`。Windows 原生启动测试使用临时数据目录打开样例 TXT，检查 WebView2 是否触发了后台索引。

### 持续集成与发布

[CI](.github/workflows/ci.yml) 在拉取请求、主分支推送或手动运行时检查格式和工作流、测试 Linux 与 Windows 上的 Rust 工作区、构建 Windows 桌面端并运行浏览器测试，同时审计两份 Cargo 锁文件。

推送 `v*.*.*` 标签或在发布工作流中指定已有标签时，发布流程复用该标签的 CI 检查。全部通过后，发布任务从同一轮构建产物生成 Windows x64 便携包、NSIS 安装包和 `SHA256SUMS`。只有发布任务拥有仓库内容写权限。

## 许可证

[GPL-2.0-only](LICENSE)
