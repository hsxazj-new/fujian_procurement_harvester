//! 公告/任务记录模型与 API 原始行映射。

use std::collections::HashSet;

use serde_json::Value;

use crate::core::amount::{format_winning_amount, parse_winning_amount};
use crate::core::constants::{BASE_URL, DEFAULT_CHANNEL};

pub const STATUS_RUNNING: &str = "running";
pub const STATUS_SUCCESS: &str = "success";
pub const STATUS_FAILED: &str = "failed";
pub const STATUS_STOPPED: &str = "stopped";

/// 公告记录：与任务、数据库和表格列对应的统一字段。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NoticeRecord {
    pub keyword: String,
    pub notice_time: String,
    pub region: String,
    pub purchaser: String,
    pub title: String,
    pub agency: String,
    pub open_tender_code: String,
    pub budget: String,
    pub successful_money: String,
    pub url: String,
}

impl NoticeRecord {
    pub fn field(&self, key: &str) -> &str {
        match key {
            "keyword" => &self.keyword,
            "notice_time" => &self.notice_time,
            "region" => &self.region,
            "purchaser" => &self.purchaser,
            "title" => &self.title,
            "agency" => &self.agency,
            "open_tender_code" => &self.open_tender_code,
            "budget" => &self.budget,
            "successful_money" => &self.successful_money,
            "url" => &self.url,
            _ => "",
        }
    }
}

/// 检索任务记录：字段与 SQLite `search_tasks` 表一致。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskRecord {
    pub id: i64,
    pub keywords: String,
    pub purchaser: String,
    pub start_date: String,
    pub end_date: String,
    pub purchase_nature: String,
    pub page_size: i64,
    /// 抓取的站点页码。
    pub page: i64,
    pub notice_type: String,
    pub status: String,
    pub total_found: i64,
    pub saved_count: i64,
    pub error: Option<String>,
    pub created_at: String,
    pub finished_at: Option<String>,
}

pub fn status_text(status: &str) -> &'static str {
    match status {
        STATUS_RUNNING => "运行中",
        STATUS_SUCCESS => "成功",
        STATUS_FAILED => "失败",
        STATUS_STOPPED => "已停止",
        _ => "未知",
    }
}

fn value_to_string(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

/// 生成公告详情页链接（与原 `FujianZfcg.detail_url` 模板一致）。
pub fn detail_url(row: &Value) -> String {
    let id = value_to_string(row.get("id"));
    let plan_id = value_to_string(row.get("planId"));
    format!(
        "{BASE_URL}/maincms-web/articleDetail?type=notice&id={id}&planId={plan_id}&channel={DEFAULT_CHANNEL}&soure=ggxx"
    )
}

/// 把接口原始行转成统一的公告记录（字段缺失/为 null 时为空串，行为对齐 `row.get(...) or ""`）。
pub fn row_to_record(keyword: &str, row: &Value) -> NoticeRecord {
    let description = row
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("");
    NoticeRecord {
        keyword: keyword.to_string(),
        notice_time: value_to_string(row.get("noticeTime")),
        region: value_to_string(row.get("regionName")),
        purchaser: value_to_string(row.get("purchaser")),
        title: value_to_string(row.get("title")),
        agency: value_to_string(row.get("agency")),
        open_tender_code: value_to_string(row.get("openTenderCode")),
        budget: value_to_string(row.get("budget")),
        successful_money: format_winning_amount(parse_winning_amount(description)),
        url: detail_url(row),
    }
}

/// CLI：跨关键词合并去重（键为 `(notice_time, title)`，保留先出现者），再按发布时间倒序（稳定排序）。
pub fn dedupe_and_sort_records(records: Vec<NoticeRecord>) -> Vec<NoticeRecord> {
    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut unique: Vec<NoticeRecord> = Vec::with_capacity(records.len());
    for record in records {
        let key = (record.notice_time.clone(), record.title.clone());
        if seen.insert(key) {
            unique.push(record);
        }
    }
    unique.sort_by(|a, b| b.notice_time.cmp(&a.notice_time));
    unique
}
