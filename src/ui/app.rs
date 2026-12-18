//! 应用根视图：全局状态、侧栏导航、检索/历史/设置的数据操作与事件处理。

use std::path::PathBuf;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use futures::StreamExt;
use futures::channel::mpsc::unbounded;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Placement, TitleBar, WindowExt as _,
    button::{Button, ButtonVariant, ButtonVariants as _},
    h_flex,
    input::{InputEvent, InputState, TextareaState},
    notification::Notification,
    table::{TableEvent, TableState},
    theme::ThemeMode,
    v_flex,
};
use gpui_kit::*;

use crate::core::constants::{
    DEFAULT_NOTICE_TYPE, DEFAULT_PAGE, MAX_PAGE_SIZE, MAX_RETRY, NOTICE_LIST_LIMIT, TASK_LIST_LIMIT,
    default_end_date, default_start_date,
};
use crate::core::keywords::parse_search_conditions;
use crate::core::record::{NoticeRecord, STATUS_RUNNING, TaskRecord};
use crate::error::AppError;
use crate::platform::{self, MaterialMode};
use crate::services::search::{SearchEvent, SearchRequest, run_search};
use crate::storage::config::{Settings, save_settings as persist_settings};
use crate::storage::db::{Database, NewTask, now_str};
use crate::storage::exporter::{default_filename, export_records_csv};
use crate::storage::paths::AppPaths;

use super::tables::{
    NOTICE_COLUMN_COUNT, NOTICE_KEYS, NoticeTableDelegate, TaskTableDelegate,
    default_notice_column_visibility,
};
use super::widgets::{body_container_background, page_background, sidebar_background};

pub(super) const APP_TITLE: &str = "福建省政府采购网招投标公告采集器";

/// 自绘标题栏高度（略高于组件默认的 34px）。
pub(super) const TITLEBAR_HEIGHT: Pixels = px(42.);

/// 侧边栏宽度。
const SIDEBAR_WIDTH: Pixels = px(48.);
/// 侧边栏导航按钮的边长。
const SIDEBAR_BUTTON_SIZE: Pixels = px(32.);
/// 侧边栏图标大小。
const SIDEBAR_ICON_SIZE: Pixels = px(16.);
/// 侧边栏上内边距与按钮间距，用于同步选中底块的位置。
const SIDEBAR_PADDING_TOP: Pixels = px(12.);
const SIDEBAR_GAP: Pixels = px(8.);
/// 页面入场时长与侧边导航方向上的位移。
const PAGE_ENTER_DURATION: Duration = Duration::from_millis(250);
const PAGE_ENTER_OFFSET: Pixels = px(24.);
const PAGE_MOTION: usize = 1;

/// 关键词输入框：未聚焦时保持的行数、聚焦时至少展开的行数、随内容增长的最大行数。
const KEYWORD_INPUT_IDLE_ROWS: usize = 1;
const KEYWORD_INPUT_FOCUS_ROWS: usize = 3;
const KEYWORD_INPUT_MAX_ROWS: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Search,
    History,
    Settings,
}

impl Page {
    fn index(self) -> usize {
        match self {
            Page::Search => 0,
            Page::History => 1,
            Page::Settings => 2,
        }
    }

    fn direction_to(self, next: Self) -> f32 {
        (next.index() as f32 - self.index() as f32).signum()
    }

    fn sidebar_top(self) -> Pixels {
        SIDEBAR_PADDING_TOP
            + (SIDEBAR_BUTTON_SIZE + SIDEBAR_GAP) * self.index() as f32
    }
}

struct PageRegion {
    app: WeakEntity<AppView>,
    _subscription: Subscription,
}

impl Render for PageRegion {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.app
            .update(cx, |app, cx| app.render_page_region(window, cx))
            .unwrap_or_else(|_| div().size_full().into_any_element())
    }
}

struct Shifted {
    child: AnyElement,
    offset: Point<Pixels>,
    viewport: Rc<Cell<Bounds<Pixels>>>,
}

impl Element for Shifted {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.viewport.set(window.content_mask().bounds);
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.offset == Point::default() {
            self.child.paint(window, cx);
        } else {
            let viewport = self.viewport.get();
            window.report_moving_region(PAGE_MOTION, viewport, self.offset);
            window.with_visual_clip(viewport, |window| {
                window.with_visual_transform(self.offset, 1., |window| {
                    self.child.paint(window, cx)
                })
            });
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct SearchFormValues {
    keywords: Vec<String>,
    purchaser: String,
    start_date: String,
    end_date: String,
    start_dt: String,
    end_dt: String,
    purchase_nature: String,
    page_size: i64,
    notice_type: String,
}

enum FormError {
    EmptyCondition,
    DateMissing,
    DateRange,
}

impl FormError {
    fn parts(&self) -> (&'static str, String) {
        match self {
            FormError::EmptyCondition => (
                "请填写检索条件",
                "在关键词框内填写标题关键词，或单独填写「采购单位：名称」".to_string(),
            ),
            FormError::DateMissing => (
                "日期未设置",
                "请填写有效的起止日期（YYYY-MM-DD）".to_string(),
            ),
            FormError::DateRange => ("时间范围有误", "开始日期不能晚于结束日期".to_string()),
        }
    }
}

pub struct AppView {
    pub(super) paths: AppPaths,
    pub(super) db: Database,
    pub(super) settings: Settings,
    pub(super) page: Page,
    page_region: Option<Entity<PageRegion>>,
    page_switched: Instant,
    page_direction: f32,
    page_enter_pending: bool,
    page_unseen: Rc<Cell<bool>>,
    pub(super) material: MaterialMode,
    pub(super) theme_mode: ThemeMode,

    // 检索表单
    pub(super) keywords: Entity<TextareaState>,
    pub(super) start_date: Entity<InputState>,
    pub(super) end_date: Entity<InputState>,
    pub(super) purchase_nature: String,
    pub(super) notice_type: String,
    /// 公告结果表各列是否显示：由检索页“选择列”弹层切换。
    pub(super) notice_column_visibility: [bool; NOTICE_COLUMN_COUNT],
    /// 检索条件卡片是否收起：收起后隐藏表单行，把纵向空间让给结果表格。
    pub(super) search_criteria_collapsed: bool,

    // 检索运行状态
    pub(super) running: bool,
    pub(super) current_task_id: Option<i64>,
    /// 最近一次任务对应的页码与总页数（底部页码选择器使用）。
    pub(super) current_page: i64,
    pub(super) total_pages: i64,
    pub(super) last_search_values: Option<SearchFormValues>,
    /// 从历史任务回填后，下一次检索默认使用的页码。
    pending_page: i64,
    pub(super) progress_done: usize,
    pub(super) progress_total: usize,
    pub(super) status_text: String,
    pub(super) cancel_flag: Option<Arc<AtomicBool>>,
    pub(super) search_handle: Option<JoinHandle<()>>,

    // 表格与历史
    pub(super) notices_table: Entity<TableState<NoticeTableDelegate>>,
    pub(super) tasks_table: Entity<TableState<TaskTableDelegate>>,
    pub(super) history_detail_table: Entity<TableState<NoticeTableDelegate>>,
    pub(super) selected_history_task: Option<i64>,

    // 设置表单
    pub(super) settings_retry: Entity<InputState>,
    pub(super) settings_page_size: Entity<InputState>,
    pub(super) settings_export_dir: Entity<InputState>,
    pub(super) settings_effect: bool,
    pub(super) settings_theme_choice: String,

    _subscriptions: Vec<Subscription>,
}

impl AppView {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        paths: AppPaths,
        db: Database,
        settings: Settings,
    ) -> Self {
        // 启动即应用已保存主题（修复原实现启动不应用主题的问题）。
        let theme_mode = resolve_theme_mode(settings.normalized_theme(), window.appearance());
        super::theme::init_theme(theme_mode, cx);
        let material =
            platform::apply_window_material(window, settings.window_effect, theme_mode.is_dark());

        let keywords = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(KEYWORD_INPUT_IDLE_ROWS, KEYWORD_INPUT_MAX_ROWS)
                .placeholder("输入标题关键词，或单独一行「采购单位：名称」")
        });
        let start_date = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("YYYY-MM-DD")
                .default_value(default_start_date())
        });
        let end_date = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("YYYY-MM-DD")
                .default_value(default_end_date())
        });
        let page_size = settings.page_size.clamp(1, MAX_PAGE_SIZE);
        let settings_retry = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("1–20")
                .default_value(settings.retry.to_string())
        });
        let settings_page_size = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(format!("1–{MAX_PAGE_SIZE}"))
                .default_value(page_size.to_string())
        });
        let settings_export_dir =
            cx.new(|cx| InputState::new(window, cx).default_value(settings.export_dir.clone()));
        let settings_effect = settings.window_effect;
        let settings_theme_choice = settings.normalized_theme().to_string();

        let notices_table = cx.new(|cx| {
            TableState::new(NoticeTableDelegate::new(), window, cx)
                .sortable(true)
                .row_selectable(true)
                .cell_selectable(true)
                // 隐藏左侧行选择表头列：单元格选择保留，再次点击已选单元格可升级为整行选择。
                .row_header(false)
        });
        let tasks_table = cx.new(|cx| {
            TableState::new(TaskTableDelegate::new(), window, cx)
                .sortable(true)
                .row_selectable(true)
        });
        let history_detail_table = cx.new(|cx| {
            TableState::new(NoticeTableDelegate::new(), window, cx)
                .sortable(true)
                .row_selectable(true)
        });
        let notice_column_visibility = default_notice_column_visibility();
        for table in [&notices_table, &history_detail_table] {
            table.update(cx, |state, _| {
                state
                    .delegate_mut()
                    .set_visible_columns(notice_column_visibility);
            });
        }

        let mut subscriptions: Vec<Subscription> = Vec::new();

        // 关键词输入：未聚焦时保持紧凑，聚焦时展开，随内容增长，同时刷新提示。
        subscriptions.push(cx.subscribe_in(
            &keywords,
            window,
            |_this, state, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::Focus => {
                    state.update(cx, |state, cx| {
                        state.set_auto_grow(KEYWORD_INPUT_FOCUS_ROWS, KEYWORD_INPUT_MAX_ROWS, cx);
                    });
                    cx.notify();
                }
                InputEvent::Blur => {
                    state.update(cx, |state, cx| {
                        state.set_auto_grow(KEYWORD_INPUT_IDLE_ROWS, KEYWORD_INPUT_MAX_ROWS, cx);
                    });
                    cx.notify();
                }
                _ => {}
            },
        ));

        // 历史任务选择。
        subscriptions.push(cx.subscribe_in(
            &tasks_table,
            window,
            |this, _table, event: &TableEvent, window, cx| match event {
                TableEvent::SelectRow(row) => this.select_history_task(*row, window, cx),
                _ => {}
            },
        ));

        // 检索结果表双击打开公告链接。
        subscriptions.push(cx.subscribe_in(
            &notices_table,
            window,
            |this, table, event: &TableEvent, window, cx| match event {
                TableEvent::DoubleClickedRow(row) | TableEvent::DoubleClickedCell(row, _) => {
                    let record = table.read(cx).delegate().record_at(*row).cloned();
                    if let Some(record) = record {
                        this.open_notice_url(&record.url, window, cx);
                    }
                }
                _ => {}
            },
        ));

        // 跟随系统主题（auto 模式）。
        subscriptions.push(cx.observe_window_appearance(window, |this, window, cx| {
            if this.settings.normalized_theme() == "auto" {
                this.apply_theme_and_material(window, cx);
            }
        }));

        // 退出时停止后台任务并最多等待 8 秒（对应原 closeEvent 的 wait(8000)）。
        subscriptions.push(cx.on_app_quit(|this, _cx| {
            this.cancel_running_search();
            let handle = this.search_handle.take();
            if let Some(handle) = handle {
                let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
                std::thread::spawn(move || {
                    let _ = handle.join();
                    let _ = done_tx.send(());
                });
                let _ = done_rx.recv_timeout(Duration::from_secs(8));
            }
            async {}
        }));

        let mut view = Self {
            paths,
            db,
            settings,
            page: Page::Search,
            page_region: None,
            page_switched: Instant::now(),
            page_direction: 0.,
            page_enter_pending: false,
            page_unseen: Rc::new(Cell::new(false)),
            material,
            theme_mode,
            keywords,
            start_date,
            end_date,
            purchase_nature: "3".to_string(),
            notice_type: DEFAULT_NOTICE_TYPE.to_string(),
            notice_column_visibility,
            search_criteria_collapsed: false,
            running: false,
            current_task_id: None,
            current_page: 1,
            total_pages: 1,
            last_search_values: None,
            pending_page: DEFAULT_PAGE,
            progress_done: 0,
            progress_total: 0,
            status_text: "未开始".to_string(),
            cancel_flag: None,
            search_handle: None,
            notices_table,
            tasks_table,
            history_detail_table,
            selected_history_task: None,
            settings_retry,
            settings_page_size,
            settings_export_dir,
            settings_effect,
            settings_theme_choice,
            _subscriptions: subscriptions,
        };
        if let Err(error) = view.reload_history(cx) {
            log::error!("启动时加载历史任务失败：{error}");
        }
        view
    }

    // ================= 主题 / 材质 =================

    fn apply_theme_and_material(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mode = resolve_theme_mode(self.settings.normalized_theme(), window.appearance());
        super::theme::init_theme(mode, cx);
        self.theme_mode = mode;
        self.material =
            platform::apply_window_material(window, self.settings.window_effect, mode.is_dark());
        cx.notify();
    }

    // ================= 通知 =================

    fn notify_info(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        title: &str,
        message: impl Into<SharedString>,
    ) {
        window.push_notification(Notification::info(message).title(title.to_string()), cx);
    }

    fn notify_success(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        title: &str,
        message: impl Into<SharedString>,
    ) {
        window.push_notification(Notification::success(message).title(title.to_string()), cx);
    }

    fn notify_warning(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        title: &str,
        message: impl Into<SharedString>,
    ) {
        window.push_notification(Notification::warning(message).title(title.to_string()), cx);
    }

    fn notify_error(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        title: &str,
        message: impl Into<SharedString>,
    ) {
        window.push_notification(Notification::error(message).title(title.to_string()), cx);
    }

    // ================= 页面路由 =================

    pub(super) fn switch_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if page == Page::History {
            if let Err(error) = self.reload_history(cx) {
                log::error!("加载历史任务失败：{error}");
            }
        }
        let previous = self.page;
        if page != previous && !cx.reduce_motion() {
            self.page_direction = previous.direction_to(page);
            self.page_switched = Instant::now();
            self.page_enter_pending = true;
        }
        self.page = page;
        cx.notify();
    }

    // ================= 检索表单 =================

    fn collect_search_form(&self, cx: &App) -> Result<SearchFormValues, FormError> {
        let keyword_text = self.keywords.read(cx).value().to_string();
        let conditions = parse_search_conditions(&keyword_text);
        let keywords = conditions.keywords;
        let purchaser = conditions.purchaser;
        if keywords.is_empty() && purchaser.is_empty() {
            return Err(FormError::EmptyCondition);
        }
        let start_raw = self.start_date.read(cx).value().trim().to_string();
        let end_raw = self.end_date.read(cx).value().trim().to_string();
        let start = parse_date_strict(&start_raw).ok_or(FormError::DateMissing)?;
        let end = parse_date_strict(&end_raw).ok_or(FormError::DateMissing)?;
        if start > end {
            return Err(FormError::DateRange);
        }
        let page_size = self.settings.page_size.clamp(1, MAX_PAGE_SIZE);
        let start_date = start.format("%Y-%m-%d").to_string();
        let end_date = end.format("%Y-%m-%d").to_string();
        Ok(SearchFormValues {
            keywords,
            purchaser,
            start_dt: format!("{start_date} 00:00:00"),
            end_dt: format!("{end_date} 23:59:59"),
            start_date,
            end_date,
            purchase_nature: self.purchase_nature.clone(),
            page_size,
            notice_type: self.notice_type.clone(),
        })
    }

    pub(super) fn start_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.running {
            return;
        }
        let values = match self.collect_search_form(cx) {
            Ok(values) => values,
            Err(error) => {
                let (title, message) = error.parts();
                self.notify_warning(window, cx, title, message);
                return;
            }
        };
        let page = self.pending_page.max(1);
        self.begin_search(values, page, window, cx);
    }

    /// 底部页码选择器：沿用最近一次检索条件，仅切换站点页码重新抓取。
    pub(super) fn go_to_page(&mut self, page: i64, window: &mut Window, cx: &mut Context<Self>) {
        if self.running || page < 1 || page > self.total_pages {
            return;
        }
        if page == self.current_page {
            return;
        }
        let Some(values) = self.last_search_values.clone() else {
            return;
        };
        self.begin_search(values, page, window, cx);
    }

    fn begin_search(
        &mut self,
        values: SearchFormValues,
        page: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let new_task = NewTask {
            keywords: values.keywords.join("\n"),
            purchaser: values.purchaser.clone(),
            start_date: values.start_date.clone(),
            end_date: values.end_date.clone(),
            purchase_nature: values.purchase_nature.clone(),
            page_size: values.page_size,
            page,
            notice_type: values.notice_type.clone(),
        };
        let task_id = match self.db.create_task(&new_task) {
            Ok(id) => id,
            Err(error) => {
                self.notify_error(window, cx, "创建任务失败", error.user_message());
                return;
            }
        };

        self.current_task_id = Some(task_id);
        self.current_page = page;
        self.total_pages = self.total_pages.max(page);
        self.last_search_values = Some(values.clone());
        self.pending_page = DEFAULT_PAGE;
        self.running = true;
        self.progress_done = 0;
        self.progress_total = values.keywords.len().max(1);
        self.status_text = format!("任务 #{task_id} 运行中…");
        self.cancel_flag = Some(Arc::new(AtomicBool::new(false)));
        update_notice_table(&self.notices_table, Vec::new(), cx);

        let request = SearchRequest {
            task_id,
            keywords: values.keywords.clone(),
            purchaser: values.purchaser.clone(),
            start: values.start_dt.clone(),
            end: values.end_dt.clone(),
            purchase_nature: values.purchase_nature.clone(),
            page_size: values.page_size,
            page,
            notice_type: values.notice_type.clone(),
            retry: self.settings.retry,
        };
        let cancel = self
            .cancel_flag
            .as_ref()
            .cloned()
            .unwrap_or_else(|| Arc::new(AtomicBool::new(false)));
        let db = self.db.clone();
        let (tx, mut rx) = unbounded::<SearchEvent>();
        log::info!(
            "创建任务 #{task_id}，关键词 {} 个：{:?}，采购单位：{}",
            values.keywords.len(),
            values.keywords,
            if values.purchaser.is_empty() {
                "全部"
            } else {
                values.purchaser.as_str()
            }
        );

        let models_dir = self.paths.models_dir();
        let spawn_result = std::thread::Builder::new()
            .name(format!("search-{task_id}"))
            .spawn(move || {
                run_search(request, db, cancel, tx, models_dir);
            });
        match spawn_result {
            Ok(handle) => self.search_handle = Some(handle),
            Err(error) => {
                self.running = false;
                self.cancel_flag = None;
                self.status_text = format!("任务 #{task_id} 失败");
                let message = format!("无法启动后台检索线程：{error}");
                if let Err(db_error) =
                    self.db
                        .finish_task(task_id, "failed", 0, 0, Some(&message), &now_str())
                {
                    log::error!("记录任务失败状态出错：{db_error}");
                }
                self.notify_error(window, cx, "检索失败", message);
                cx.notify();
                return;
            }
        }

        cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = rx.next().await {
                let terminal = matches!(
                    event,
                    SearchEvent::Finished { .. } | SearchEvent::Failed { .. }
                );
                let _ = cx.update(|window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.handle_search_event(event, window, cx);
                    });
                });
                if terminal {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn handle_search_event(
        &mut self,
        event: SearchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SearchEvent::KeywordProgress { .. } => {
                self.progress_done = (self.progress_done + 1).min(self.progress_total.max(1));
                if let Err(error) = self.refresh_results(cx) {
                    log::error!("刷新检索结果失败：{error}");
                }
                cx.notify();
            }
            SearchEvent::Finished {
                task_id,
                total_found,
                saved_count,
                total_pages,
                stopped,
            } => {
                if Some(task_id) != self.current_task_id {
                    return;
                }
                self.running = false;
                self.cancel_flag = None;
                self.total_pages = total_pages.max(1);
                self.progress_done = self.progress_total;
                if let Err(error) = self.refresh_results(cx) {
                    log::error!("刷新检索结果失败：{error}");
                }
                self.status_text = format!(
                    "任务 #{task_id} 完成：命中 {total_found}，入库 {saved_count} 条{}",
                    if stopped { "（已停止）" } else { "" }
                );
                if let Some(handle) = self.search_handle.take() {
                    let _ = handle.join();
                }
                if stopped {
                    self.notify_warning(
                        window,
                        cx,
                        "已停止",
                        format!("任务 #{task_id} 已停止，入库 {saved_count} 条"),
                    );
                } else {
                    self.notify_success(
                        window,
                        cx,
                        "检索完成",
                        format!("任务 #{task_id}，入库 {saved_count} 条"),
                    );
                }
                cx.notify();
            }
            SearchEvent::Failed { task_id, error } => {
                if Some(task_id) != self.current_task_id {
                    return;
                }
                self.running = false;
                self.cancel_flag = None;
                if let Err(refresh_error) = self.refresh_results(cx) {
                    log::error!("刷新检索结果失败：{refresh_error}");
                }
                self.status_text = format!("任务 #{task_id} 失败");
                if let Some(handle) = self.search_handle.take() {
                    let _ = handle.join();
                }
                self.notify_error(window, cx, "检索失败", error);
                cx.notify();
            }
        }
    }

    fn refresh_results(&mut self, cx: &mut Context<Self>) -> Result<(), AppError> {
        let Some(task_id) = self.current_task_id else {
            return Ok(());
        };
        let records = self.db.list_notices(task_id, NOTICE_LIST_LIMIT)?;
        update_notice_table(&self.notices_table, records, cx);
        Ok(())
    }

    pub(super) fn stop_search(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(flag) = &self.cancel_flag {
            flag.store(true, Ordering::SeqCst);
            log::info!("请求停止任务 #{}", self.current_task_id.unwrap_or(0));
            cx.notify();
        }
    }

    fn cancel_running_search(&mut self) {
        if let Some(flag) = &self.cancel_flag {
            flag.store(true, Ordering::SeqCst);
            log::info!(
                "窗口关闭，请求停止任务 #{}",
                self.current_task_id.unwrap_or(0)
            );
        }
    }

    pub(super) fn export_current_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(task_id) = self.current_task_id else {
            self.notify_info(window, cx, "暂无可导出的数据", "请先执行一次检索");
            return;
        };
        self.export_task_records(task_id, false, window, cx);
    }

    fn export_task_records(
        &self,
        task_id: i64,
        from_history: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let records = match self.db.list_notices(task_id, NOTICE_LIST_LIMIT) {
            Ok(records) => records,
            Err(error) => {
                self.notify_error(window, cx, "导出失败", error.user_message());
                return;
            }
        };
        if records.is_empty() {
            let message = if from_history {
                "该任务没有入库结果"
            } else {
                "当前任务没有入库结果"
            };
            self.notify_warning(window, cx, "暂无可导出的数据", message);
            return;
        }
        let out_path = PathBuf::from(&self.settings.export_dir)
            .join(default_filename(&format!("任务{task_id}")));
        match export_records_csv(&records, &out_path) {
            Ok(path) => {
                self.notify_success(
                    window,
                    cx,
                    "导出成功",
                    format!("{} 条 → {}", records.len(), path.display()),
                );
                if from_history {
                    log::info!(
                        "已导出任务 #{task_id} 的 {} 条记录到 {}",
                        records.len(),
                        path.display()
                    );
                } else {
                    log::info!("已导出 {} 条到 {}", records.len(), path.display());
                }
            }
            Err(error) => self.notify_error(window, cx, "导出失败", error.user_message()),
        }
    }

    fn open_notice_url(&self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        if url.is_empty() {
            return;
        }
        if let Err(error) = platform::open_url(url) {
            self.notify_error(window, cx, "打开链接失败", error.user_message());
        }
    }

    fn selected_notice_text(&self, cx: &App) -> Option<String> {
        let table = self.notices_table.read(cx);
        let selected_cell = table.selected_cell();
        let selected_row = table.selected_row();
        if let Some((row, col)) = selected_cell {
            let key = table.delegate().column_key(col);
            table.delegate().record_at(row).map(|record| {
                if key == Some("url") && !record.url.is_empty() {
                    "打开公告 ↗".to_string()
                } else {
                    record.field(key.unwrap_or("")).to_string()
                }
            })
        } else if let Some(row) = selected_row {
            table.delegate().record_at(row).map(|record| {
                NOTICE_KEYS
                    .iter()
                    .enumerate()
                    .map(|(col, _)| {
                        if col == 9 && !record.url.is_empty() {
                            "打开公告 ↗".to_string()
                        } else {
                            record.field(NOTICE_KEYS[col]).to_string()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\t")
            })
        } else {
            None
        }
    }

    fn form_has_focus(&self, window: &Window, cx: &App) -> bool {
        let Some(focused) = window.focused(cx) else {
            return false;
        };
        [
            self.keywords.read(cx).focus_handle(cx),
            self.start_date.read(cx).focus_handle(cx),
            self.end_date.read(cx).focus_handle(cx),
            self.settings_retry.read(cx).focus_handle(cx),
            self.settings_page_size.read(cx).focus_handle(cx),
            self.settings_export_dir.read(cx).focus_handle(cx),
        ]
        .iter()
        .any(|handle| *handle == focused)
    }

    // ================= 历史记录 =================

    pub(super) fn reload_history(&mut self, cx: &mut Context<Self>) -> Result<(), AppError> {
        let tasks = self.db.list_tasks(TASK_LIST_LIMIT)?;
        self.tasks_table.update(cx, |state, cx| {
            state.delegate_mut().set_tasks(tasks);
            state.clear_selection(cx);
            state.refresh(cx);
        });
        self.selected_history_task = None;
        update_notice_table(&self.history_detail_table, Vec::new(), cx);
        Ok(())
    }

    fn select_history_task(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let task = self.tasks_table.read(cx).delegate().task_at(row).cloned();
        let Some(task) = task else {
            self.selected_history_task = None;
            update_notice_table(&self.history_detail_table, Vec::new(), cx);
            return;
        };
        self.selected_history_task = Some(task.id);
        match self.db.list_notices(task.id, NOTICE_LIST_LIMIT) {
            Ok(records) => update_notice_table(&self.history_detail_table, records, cx),
            Err(error) => {
                update_notice_table(&self.history_detail_table, Vec::new(), cx);
                log::error!("加载任务 #{} 的公告明细失败：{error}", task.id);
                self.notify_error(window, cx, "加载公告明细失败", error.user_message());
            }
        }
        cx.notify();
    }

    fn selected_history_task_record(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TaskRecord> {
        let Some(task_id) = self.selected_history_task else {
            self.notify_info(window, cx, "请先选择任务", "在列表中选择一个历史任务");
            return None;
        };
        match self.db.get_task(task_id) {
            Ok(Some(task)) => Some(task),
            Ok(None) => {
                self.notify_info(window, cx, "请先选择任务", "所选任务已不存在，请刷新列表");
                None
            }
            Err(error) => {
                self.notify_error(window, cx, "读取任务失败", error.user_message());
                None
            }
        }
    }

    pub(super) fn rerun_selected_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(task) = self.selected_history_task_record(window, cx) else {
            return;
        };
        self.load_task_params(&task, window, cx);
        self.switch_page(Page::Search, cx);
    }

    fn load_task_params(&mut self, task: &TaskRecord, window: &mut Window, cx: &mut Context<Self>) {
        // 采购单位通过关键词框内的「采购单位：名称」指令保留，回填时补回同一行。
        let mut keyword_text = task.keywords.trim_end().to_string();
        let purchaser = task.purchaser.trim();
        if !purchaser.is_empty() {
            if !keyword_text.is_empty() {
                keyword_text.push('\n');
            }
            keyword_text.push_str("采购单位：");
            keyword_text.push_str(purchaser);
        }
        self.keywords.update(cx, |state, cx| {
            state.set_value(keyword_text, window, cx);
        });
        if !task.start_date.is_empty() {
            self.start_date.update(cx, |state, cx| {
                state.set_value(task.start_date.clone(), window, cx);
            });
        }
        if !task.end_date.is_empty() {
            self.end_date.update(cx, |state, cx| {
                state.set_value(task.end_date.clone(), window, cx);
            });
        }
        if matches!(task.purchase_nature.as_str(), "1" | "2" | "3") {
            self.purchase_nature = task.purchase_nature.clone();
        }
        self.pending_page = task.page.max(1);
        self.last_search_values = None;
        self.notice_type = if task.notice_type.trim().is_empty() {
            DEFAULT_NOTICE_TYPE.to_string()
        } else {
            task.notice_type.clone()
        };
        log::info!("已从历史任务 #{} 回填检索条件", task.id);
    }

    pub(super) fn export_selected_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(task) = self.selected_history_task_record(window, cx) else {
            return;
        };
        self.export_task_records(task.id, true, window, cx);
    }

    pub(super) fn confirm_delete_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(task) = self.selected_history_task_record(window, cx) else {
            return;
        };
        if task.status == STATUS_RUNNING {
            self.notify_warning(window, cx, "无法删除", "该任务正在运行中");
            return;
        }
        let task_id = task.id;
        let saved_count = task.saved_count;
        let view = cx.entity();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let view = view.clone();
            alert
                .title("删除任务")
                .description(format!(
                    "确定删除任务 #{task_id} 及其 {saved_count} 条结果吗？此操作不可恢复。"
                ))
                .confirm()
                .ok_text("删除")
                .ok_variant(ButtonVariant::Danger)
                .cancel_text("取消")
                .on_ok(move |_, window, cx| {
                    view.update(cx, |this, cx| {
                        this.delete_task_now(task_id, window, cx);
                    });
                    true
                })
        });
    }

    fn delete_task_now(&mut self, task_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        match self.db.delete_task(task_id) {
            Ok(()) => {
                log::info!("已删除任务 #{task_id}");
                if let Err(error) = self.reload_history(cx) {
                    log::error!("刷新历史任务失败：{error}");
                    self.notify_error(window, cx, "删除后刷新失败", error.user_message());
                    return;
                }
                self.notify_success(window, cx, "已删除", format!("任务 #{task_id} 已删除"));
            }
            Err(error) => self.notify_error(window, cx, "删除失败", error.user_message()),
        }
        cx.notify();
    }

    pub(super) fn refresh_history_button(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.reload_history(cx) {
            Ok(()) => cx.notify(),
            Err(error) => {
                log::error!("刷新历史任务失败：{error}");
                self.notify_error(window, cx, "刷新失败", error.user_message());
            }
        }
    }

    // ================= 设置 =================

    pub(super) fn save_settings_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let retry_text = self.settings_retry.read(cx).value().trim().to_string();
        let retry = match retry_text.parse::<u32>() {
            Ok(value) if (1..=MAX_RETRY).contains(&value) => value,
            _ => {
                self.notify_error(
                    window,
                    cx,
                    "设置无效",
                    format!("验证码重试次数需为 1–{MAX_RETRY} 的整数"),
                );
                return;
            }
        };
        let page_size_text = self.settings_page_size.read(cx).value().trim().to_string();
        let page_size = match page_size_text.parse::<i64>() {
            Ok(value) if (1..=MAX_PAGE_SIZE).contains(&value) => value,
            _ => {
                self.notify_error(
                    window,
                    cx,
                    "设置无效",
                    format!("每页条数需为 1–{MAX_PAGE_SIZE} 的整数"),
                );
                return;
            }
        };
        let export_dir_raw = self.settings_export_dir.read(cx).value().to_string();
        let export_dir_trimmed = export_dir_raw.trim();
        let export_dir = if export_dir_trimmed.is_empty() {
            self.paths.default_export_dir_string()
        } else {
            export_dir_trimmed.to_string()
        };
        let updated = Settings {
            retry,
            page_size,
            export_dir,
            window_effect: self.settings_effect,
            theme: self.settings_theme_choice.clone(),
        };
        if let Err(error) = persist_settings(&self.paths.config_path(), &updated) {
            self.notify_error(window, cx, "保存失败", error.user_message());
            return;
        }
        self.settings = updated;
        self.apply_theme_and_material(window, cx);
        self.notify_success(window, cx, "设置已保存", "下次检索将使用新配置");
        log::info!(
            "设置已保存：theme={}, effect={}, page_size={}",
            self.settings.theme,
            self.settings.window_effect,
            self.settings.page_size
        );
    }

    /// 切换公告结果表的列显示状态。
    pub(super) fn set_notice_column_visible(
        &mut self,
        col_ix: usize,
        visible: bool,
        cx: &mut Context<Self>,
    ) {
        if col_ix >= NOTICE_COLUMN_COUNT {
            return;
        }
        self.notice_column_visibility[col_ix] = visible;
        let visibility = self.notice_column_visibility;
        for table in [&self.notices_table, &self.history_detail_table] {
            table.update(cx, |state, cx| {
                state.delegate_mut().set_visible_columns(visibility);
                state.clear_selection(cx);
                state.refresh(cx);
            });
        }
        cx.notify();
    }

    pub(super) fn browse_export_dir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("选择默认导出目录".into()),
        });
        let view = cx.entity();
        cx.spawn_in(window, async move |_, window_cx| {
            let Ok(Ok(Some(paths))) = prompt.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = window_cx.update(|window, cx| {
                view.update(cx, |this, cx| {
                    this.settings_export_dir.update(cx, |state, cx| {
                        state.set_value(path.display().to_string(), window, cx);
                    });
                    cx.notify();
                });
            });
        })
        .detach();
    }

    pub(super) fn open_data_dir(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(error) = platform::open_dir(&self.paths.data_dir()) {
            self.notify_error(window, cx, "打开目录失败", error.user_message());
        }
    }

    pub(super) fn open_log_dir(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(error) = platform::open_dir(&self.paths.log_dir()) {
            self.notify_error(window, cx, "打开目录失败", error.user_message());
        }
    }
}

fn update_notice_table(
    table: &Entity<TableState<NoticeTableDelegate>>,
    records: Vec<NoticeRecord>,
    cx: &mut App,
) {
    table.update(cx, |state, cx| {
        state.delegate_mut().set_records(records);
        state.clear_selection(cx);
        state.refresh(cx);
    });
}

fn resolve_theme_mode(choice: &str, appearance: WindowAppearance) -> ThemeMode {
    match choice {
        "light" => ThemeMode::Light,
        "dark" => ThemeMode::Dark,
        _ => ThemeMode::from(appearance),
    }
}

fn ease_page_enter(t: f32) -> f32 {
    gpui_kit::base::animation::cubic_bezier(0.33, 1., 0.68, 1.)(t)
}

fn parse_date_strict(text: &str) -> Option<NaiveDate> {
    let date = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
    if date.format("%Y-%m-%d").to_string() == text {
        Some(date)
    } else {
        None
    }
}

/// 当前窗口真正可见的逻辑客户区大小：取 GPUI 逻辑视口与 Win32 物理客户区/缩放比的最小值。
pub(super) fn effective_viewport(window: &Window) -> (f32, f32) {
    let vp = window.viewport_size();
    let mut width = vp.width.as_f32().max(1.0);
    let mut height = vp.height.as_f32().max(1.0);
    if let Some((client_w, client_h)) = platform::logical_client_size(window) {
        width = width.min(client_w).max(1.0);
        height = height.min(client_h).max(1.0);
    }
    (width, height)
}

/// 标题栏下方可供页面使用的逻辑客户区尺寸。
pub(super) fn page_viewport(window: &Window) -> (f32, f32) {
    let (width, height) = effective_viewport(window);
    (width, (height - TITLEBAR_HEIGHT.as_f32()).max(1.0))
}

impl AppView {
    fn render_page_region(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match self.page {
            Page::Search => self.render_search_page(window, cx).into_any_element(),
            Page::History => self.render_history_page(window, cx).into_any_element(),
            Page::Settings => self.render_settings_page(window, cx).into_any_element(),
        }
    }

    fn enter_page(
        &self,
        content: AnyElement,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let entering = self.page_entering(cx);
        let offset = if entering {
            let progress = ease_page_enter(
                (self.page_switched.elapsed().as_secs_f32()
                    / PAGE_ENTER_DURATION.as_secs_f32())
                .min(1.),
            );
            let shift = (1. - progress) * self.page_direction;
            window.pixel_snap_point(point(px(0.), shift * PAGE_ENTER_OFFSET))
        } else {
            Point::default()
        };
        if entering {
            window.request_animation_frame();
        }

        let viewport = Rc::new(Cell::new(Bounds::default()));
        let mut page = div()
            .relative()
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .child(Shifted {
                child: content,
                offset,
                viewport,
            });
        if entering {
            let unseen = self.page_unseen.clone();
            page = page.child(
                canvas(
                    move |_, window, _| {
                        if window.is_layout_only() {
                            unseen.set(true);
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_0(),
            );
        }
        page.into_any_element()
    }

    fn hold_entrance(&self, window: &mut Window, cx: &mut Context<Self>) {
        cx.on_next_frame(window, |this, window, cx| {
            this.page_switched = Instant::now();
            if this.page_unseen.replace(false) {
                this.hold_entrance(window, cx);
            }
        });
    }

    fn page_entering(&self, cx: &App) -> bool {
        !cx.reduce_motion()
            && self.page_direction != 0.
            && self.page_switched.elapsed() < PAGE_ENTER_DURATION
    }

    /// 侧边栏图标按钮。
    fn sidebar_nav_button(
        &self,
        id: &'static str,
        icon: IconName,
        label: &'static str,
        page: Page,
        cx: &mut Context<Self>,
    ) -> Button {
        let active = self.page == page;
        let primary = cx.theme().primary;
        let foreground = cx.theme().foreground;
        let radius = cx.theme().radius_lg;
        let button = Button::new(id)
            .ghost()
            .size(SIDEBAR_BUTTON_SIZE)
            .rounded(radius)
            .child(Icon::new(icon).size(SIDEBAR_ICON_SIZE))
            .tooltip(label)
            .tooltip_placement(Placement::Right)
            .accessibility_label(label)
            .on_click(cx.listener(move |this, _, _, cx| this.switch_page(page, cx)));
        if active {
            button.text_color(primary)
        } else {
            button.text_color(foreground.opacity(0.78))
        }
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page_bg = page_background(self.material, cx);
        let side_bg = sidebar_background(self.material, cx);
        if self.page_enter_pending {
            self.page_switched = Instant::now();
            self.page_enter_pending = false;
            self.hold_entrance(window, cx);
        }
        let page_region = if let Some(page_region) = &self.page_region {
            page_region.clone()
        } else {
            let app = cx.entity();
            let page_region = cx.new(|cx| {
                let subscription = cx.observe(&app, |_, _, cx| cx.notify());
                PageRegion {
                    app: app.downgrade(),
                    _subscription: subscription,
                }
            });
            self.page_region = Some(page_region.clone());
            page_region
        };
        let page = page_region
            .cached(gpui_kit::StyleRefinement::default().size_full())
            .into_any_element();
        let page = self.enter_page(page, window, cx);
        let nav_indicator_top = gpui_kit::base::motion::transition(
            "page-navigation-indicator",
            self.page.sidebar_top(),
            gpui_kit::base::motion::Transition::new(PAGE_ENTER_DURATION)
                .ease(gpui_kit::base::animation::cubic_bezier(
                    0.33, 0., 0.1, 1.,
                )),
            window,
            cx,
        );
        let (viewport_width, viewport_height) = effective_viewport(window);
        let sidebar = v_flex()
            .id("app-sidebar")
            .relative()
            .w(SIDEBAR_WIDTH)
            .h_full()
            .flex_none()
            .flex_col()
            .items_center()
            .pt(SIDEBAR_PADDING_TOP)
            .gap(SIDEBAR_GAP)
            .bg(side_bg)
            .child(
                div()
                    .absolute()
                    .left(px(8.))
                    .top(nav_indicator_top)
                    .w(SIDEBAR_BUTTON_SIZE)
                    .h(SIDEBAR_BUTTON_SIZE)
                    .rounded(cx.theme().radius_lg)
                    .bg(cx.theme().primary.opacity(0.16)),
            )
            .child(self.sidebar_nav_button(
                "nav-search",
                IconName::Search,
                "检索",
                Page::Search,
                cx,
            ))
            .child(self.sidebar_nav_button(
                "nav-history",
                IconName::RotateCcw,
                "历史记录",
                Page::History,
                cx,
            ))
            .child(self.sidebar_nav_button(
                "nav-settings",
                IconName::Settings,
                "设置",
                Page::Settings,
                cx,
            ));

        // 标题栏与侧边栏使用同一背景色，形成连续的导航区配色；
        // Mica 下 sidebar 为半透明色，仍能透出底层 DWM 材质。
        let titlebar = TitleBar::new()
            .h(TITLEBAR_HEIGHT)
            .bg(side_bg)
            .border_color(gpui_kit::transparent_black())
            .child(
                h_flex()
                    .h_full()
                    .items_center()
                    .gap_2()
                    .pl_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size_7()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().primary)
                            .text_color(cx.theme().primary_foreground)
                            .child(Icon::new(IconName::FileSearch)),
                    )
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(APP_TITLE),
                    ),
            );

        let root = v_flex()
            .w(px(viewport_width))
            .h(px(viewport_height))
            .bg(page_bg)
            .text_color(cx.theme().foreground)
            .child(titlebar)
            .child(
                h_flex()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(sidebar)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .rounded(cx.theme().radius_lg)
                            .bg(body_container_background(self.material, cx))
                            .overflow_hidden()
                            .child(page),
                    ),
            );

        if self.page == Page::Search {
            // 对应原检索页的 Ctrl+C 复制选中表格内容；输入框聚焦时让输入框自行处理复制。
            root.id("app-root")
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    let keystroke = &event.keystroke;
                    if keystroke.modifiers.control
                        && !keystroke.modifiers.alt
                        && keystroke.key.eq_ignore_ascii_case("c")
                        && !this.form_has_focus(window, cx)
                    {
                        if let Some(text) = this.selected_notice_text(cx) {
                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                            log::info!("已复制所选内容到剪贴板");
                            cx.stop_propagation();
                        }
                    }
                }))
                .into_any_element()
        } else {
            root.into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Page, SIDEBAR_BUTTON_SIZE, SIDEBAR_GAP, SIDEBAR_PADDING_TOP};

    #[test]
    fn page_enter_follows_sidebar_order() {
        assert_eq!(Page::Search.direction_to(Page::History), 1.0);
        assert_eq!(Page::History.direction_to(Page::Settings), 1.0);
        assert_eq!(Page::Settings.direction_to(Page::Search), -1.0);
    }

    #[test]
    fn sidebar_indicator_matches_button_stride() {
        let stride = SIDEBAR_BUTTON_SIZE + SIDEBAR_GAP;
        assert_eq!(Page::Search.sidebar_top(), SIDEBAR_PADDING_TOP);
        assert_eq!(Page::History.sidebar_top(), SIDEBAR_PADDING_TOP + stride);
        assert_eq!(
            Page::Settings.sidebar_top(),
            SIDEBAR_PADDING_TOP + stride * 2.
        );
    }
}
