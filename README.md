# 福建省政府采购网招投标公告采集器

一个面向 Windows 的原生 Rust 桌面应用与命令行工具，用于检索福建省政府采购网的采购公告、结果公告、合同公示与采购意向公开信息。

应用使用 GPUI Kit 构建界面，以 SQLite 保存检索任务和公告记录，并在本机完成接口签名、验证码识别、结果去重及 CSV 导出。

## 功能

- 按标题关键词检索，也支持在同一输入框内使用 `采购单位：名称` 或 `单位：名称` 指定采购单位。
- 支持起止日期、采购品目和公告类型筛选。
- 多个关键词依次检索，结果按公告时间与标题去重后写入任务记录。
- 自动生成站点接口签名，并使用随程序分发的 PP-OCRv4 模型离线识别验证码。
- 检索任务、公告结果和检索条件保存在本地 SQLite 数据库。
- 历史页可查看任务与公告明细、回填条件重新检索、删除任务及导出 CSV。
- 检索结果支持分页、排序、单元格或整行选择、复制与列显示控制。
- 提供浅色、深色和跟随系统三种主题；Windows 11 22H2 及以上可使用 DWM Mica 窗口材质。
- 同时提供无控制台的 GUI 程序和可脚本化的 CLI 程序。

## 技术栈

| 领域 | 实现 |
|---|---|
| 语言与构建 | Rust 2024 edition，Cargo |
| 图形界面 | GPUI Kit 0.12，启用 `gpui-pre`、`component`、`assets` |
| 网络 | `reqwest`，Windows 下使用系统 TLS |
| 本地存储 | `rusqlite`，启用 bundled SQLite |
| OCR | `paddleocr_rs_onnx`，模型文件随程序放在 `models/ocr/` 目录 |
| Windows 集成 | `windows-sys`、`raw-window-handle` |
| 并发 | 独立检索线程、原子取消标记与异步事件通道 |

仓库在 `vendor/gpui-pre` 和 `vendor/gpui-pre-windows` 中固定了 GPUI 后端版本，并通过根目录 `Cargo.toml` 的 `[patch.crates-io]` 使用这些本地源码。

## 快速开始

环境要求：

- Windows 10/11 x64
- Rust 1.92 或更新版本，使用 `x86_64-pc-windows-msvc` 工具链
- Visual Studio Build Tools 与 Windows SDK

```powershell
cargo fetch
cargo run --bin fujian-zfcg-gui
```

也可以用根目录的 `build.bat` 构建发布版（默认 `all`）：

```powershell
.\build.bat cli   # 仅构建 CLI，生成根目录 fujian-zfcg-cli.zip
.\build.bat gui   # 仅构建 GUI，生成根目录 fujian-zfcg-gui.zip
.\build.bat all   # 构建 GUI 与 CLI，生成根目录 fujian-zfcg-all.zip
```

运行命令行版本：

```powershell
cargo run --no-default-features --bin fujian-zfcg-cli -- --help
```

构建发布版：

```powershell
cargo build --release --bins
```

完整环境说明与部署步骤见 [docs/BUILD.md](docs/BUILD.md)。

## 命令行

```powershell
# 按多个标题关键词检索
.\fujian-zfcg-cli.exe --keywords 档案数字化 档案整理 --start 2026-01-01 --end 2026-12-31 --out 结果.csv

# 只按采购单位检索第二页
.\fujian-zfcg-cli.exe --unit 福建医科大学附属第一医院 --page-size 10 --page 2

# 按中文公告类型筛选
.\fujian-zfcg-cli.exe --keywords 档案数字化 --notice-type 采购公告 --out 采购公告.csv
```

主要参数包括 `--keywords`、`--unit`、`--start`、`--end`、`--purchase-nature`、`--notice-type`、`--page-size`、`--page` 和 `--out`。`--notice-type` 同时接受中文名称与站点编码。

## 项目结构

```text
.
├── Cargo.toml / Cargo.lock
├── build.rs
├── assets/ocr/              OCR 模型、字典与来源说明
├── src/
│   ├── bin/gui.rs           GUI 可执行文件入口
│   ├── bin/cli.rs           CLI 可执行文件入口
│   ├── core/                请求、签名、OCR、字段解析与数据模型
│   ├── services/            后台检索任务调度
│   ├── storage/             SQLite、设置、导出、日志与路径
│   ├── platform/            Windows 原生能力
│   ├── ui/                  GPUI 界面、主题、表格与页面
│   ├── cli.rs               命令行解析与执行
│   ├── error.rs             用户可读错误类型
│   └── lib.rs               公共模块
├── vendor/                  固定版本的 GPUI 源码
├── docs/
│   ├── ARCHITECTURE.md      架构与关键实现
│   └── BUILD.md             构建、运行与部署
└── target/                  Cargo 构建输出
```

界面由检索、历史记录和设置三个页面组成。页面切换、后台检索、持久化与 Windows 原生集成分别由独立模块承担，具体边界与数据流见 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)。

## 本地数据

GUI 与 CLI 都使用可执行文件所在目录作为应用根目录：

```text
<可执行文件目录>/
├── models/ocr/              OCR 模型与字典（det.onnx、rec.onnx、keys.txt）
├── data/
│   ├── app.db               SQLite 数据库
│   ├── settings.json        应用设置
│   └── exports/             默认 CSV 导出目录
└── logs/
    └── app_YYYY-MM-DD.log   运行日志
```

SQLite 启用 WAL 与外键约束；日志按天和 10 MiB 切分，并清理 7 天前的文件。CSV 使用 UTF-8 with BOM、中文表头与 CRLF 行结束符，可直接使用表格软件打开。

## 网络与离线资源

- 运行时只访问 `https://zfcg.czt.fujian.gov.cn` 及其静态资源。
- OCR 模型与字典随程序目录（`models/ocr/`）发布，首次使用时在本机加载，运行时不下载模型。
- 应用不包含自动更新、遥测或远程配置。
- 公告、任务、设置和日志均保存在本机应用目录。

## 更多文档

- [架构说明](docs/ARCHITECTURE.md)
- [构建与部署](docs/BUILD.md)
- [OCR 模型来源与许可证](assets/ocr/SOURCES.md)
