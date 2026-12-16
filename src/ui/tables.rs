//! GPUI Kit DataTable 委托：公告结果表与历史任务表。

use std::cmp::Ordering;

use gpui_kit::component::{
    ActiveTheme as _,
    table::{Column, ColumnSort, TableDelegate, TableState},
};
use gpui_kit::*;

use crate::core::record::{NoticeRecord, TaskRecord, status_text};

pub const NOTICE_HEADERS: [&str; 10] = [
    "发布时间",
    "区划",
    "采购单位",
    "公告标题",
    "代理机构",
    "项目编号",
    "预算(元)",
    "中标金额",
    "关键词",
    "链接",
];
pub const NOTICE_KEYS: [&str; 10] = [
    "notice_time",
    "region",
    "purchaser",
    "title",
    "agency",
    "open_tender_code",
    "budget",
    "successful_money",
    "keyword",
    "url",
];
pub const NOTICE_WIDTHS: [f32; 10] = [170., 80., 170., 340., 200., 190., 110., 130., 100., 110.];
pub const NOTICE_COLUMN_COUNT: usize = NOTICE_KEYS.len();

/// 公告结果表默认列可见性：代理机构、项目编号、关键词默认隐藏。
pub fn default_notice_column_visibility() -> [bool; NOTICE_COLUMN_COUNT] {
    let mut visible = [true; NOTICE_COLUMN_COUNT];
    visible[4] = false; // 代理机构
    visible[5] = false; // 项目编号
    visible[8] = false; // 关键词
    visible
}

pub const TASK_HEADERS: [&str; 8] = [
    "ID",
    "创建时间",
    "状态",
    "采购单位",
    "关键词",
    "命中",
    "入库",
    "错误",
];
pub const TASK_WIDTHS: [f32; 8] = [70., 190., 80., 190., 300., 70., 70., 200.];

fn numeric_sort_key(value: &str) -> f64 {
    // 只保留数字、小数点和负号，解析失败按 -1.0。
    let filtered: String = value
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    filtered.parse::<f64>().unwrap_or(-1.0)
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max).collect();
        out.push('…');
        out
    }
}

// ===================== 公告结果表 =====================

#[derive(Clone)]
pub struct NoticeTableDelegate {
    base: Vec<NoticeRecord>,
    view: Vec<NoticeRecord>,
    sort: Option<(usize, ColumnSort)>,
    visible: [bool; NOTICE_COLUMN_COUNT],
}

impl Default for NoticeTableDelegate {
    fn default() -> Self {
        Self {
            base: Vec::new(),
            view: Vec::new(),
            sort: None,
            visible: default_notice_column_visibility(),
        }
    }
}

impl NoticeTableDelegate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_records(&mut self, records: Vec<NoticeRecord>) {
        self.base = records;
        self.apply_sort();
    }

    pub fn set_visible_columns(&mut self, visible: [bool; NOTICE_COLUMN_COUNT]) {
        self.visible = visible;
    }

    /// 可见列序号（表格列）到真实列序号的映射。
    fn real_column(&self, col_ix: usize) -> Option<usize> {
        self.visible
            .iter()
            .enumerate()
            .filter(|(_, visible)| **visible)
            .nth(col_ix)
            .map(|(index, _)| index)
    }

    /// 可见列序号对应的字段名，用于复制单元格内容。
    pub fn column_key(&self, col_ix: usize) -> Option<&'static str> {
        self.real_column(col_ix).map(|index| NOTICE_KEYS[index])
    }

    pub fn record_at(&self, row: usize) -> Option<&NoticeRecord> {
        self.view.get(row)
    }

    fn apply_sort(&mut self) {
        self.view = self.base.clone();
        let Some((col_ix, sort)) = self.sort else {
            return;
        };
        if col_ix >= NOTICE_KEYS.len() || matches!(sort, ColumnSort::Default) {
            return;
        }
        let key = NOTICE_KEYS[col_ix];
        let numeric = key == "budget" || key == "successful_money";
        let compare = |a: &NoticeRecord, b: &NoticeRecord| -> Ordering {
            if numeric {
                numeric_sort_key(a.field(key))
                    .partial_cmp(&numeric_sort_key(b.field(key)))
                    .unwrap_or(Ordering::Equal)
            } else {
                a.field(key).cmp(b.field(key))
            }
        };
        match sort {
            ColumnSort::Ascending => self.view.sort_by(compare),
            ColumnSort::Descending => self.view.sort_by(|a, b| compare(b, a)),
            ColumnSort::Default => {}
        }
    }

    fn display_cell(&self, record: &NoticeRecord, col_ix: usize) -> String {
        if col_ix == 9 {
            if record.url.is_empty() {
                String::new()
            } else {
                "打开公告 ↗".to_string()
            }
        } else {
            record.field(NOTICE_KEYS[col_ix]).to_string()
        }
    }
}

impl TableDelegate for NoticeTableDelegate {
    fn columns_count(&self, _: &App) -> usize {
        self.visible.iter().filter(|visible| **visible).count()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.view.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        let real_col = self.real_column(col_ix).unwrap_or(col_ix);
        let mut column = Column::new(NOTICE_KEYS[real_col], NOTICE_HEADERS[real_col])
            .width(px(NOTICE_WIDTHS[real_col]))
            .sort(
                self.sort
                    .filter(|(sorted_col, _)| *sorted_col == real_col)
                    .map(|(_, sort)| sort)
                    .unwrap_or(ColumnSort::Default),
            );
        // 发布时间等文本列靠左，避免首列左侧出现空白；编号与金额列保持居中。
        if matches!(real_col, 5 | 6 | 7) {
            column = column.text_center();
        }
        column
    }

    fn perform_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        let real_col = self.real_column(col_ix).unwrap_or(col_ix);
        self.sort = if matches!(sort, ColumnSort::Default) {
            None
        } else {
            Some((real_col, sort))
        };
        self.apply_sort();
        cx.notify();
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(record) = self.view.get(row_ix).cloned() else {
            return div().into_any_element();
        };
        let real_col = self.real_column(col_ix).unwrap_or(col_ix);
        let text = self.display_cell(&record, real_col);
        if real_col == 9 && !text.is_empty() {
            div()
                .w_full()
                .min_w_0()
                .truncate()
                .text_color(cx.theme().link)
                .child(text)
                .into_any_element()
        } else {
            div()
                .w_full()
                .min_w_0()
                .truncate()
                .child(text)
                .into_any_element()
        }
    }

    fn cell_label(&self, row_ix: usize, col_ix: usize, _: &App) -> Option<SharedString> {
        let record = self.view.get(row_ix)?;
        let real_col = self.real_column(col_ix)?;
        Some(self.display_cell(record, real_col).into())
    }
}

// ===================== 历史任务表 =====================

#[derive(Clone, Default)]
pub struct TaskTableDelegate {
    base: Vec<TaskRecord>,
    view: Vec<TaskRecord>,
    sort: Option<(usize, ColumnSort)>,
}

impl TaskTableDelegate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_tasks(&mut self, tasks: Vec<TaskRecord>) {
        self.base = tasks;
        self.apply_sort();
    }

    pub fn task_at(&self, row: usize) -> Option<&TaskRecord> {
        self.view.get(row)
    }

    fn sort_key(task: &TaskRecord, col_ix: usize) -> String {
        // 保持原 TasksTableModel.sort 的字符串排序行为。
        match col_ix {
            0 => task.id.to_string(),
            1 => task.created_at.clone(),
            2 => task.status.clone(),
            3 => task.purchaser.clone(),
            4 => task.keywords.clone(),
            5 => task.total_found.to_string(),
            6 => task.saved_count.to_string(),
            7 => task.error.clone().unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn apply_sort(&mut self) {
        self.view = self.base.clone();
        let Some((col_ix, sort)) = self.sort else {
            return;
        };
        if matches!(sort, ColumnSort::Default) {
            return;
        }
        match sort {
            ColumnSort::Ascending => self
                .view
                .sort_by(|a, b| Self::sort_key(a, col_ix).cmp(&Self::sort_key(b, col_ix))),
            ColumnSort::Descending => self
                .view
                .sort_by(|a, b| Self::sort_key(b, col_ix).cmp(&Self::sort_key(a, col_ix))),
            ColumnSort::Default => {}
        }
    }

    fn display_cell(&self, task: &TaskRecord, col_ix: usize) -> String {
        match col_ix {
            0 => task.id.to_string(),
            1 => task.created_at.clone(),
            2 => status_text(&task.status).to_string(),
            3 => truncate_chars(&task.purchaser, 40),
            4 => truncate_chars(&task.keywords.replace('\n', "、"), 60),
            5 => task.total_found.to_string(),
            6 => task.saved_count.to_string(),
            7 => task.error.clone().unwrap_or_default(),
            _ => String::new(),
        }
    }
}

impl TableDelegate for TaskTableDelegate {
    fn columns_count(&self, _: &App) -> usize {
        TASK_HEADERS.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.view.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        let mut column = Column::new(format!("task-{col_ix}"), TASK_HEADERS[col_ix])
            .width(px(TASK_WIDTHS[col_ix]))
            .sort(
                self.sort
                    .filter(|(sorted_col, _)| *sorted_col == col_ix)
                    .map(|(_, sort)| sort)
                    .unwrap_or(ColumnSort::Default),
            );
        if matches!(col_ix, 0 | 5 | 6) {
            column = column.text_center();
        }
        column
    }

    fn perform_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        self.sort = if matches!(sort, ColumnSort::Default) {
            None
        } else {
            Some((col_ix, sort))
        };
        self.apply_sort();
        cx.notify();
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(task) = self.view.get(row_ix).cloned() else {
            return div().into_any_element();
        };
        let text = self.display_cell(&task, col_ix);
        if col_ix == 2 {
            let color = match task.status.as_str() {
                "running" => cx.theme().warning,
                "success" => cx.theme().success,
                "failed" => cx.theme().danger,
                _ => cx.theme().muted_foreground,
            };
            div()
                .w_full()
                .min_w_0()
                .truncate()
                .text_color(color)
                .child(text)
                .into_any_element()
        } else {
            div()
                .w_full()
                .min_w_0()
                .truncate()
                .child(text)
                .into_any_element()
        }
    }

    fn cell_label(&self, row_ix: usize, col_ix: usize, _: &App) -> Option<SharedString> {
        let task = self.view.get(row_ix)?;
        Some(self.display_cell(task, col_ix).into())
    }
}
