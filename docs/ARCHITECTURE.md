# 架构说明

## 1. 总体结构

项目是一个 Cargo package，同时提供公共库、GUI 可执行文件和 CLI 可执行文件。依赖方向保持单向：

```text
bin/gui ──> ui ──> services ──> core
             │          │
             └──────────┴────> storage

bin/cli ──> cli ──> core
                     │
                     └────> storage

platform ──> Windows 原生接口
```

`core` 不依赖 GPUI，负责网络协议、签名、OCR、解析和数据模型；`storage` 只处理本地持久化与文件；`services` 组织后台检索任务；`ui` 管理窗口、页面和交互。

## 2. 模块边界

### 2.1 `src/core`

| 文件 | 职责 |
|---|---|
| `constants.rs` | 站点地址、公告类型选项、默认分页参数和显示限制 |
| `signature.rs` | 使用 RSA、MD5、SHA-1 生成站点请求所需的时间戳与签名头 |
| `client.rs` | 维护 HTTP 会话、站点参数、验证码重试、分页检索和详情链接 |
| `captcha.rs` | 从程序目录的 `models/ocr/` 加载 OCR 模型，预处理验证码并过滤识别结果 |
| `keywords.rs` | 解析关键词分隔符，并从输入中提取采购单位指令 |
| `amount.rs` | 解析中标金额并格式化显示值 |
| `record.rs` | `NoticeRecord`、`TaskRecord`、接口行转换与去重排序 |

`FujianZfcg` 封装一次检索所需的 HTTP 客户端、Cookie 会话和 OCR 引擎。验证码模型在任务首次需要识别时懒加载，每个后台检索线程持有自己的客户端实例。

### 2.2 `src/services`

`services::search` 负责把界面提交的检索条件转换为后台任务：

1. 创建独立线程和任务级 `AtomicBool` 取消标记。
2. 对每个关键词构造 `SearchQuery` 并调用 `FujianZfcg::search`。
3. 将返回行转换为 `NoticeRecord`，在事务中写入 SQLite。
4. 通过 `futures::channel::mpsc` 向界面发送关键词进度、完成或失败事件。
5. 在任务结束时写入 `success`、`stopped` 或 `failed` 状态及计数。

取消标记会在关键词请求前和验证码重试之间检查。网络、解析和 OCR 均不占用界面渲染线程。

### 2.3 `src/storage`

| 文件 | 职责 |
|---|---|
| `paths.rs` | 根据当前可执行文件定位 `data/`、`logs/` 与 `models/ocr/` |
| `config.rs` | 读取、规范化并原子保存 `settings.json` |
| `db.rs` | 初始化 schema、管理任务与公告、事务批量插入和查询 |
| `exporter.rs` | 生成 UTF-8 with BOM、CRLF、10 列中文表头的 CSV |
| `logging.rs` | 线程安全的文件日志、大小与日期轮转、过期清理 |

数据库包含 `search_tasks` 与 `notices` 两张表：

- `search_tasks` 保存关键词、采购单位、日期、品目、公告类型、页码、状态、计数、错误和时间。
- `notices` 通过 `task_id` 关联任务，并以 `(task_id, notice_time, title)` 唯一索引避免同一任务中的重复公告。
- 外键使用 `ON DELETE CASCADE`，删除任务时同步删除其公告。
- 连接启用 WAL；公告批量写入使用事务与预处理语句。

打开数据库时会核对当前 schema 所需列并完成必要的结构补齐，确保程序始终以同一组字段读写数据。

### 2.4 `src/platform`

`platform::windows` 只封装业务需要的 Win32 能力：

- 使用 `RtlGetVersion` 读取真实 Windows Build。
- Windows 11 22H2 及以上且用户启用窗口特效时，通过 DWM 设置 Mica。
- Mica 初始化失败或系统不支持时回退到不透明背景，不中断启动。
- 同步设置系统标题栏的深色模式。
- 通过 `GetClientRect` 换算逻辑客户区，处理高 DPI 下的布局尺寸。
- 通过 `ShellExecuteW` 打开公告链接和目录，通过 `MessageBoxW` 显示启动阶段错误。

材质策略集中在 `material_for_build`，窗口创建、设置切换和界面绘制读取同一个 `MaterialMode`，避免外观状态分叉。

### 2.5 `src/ui`

`AppView` 是窗口根视图，持有：

- 应用路径、数据库句柄和当前设置；
- 当前页面及页面切换动画状态；
- 检索表单、后台任务和实时结果；
- 历史任务、历史明细和设置表单；
- 表格实体、主题和窗口材质状态。

三个页面分别由 `search_page.rs`、`history_page.rs` 和 `settings_page.rs` 渲染：

- **检索页**：条件表单、进度、结果表、列显示、分页、导出与停止操作。
- **历史页**：任务列表、公告明细、重新检索、删除和导出。
- **设置页**：验证码重试次数、每页条数、导出目录、窗口特效与主题。

`tables.rs` 提供公告和任务表格委托；`widgets.rs` 统一页面背景、卡片、表单与按钮样式；`theme.rs` 集中定义浅色和深色语义色板。

## 3. 页面切换与渲染

页面切换采用“内容缓存 + 绘制期位移”，避免在每一帧重新布局整页：

1. `PageRegion` 是订阅 `AppView` 状态的 GPUI 实体，负责生成当前页面的元素树。
2. `AppView` 通过 `Entity::cached` 保存页面子树；页面数据变化时由订阅触发缓存失效和重绘。
3. 切换页面时只记录目标页面、导航方向和起始时间。
4. `Shifted` 自定义元素在 `paint` 阶段应用纵向视觉位移与裁剪；布局尺寸在动画期间保持不变。
5. 页面进入动画时长 250 ms，位移方向由侧栏导航顺序决定，初始偏移为 24 px，并使用缓出曲线。
6. 侧栏选中指示块通过同一时长的曲线过渡到新位置。
7. 系统启用“减少动态效果”时禁用页面进入位移。

因此，动画开销集中在合成与绘制阶段，不会在每一帧重复计算表单和表格布局。各页面缓存同时由 `PageRegion` 的订阅更新，页面切换后仍会显示最新任务和历史数据。

窗口由 42 px 自绘标题栏和 48 px 图标侧栏组成。正文区域使用独立圆角容器；Mica 模式下背景保持透明以透出系统材质，不透明模式下使用主题表面色。

## 4. 界面主题与窗口材质

主题模式保存为 `auto`、`light` 或 `dark`：

- `auto` 读取窗口的系统外观，并随系统外观变化更新。
- `Theme::update` 将语义色写入 GPUI 主题，包括正文、表面层、描边、控件、主按钮与强调色。
- 页面背景、侧栏、正文容器、卡片和表格都通过语义令牌取色。

Windows 材质规则：

- Build `22621` 及以上且窗口特效开启：尝试 `DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_MAINWINDOW`。
- 设置失败、句柄不可用或系统版本不支持：使用 `Opaque`。
- 不透明模式使用完整主题背景；Mica 模式通过透明根表面透出系统背景。
- 所有绘制与交互仍由应用完成，包括标题栏拖动、最小化、最大化和关闭区域。

## 5. 检索数据流

```text
检索页 / CLI
    │
    ├── 解析关键词、采购单位、日期、品目、公告类型与页码
    │
    ▼
FujianZfcg
    ├── 生成签名与请求参数
    ├── 获取站点参数和验证码
    ├── PaddleOCR-rs 本机识别
    ├── 分页接口请求与重试
    └── 转换为 NoticeRecord
    │
    ├── SQLite：任务状态、计数、公告
    ├── CSV：命令行输出或界面导出
    └── SearchEvent：进度、完成、失败
            │
            ▼
          AppView
```

CLI 在进程内执行同一套 `FujianZfcg` 与记录转换逻辑，随后去重、按发布时间排序并写出 CSV。GUI 则把每条检索条件作为任务的一部分持久化，并通过事件通道增量刷新状态和表格。

## 6. 配置与文件格式

`data/settings.json` 使用 UTF-8 JSON，保存以下字段：

| 字段 | 含义 |
|---|---|
| `retry` | 验证码与接口重试次数，范围 1–20 |
| `page_size` | 每页公告数，范围 1–100 |
| `export_dir` | 默认导出目录 |
| `window_effect` | 是否尝试启用 Mica |
| `theme` | `auto`、`light` 或 `dark` |

读取时对缺失字段使用默认值，对无效类型和超出范围的值进行规范化。保存时先写临时文件，再替换目标文件。

CSV 列顺序固定为：

`关键词`、`发布时间`、`区划`、`采购单位`、`公告标题`、`代理机构`、`项目编号`、`预算(元)`、`中标金额`、`公告链接`。

## 7. 依赖与构建约束

- `gpui-kit` 固定为 `0.12.0`，只启用 Windows 桌面所需功能。
- 根目录通过 `[patch.crates-io]` 将 `gpui-pre` 与 `gpui-pre-windows` 指向 `vendor/` 内的固定源码。
- MSVC 构建通过 `build.rs` 将主线程栈设为 16 MiB，以容纳 GPUI 调试构建中的深调用栈。
- Release profile 启用体积优化、LTO、单代码生成单元和符号剥离。
- OCR 模型与字典不嵌入二进制，运行时从可执行文件同级的 `models/ocr/` 读取（首次检索时懒加载）；界面图标由 `gpui_kit::assets::AllAssets` 提供。

## 8. 生命周期与错误处理

- GUI 在退出时请求取消当前检索，并等待后台线程结束；超时后继续退出。
- 后台错误转换为 `SearchEvent::Failed` 与日志记录，同时把任务状态写为 `failed`。
- 设置损坏、数据库无法打开和关键路径无法创建都会产生明确错误；启动阶段直接阻塞的错误使用原生消息框展示。
- 日志初始化失败不会阻止应用启动，错误写入标准错误输出。
- 平台相关调用失败时保留可用的不透明界面路径，不让装饰效果影响核心检索功能。
