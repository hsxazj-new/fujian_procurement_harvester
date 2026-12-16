//! SQLite 数据层：任务与公告表结构、索引及迁移策略。

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use chrono::Local;
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::core::record::{NoticeRecord, TaskRecord};
use crate::error::AppError;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS search_tasks (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    keywords        TEXT    NOT NULL,
    purchaser       TEXT    NOT NULL DEFAULT '',
    start_date      TEXT    NOT NULL DEFAULT '',
    end_date        TEXT    NOT NULL DEFAULT '',
    purchase_nature TEXT    NOT NULL DEFAULT '3',
    page_size       INTEGER NOT NULL DEFAULT 10,
    page            INTEGER NOT NULL DEFAULT 1,
    notice_type     TEXT    NOT NULL DEFAULT '',
    status          TEXT    NOT NULL DEFAULT 'running',
    total_found     INTEGER NOT NULL DEFAULT 0,
    saved_count     INTEGER NOT NULL DEFAULT 0,
    error           TEXT,
    created_at      TEXT    NOT NULL,
    finished_at     TEXT
);

CREATE TABLE IF NOT EXISTS notices (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id          INTEGER NOT NULL,
    keyword          TEXT    NOT NULL DEFAULT '',
    notice_time      TEXT    NOT NULL DEFAULT '',
    region           TEXT    NOT NULL DEFAULT '',
    purchaser        TEXT    NOT NULL DEFAULT '',
    title            TEXT    NOT NULL DEFAULT '',
    agency           TEXT    NOT NULL DEFAULT '',
    open_tender_code TEXT    NOT NULL DEFAULT '',
    budget           TEXT    NOT NULL DEFAULT '',
    successful_money TEXT    NOT NULL DEFAULT '',
    url              TEXT    NOT NULL DEFAULT '',
    FOREIGN KEY (task_id) REFERENCES search_tasks(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_notices_task ON notices(task_id);
CREATE UNIQUE INDEX IF NOT EXISTS uq_notices_task_time_title
    ON notices(task_id, notice_time, title);
"#;

const TASK_COLUMNS: &str = "id, keywords, purchaser, start_date, end_date, purchase_nature, page_size, page, notice_type, status, total_found, saved_count, error, created_at, finished_at";
const NOTICE_COLUMNS: &str = "keyword, notice_time, region, purchaser, title, agency, open_tender_code, budget, successful_money, url";

/// 创建任务时的输入字段。
#[derive(Debug, Clone)]
pub struct NewTask {
    pub keywords: String,
    pub purchaser: String,
    pub start_date: String,
    pub end_date: String,
    pub purchase_nature: String,
    pub page_size: i64,
    pub page: i64,
    pub notice_type: String,
}

pub fn now_str() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// 线程安全的 SQLite 访问层（单连接 + 互斥锁，可克隆共享）。
#[derive(Clone)]
pub struct Database {
    path: PathBuf,
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, AppError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| AppError::io(parent, e))?;
            }
        }
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        Ok(Self {
            path: path.to_path_buf(),
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    // ---------- 任务 ----------

    pub fn create_task(&self, task: &NewTask) -> Result<i64, AppError> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO search_tasks
               (keywords, purchaser, start_date, end_date, purchase_nature,
                page_size, page, notice_type, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'running', ?9)",
            params![
                task.keywords,
                task.purchaser,
                task.start_date,
                task.end_date,
                task.purchase_nature,
                task.page_size,
                task.page,
                task.notice_type,
                now_str(),
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// 更新运行中任务的累计计数（原 `update_task(total_found=..., saved_count=...)`）。
    pub fn update_counts(&self, task_id: i64, total_found: i64, saved_count: i64) -> Result<(), AppError> {
        let conn = self.lock();
        conn.execute(
            "UPDATE search_tasks SET total_found = ?1, saved_count = ?2 WHERE id = ?3",
            params![total_found, saved_count, task_id],
        )?;
        Ok(())
    }

    /// 结束任务：写入状态、计数、错误（成功/停止时为 NULL）与结束时间。
    pub fn finish_task(
        &self,
        task_id: i64,
        status: &str,
        total_found: i64,
        saved_count: i64,
        error: Option<&str>,
        finished_at: &str,
    ) -> Result<(), AppError> {
        let conn = self.lock();
        conn.execute(
            "UPDATE search_tasks
             SET status = ?1, total_found = ?2, saved_count = ?3, error = ?4, finished_at = ?5
             WHERE id = ?6",
            params![status, total_found, saved_count, error, finished_at, task_id],
        )?;
        Ok(())
    }

    pub fn get_task(&self, task_id: i64) -> Result<Option<TaskRecord>, AppError> {
        let conn = self.lock();
        let sql = format!("SELECT {TASK_COLUMNS} FROM search_tasks WHERE id = ?1");
        let task = conn
            .query_row(&sql, params![task_id], row_to_task)
            .optional()?;
        Ok(task)
    }

    /// 按 id 倒序返回最近 `limit` 条任务（原历史页传 200）。
    pub fn list_tasks(&self, limit: i64) -> Result<Vec<TaskRecord>, AppError> {
        let conn = self.lock();
        let sql = format!("SELECT {TASK_COLUMNS} FROM search_tasks ORDER BY id DESC LIMIT ?1");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![limit], row_to_task)?;
        let mut tasks = Vec::new();
        for row in rows {
            tasks.push(row?);
        }
        Ok(tasks)
    }

    /// 删除任务；外键 `ON DELETE CASCADE` 自动删除其公告。
    pub fn delete_task(&self, task_id: i64) -> Result<(), AppError> {
        let conn = self.lock();
        // 显式确保外键开启（同一连接上 PRAGMA 为连接级设置）。
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        conn.execute("DELETE FROM search_tasks WHERE id = ?1", params![task_id])?;
        Ok(())
    }

    // ---------- 公告 ----------

    /// 批量插入；按 `(task_id, notice_time, title)` 忽略重复。返回实际插入条数。
    pub fn insert_notices(&self, task_id: i64, records: &[NoticeRecord]) -> Result<usize, AppError> {
        if records.is_empty() {
            return Ok(0);
        }
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let mut inserted = 0usize;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR IGNORE INTO notices
                   (task_id, keyword, notice_time, region, purchaser, title,
                    agency, open_tender_code, budget, successful_money, url)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            )?;
            for r in records {
                inserted += stmt.execute(params![
                    task_id,
                    r.keyword,
                    r.notice_time,
                    r.region,
                    r.purchaser,
                    r.title,
                    r.agency,
                    r.open_tender_code,
                    r.budget,
                    r.successful_money,
                    r.url,
                ])?;
            }
        }
        tx.commit()?;
        Ok(inserted)
    }

    pub fn count_notices(&self, task_id: i64) -> Result<i64, AppError> {
        let conn = self.lock();
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM notices WHERE task_id = ?1",
            params![task_id],
            |row| row.get(0),
        )?;
        Ok(count)
    }

    /// 按 `notice_time DESC, id DESC` 返回任务公告，最多 `limit` 条（默认调用方传 5000）。
    pub fn list_notices(&self, task_id: i64, limit: i64) -> Result<Vec<NoticeRecord>, AppError> {
        let conn = self.lock();
        let sql = format!(
            "SELECT {NOTICE_COLUMNS} FROM notices WHERE task_id = ?1 ORDER BY notice_time DESC, id DESC LIMIT ?2"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![task_id, limit], row_to_notice)?;
        let mut notices = Vec::new();
        for row in rows {
            notices.push(row?);
        }
        Ok(notices)
    }
}

fn migrate(conn: &Connection) -> Result<(), AppError> {
    let task_cols = column_names(conn, "search_tasks")?;
    if !task_cols.contains("purchaser") {
        conn.execute(
            "ALTER TABLE search_tasks ADD COLUMN purchaser TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    if !task_cols.contains("page") {
        // 旧库的 max_pages 不再使用；新增页码列，旧任务默认第 1 页。
        conn.execute(
            "ALTER TABLE search_tasks ADD COLUMN page INTEGER NOT NULL DEFAULT 1",
            [],
        )?;
    }
    let notice_cols = column_names(conn, "notices")?;
    if !notice_cols.contains("successful_money") {
        conn.execute(
            "ALTER TABLE notices ADD COLUMN successful_money TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    Ok(())
}

fn column_names(conn: &Connection, table: &str) -> Result<HashSet<String>, AppError> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
    let mut names = HashSet::new();
    for row in rows {
        names.insert(row?);
    }
    Ok(names)
}

fn row_to_task(row: &Row<'_>) -> rusqlite::Result<TaskRecord> {
    Ok(TaskRecord {
        id: row.get(0)?,
        keywords: row.get(1)?,
        purchaser: row.get(2)?,
        start_date: row.get(3)?,
        end_date: row.get(4)?,
        purchase_nature: row.get(5)?,
        page_size: row.get(6)?,
        page: row.get(7)?,
        notice_type: row.get(8)?,
        status: row.get(9)?,
        total_found: row.get(10)?,
        saved_count: row.get(11)?,
        error: row.get(12)?,
        created_at: row.get(13)?,
        finished_at: row.get(14)?,
    })
}

fn row_to_notice(row: &Row<'_>) -> rusqlite::Result<NoticeRecord> {
    Ok(NoticeRecord {
        keyword: row.get(0)?,
        notice_time: row.get(1)?,
        region: row.get(2)?,
        purchaser: row.get(3)?,
        title: row.get(4)?,
        agency: row.get(5)?,
        open_tender_code: row.get(6)?,
        budget: row.get(7)?,
        successful_money: row.get(8)?,
        url: row.get(9)?,
    })
}
