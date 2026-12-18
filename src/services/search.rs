//! 检索任务协调：后台线程执行逐关键词检索、验证码、入库、进度与取消。

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use futures::channel::mpsc::UnboundedSender;

use crate::core::client::{FujianZfcg, SearchQuery};
use crate::core::constants::DEFAULT_CHANNEL;
use crate::core::record::{
    row_to_record, NoticeRecord, STATUS_FAILED, STATUS_STOPPED, STATUS_SUCCESS,
};
use crate::error::AppError;
use crate::storage::db::{now_str, Database};

/// 一次 GUI 检索任务的完整参数。`start` / `end` 已是完整日期时间字符串。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRequest {
    pub task_id: i64,
    pub keywords: Vec<String>,
    pub purchaser: String,
    pub start: String,
    pub end: String,
    pub purchase_nature: String,
    pub page_size: i64,
    pub page: i64,
    pub notice_type: String,
    pub retry: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchEvent {
    KeywordProgress {
        keyword: String,
        total: i64,
        fetched: usize,
    },
    Finished {
        task_id: i64,
        total_found: i64,
        saved_count: i64,
        total_pages: i64,
        stopped: bool,
    },
    Failed {
        task_id: i64,
        error: String,
    },
}

fn display_keyword(keyword: &str) -> String {
    if keyword.is_empty() {
        "（全部）".to_string()
    } else {
        keyword.to_string()
    }
}

fn display_unit(unit: &str) -> &str {
    if unit.is_empty() { "全部" } else { unit }
}

/// 生产入口：每个任务在独立线程中创建自己的客户端（含懒加载 OCR 引擎）。
pub fn run_search(
    request: SearchRequest,
    db: Database,
    cancel: Arc<AtomicBool>,
    events: UnboundedSender<SearchEvent>,
    models_dir: PathBuf,
) {
    match FujianZfcg::new(models_dir) {
        Ok(client) => run_search_with_client(client, request, db, cancel, events),
        Err(error) => fail_task(&request, &db, &events, error.user_message()),
    }
}

/// 可注入客户端的执行入口（集成测试使用 mock base URL 与固定验证码识别器）。
pub fn run_search_with_client(
    mut client: FujianZfcg,
    request: SearchRequest,
    db: Database,
    cancel: Arc<AtomicBool>,
    events: UnboundedSender<SearchEvent>,
) {
    let task_id = request.task_id;
    let keywords_repr = format!("{:?}", request.keywords);
    log::info!(
        "后台任务 #{task_id} 启动：关键词={keywords_repr}，单位={}",
        display_unit(&request.purchaser)
    );
    let queries: Vec<String> = if request.keywords.is_empty() {
        vec![String::new()]
    } else {
        request.keywords.clone()
    };
    let mut total_found: i64 = 0;
    let mut total_saved: i64 = 0;
    let mut total_pages: i64 = 0;
    let mut stopped = false;
    let page_size = request.page_size.max(1);

    let outcome: Result<(), AppError> = (|| {
        for keyword in &queries {
            if cancel.load(Ordering::SeqCst) {
                stopped = true;
                log::warn!("任务 #{task_id} 收到停止请求，提前结束");
                break;
            }
            let shown = display_keyword(keyword);
            log::info!("▶ [{shown}] 开始检索……");
            let query = SearchQuery {
                keyword: keyword.clone(),
                purchaser: request.purchaser.clone(),
                start: request.start.clone(),
                end: request.end.clone(),
                purchase_nature: request.purchase_nature.clone(),
                channel: DEFAULT_CHANNEL.to_string(),
                page_size: request.page_size,
                page: request.page,
                notice_type: request.notice_type.clone(),
                retry: request.retry,
            };
            let cancel_for_search = cancel.clone();
            let result = client.search(&query, &move || {
                cancel_for_search.load(Ordering::SeqCst)
            })?;
            let result_total = result.total.unwrap_or(0);
            total_found += result_total;
            let pages = if result_total <= 0 {
                0
            } else {
                (result_total + page_size - 1) / page_size
            };
            total_pages = total_pages.max(pages);
            let rows = result.rows;
            let records: Vec<NoticeRecord> = rows
                .iter()
                .map(|row| row_to_record(keyword, row))
                .collect();

            // 与原 Worker 一致：通过入库前后 count 差值统计新增条数。
            let before = db.count_notices(task_id)?;
            db.insert_notices(task_id, &records)?;
            let after = db.count_notices(task_id)?;
            let saved_now = (after - before).max(0);
            total_saved += saved_now;
            db.update_counts(task_id, total_found, total_saved)?;

            let _ = events.unbounded_send(SearchEvent::KeywordProgress {
                keyword: shown.clone(),
                total: result_total,
                fetched: rows.len(),
            });
            log::info!(
                "✔ [{shown}] 命中 {result_total} 条，本次入库 {saved_now} 条（累计去重后 {total_saved} 条）"
            );

            if cancel.load(Ordering::SeqCst) {
                stopped = true;
                break;
            }
        }

        let status = if stopped { STATUS_STOPPED } else { STATUS_SUCCESS };
        db.finish_task(task_id, status, total_found, total_saved, None, &now_str())?;
        if stopped {
            log::warn!("⏹ 任务 #{task_id} 已停止，共入库 {total_saved} 条");
        } else {
            log::info!("🎉 任务 #{task_id} 完成：共入库 {total_saved} 条");
        }
        let _ = events.unbounded_send(SearchEvent::Finished {
            task_id,
            total_found,
            saved_count: total_saved,
            total_pages,
            stopped,
        });
        Ok(())
    })();

    if let Err(error) = outcome {
        log::error!("任务 #{task_id} 失败：{error}");
        let message = error.user_message();
        if let Err(db_error) =
            db.finish_task(task_id, STATUS_FAILED, total_found, total_saved, Some(&message), &now_str())
        {
            log::error!("写入任务 #{task_id} 失败状态时出错：{db_error}");
        }
        let _ = events.unbounded_send(SearchEvent::Failed {
            task_id,
            error: message,
        });
    }
}

fn fail_task(
    request: &SearchRequest,
    db: &Database,
    events: &UnboundedSender<SearchEvent>,
    message: String,
) {
    log::error!("任务 #{} 失败：{message}", request.task_id);
    if let Err(error) = db.finish_task(
        request.task_id,
        STATUS_FAILED,
        0,
        0,
        Some(&message),
        &now_str(),
    ) {
        log::error!("写入任务 #{} 失败状态时出错：{error}", request.task_id);
    }
    let _ = events.unbounded_send(SearchEvent::Failed {
        task_id: request.task_id,
        error: message,
    });
}
