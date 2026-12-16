# 构建、运行与部署

## 1. 环境要求

| 项目 | 要求 |
|---|---|
| 系统 | Windows 10 或 Windows 11，x64 |
| Rust | 1.92 或更新版本 |
| 工具链 | `stable-x86_64-pc-windows-msvc` |
| 原生工具 | Visual Studio Build Tools、MSVC C++ 工具、Windows SDK |
| 网络 | 首次解析 Cargo 依赖与构建脚本下载运行时组件时需要网络 |

项目使用 Rust 2024 edition。`rusqlite` 使用 bundled SQLite，OCR 依赖 `paddleocr_rs_onnx` 与 `ort`。模型文件已经位于仓库中，不需要额外下载模型。

## 2. 获取依赖与构建

在仓库根目录执行：

```powershell
cargo fetch
cargo check --all-targets
```

构建 GUI 与 CLI：

```powershell
cargo build --release --bins
```

生成文件位于：

```text
target/release/
├── fujian-zfcg-gui.exe
└── fujian-zfcg-cli.exe
```

仅构建 CLI 时可以关闭默认的 `gui` feature，减少需要编译的代码：

```powershell
cargo build --release --no-default-features --bin fujian-zfcg-cli
```

`gpui-kit` 是可选依赖，只由默认 feature `gui` 启用。核心库、检索流程、存储层与 CLI 不依赖任何窗口类型。

## 3. 本地与 Windows 依赖补丁

`Cargo.toml` 使用固定版本：

```toml
gpui-kit = { version = "=0.12.0", default-features = false, features = ["gpui-pre", "component", "assets"] }

[patch.crates-io]
gpui-pre = { path = "vendor/gpui-pre" }
gpui-pre-windows = { path = "vendor/gpui-pre-windows" }
```

`vendor/` 内源码是构建的一部分，应随仓库保留。修改这两处依赖后，使用以下命令确认实际参与解析的版本：

```powershell
cargo tree -i gpui-pre
cargo tree -i gpui-pre-windows
```

`build.rs` 在 MSVC 目标上输出 `/STACK:16777216`，将主线程栈扩大到 16 MiB。GPUI 调试构建的调用栈较深，未设置该链接参数时可能出现栈溢出。

## 4. 运行

### 4.1 GUI

```powershell
cargo run --bin fujian-zfcg-gui
```

Release GUI 使用 Windows GUI 子系统，运行时没有控制台窗口。Debug 构建保留控制台，便于查看启动日志和平台错误。

首次运行时，程序会在可执行文件所在目录创建：

```text
data/
├── app.db
└── exports/
logs/
```

`data/settings.json` 在首次保存设置时生成。

### 4.2 CLI

```powershell
cargo run --no-default-features --bin fujian-zfcg-cli -- --help
```

示例：

```powershell
.\target\release\fujian-zfcg-cli.exe --keywords 档案数字化 档案整理 --start 2026-01-01 --end 2026-12-31 --out 结果.csv
.\target\release\fujian-zfcg-cli.exe --unit 福建医科大学附属第一医院 --page-size 10 --page 2
.\target\release\fujian-zfcg-cli.exe --keywords 档案数字化 --notice-type 采购公告 --out 采购公告.csv
```

| 参数 | 说明 |
|---|---|
| `--keywords 关键词...` | 标题关键词，可指定多个；与 `--unit` 至少提供一个 |
| `--unit 名称` | 采购单位名称 |
| `--start YYYY-MM-DD` | 开始日期 |
| `--end YYYY-MM-DD` | 结束日期 |
| `--purchase-nature 1\|2\|3` | 1 货物、2 工程、3 服务，默认 3 |
| `--notice-type 类型` | 公告类型中文名称或站点编码 |
| `--page-size N` | 每页条数 |
| `--page N` | 页码 |
| `--out 路径` | CSV 输出路径，默认 `结果.csv` |
| `-h`, `--help` | 显示帮助 |

退出码：

- `0`：执行成功或显示帮助。
- `1`：检索、验证码识别或 CSV 导出失败。
- `2`：命令行参数无效。

## 5. 运行数据

GUI 与 CLI 都以当前可执行文件所在目录作为根目录：

```text
<可执行文件目录>/
├── data/
│   ├── app.db
│   ├── settings.json
│   └── exports/
└── logs/
    └── app_YYYY-MM-DD.log
```

`app.db` 使用 SQLite WAL 和 `ON DELETE CASCADE` 外键。日志文件达到 10 MiB 或跨天时切分，并清理 7 天前的日志。

## 6. 发布部署

至少需要复制：

```text
部署目录/
├── fujian-zfcg-gui.exe
└── fujian-zfcg-cli.exe
```

目标机器还需要 MSVC x64 C++ 运行库。若目标机器没有统一安装运行库，应从构建环境取得匹配版本的 DLL 并放在可执行文件旁。部署前可使用：

```powershell
dumpbin /DEPENDENTS target\release\fujian-zfcg-gui.exe
dumpbin /DEPENDENTS target\release\fujian-zfcg-cli.exe
```

核对所有非 Windows 系统 DLL。若编译与打包脚本向 `target/release` 复制了运行时 DLL，也应一并收集。不要把 `.pdb`、`.d` 或 Cargo 中间文件放入部署包。

OCR 模型和字典在编译时嵌入二进制，不需要随包复制 `assets/ocr`。首次运行时可执行文件所在目录必须具有创建 `data/` 和 `logs/` 的写权限。

仓库中的 `release/`、`data/`、`logs/` 与 `target/` 均属于本地生成物，不纳入版本控制。

## 7. 离线构建

在依赖与构建脚本缓存完整后，可以离线检查或构建：

```powershell
cargo check --all-targets --offline
cargo build --release --bins --offline
```

如果清理了 `target/` 且本机没有相应缓存，`ort` 等带构建脚本的依赖可能需要重新联网获取组件。

## 8. 常见问题

### 链接阶段提示找不到 `link.exe` 或 `cl.exe`

确认 Rust 使用 `stable-x86_64-pc-windows-msvc`，并在安装了 Visual Studio Build Tools 与 Windows SDK 的环境中运行 Cargo。

### 首次构建在原生依赖步骤失败

确认网络、代理和 Cargo 镜像配置可用。Cargo 依赖、PROXY/HTTPS_PROXY 以及系统 TLS 配置都会影响首次下载。

### 高 DPI 下窗口尺寸异常

界面通过 Win32 客户区尺寸和窗口缩放因子约束根视图。若问题仍出现，请记录系统缩放比例、显示分辨率和窗口初始尺寸。

### Mica 没有出现

内置材质仅在 Windows 11 22H2（Build 22621）及以上、系统透明效果可用且设置中启用窗口特效时生效。其他情况使用不透明主题背景。

### 验证码模型加载时出现类别数提示

当前英文识别字典与 PP-OCRv4 识别模型的类别数存在已知差异，PaddleOCR-rs 会输出一次提示并忽略超出字典范围的类别。该提示不影响模型加载和数字验证码识别，详见 [OCR 模型说明](../assets/ocr/SOURCES.md)。
