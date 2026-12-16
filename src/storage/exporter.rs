//! CSV 导出：UTF-8 with BOM、CRLF、10 列中文表头，Excel 可直接打开。

use std::path::{Path, PathBuf};

use chrono::Local;

use crate::core::record::NoticeRecord;
use crate::error::AppError;

pub const CSV_FIELDS: [&str; 10] = [
    "关键词",
    "发布时间",
    "区划",
    "采购单位",
    "公告标题",
    "代理机构",
    "项目编号",
    "预算(元)",
    "中标金额",
    "公告链接",
];

pub const FIELD_KEYS: [&str; 10] = [
    "keyword",
    "notice_time",
    "region",
    "purchaser",
    "title",
    "agency",
    "open_tender_code",
    "budget",
    "successful_money",
    "url",
];

/// 把公告记录写入 CSV；自动创建父目录。返回写入路径。
pub fn export_records_csv(records: &[NoticeRecord], out_path: &Path) -> Result<PathBuf, AppError> {
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| AppError::io(parent, e))?;
        }
    }
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new());
    writer.write_record(CSV_FIELDS)?;
    for record in records {
        writer.write_record(FIELD_KEYS.iter().map(|key| record.field(key)))?;
    }
    let body = writer
        .into_inner()
        .map_err(|e| AppError::io(out_path, e.into_error()))?;
    let mut bytes = Vec::with_capacity(body.len() + 3);
    bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    bytes.extend_from_slice(&body);
    std::fs::write(out_path, bytes).map_err(|e| AppError::io(out_path, e))?;
    Ok(out_path.to_path_buf())
}

/// 生成带时间戳的默认导出文件名（如 `任务3_20261215_223000.csv`）。
pub fn default_filename(prefix: &str) -> String {
    format!("{prefix}_{}.csv", Local::now().format("%Y%m%d_%H%M%S"))
}
