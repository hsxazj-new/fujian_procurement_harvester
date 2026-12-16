//! 应用设置（`data/settings.json`），兼容旧版配置格式。

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::core::constants::{
    DEFAULT_PAGE_SIZE, DEFAULT_RETRY, MAX_PAGE_SIZE, MAX_RETRY, PURCHASE_NATURE_SERVICE,
};
use crate::error::AppError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub retry: u32,
    pub page_size: i64,
    pub export_dir: String,
    pub window_effect: bool,
    pub theme: String,
}

impl Settings {
    pub fn defaults(default_export_dir: &Path) -> Self {
        Self {
            retry: DEFAULT_RETRY,
            page_size: DEFAULT_PAGE_SIZE,
            export_dir: default_export_dir.display().to_string(),
            window_effect: true,
            theme: "auto".to_string(),
        }
    }

    /// 主题有效值归一化：`auto` / `light` / `dark`，其它值按 `auto`。
    pub fn normalized_theme(&self) -> &'static str {
        match self.theme.as_str() {
            "light" => "light",
            "dark" => "dark",
            _ => "auto",
        }
    }
}

/// 读取配置：文件缺失/损坏/字段类型错误时回退默认值，并返回可记录的警告。
pub fn load_settings(path: &Path, default_export_dir: &Path) -> (Settings, Vec<String>) {
    let mut settings = Settings::defaults(default_export_dir);
    let mut warnings = Vec::new();
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (settings, warnings),
        Err(e) => {
            warnings.push(format!(
                "读取设置文件失败（{}）：{e}，已使用默认设置",
                path.display()
            ));
            return (settings, warnings);
        }
    };
    let value: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => {
            warnings.push(format!(
                "设置文件格式错误（{}）：{e}，已使用默认设置",
                path.display()
            ));
            return (settings, warnings);
        }
    };
    let Some(obj) = value.as_object() else {
        warnings.push(format!(
            "设置文件根节点不是对象（{}），已使用默认设置",
            path.display()
        ));
        return (settings, warnings);
    };

    if let Some(v) = obj.get("retry") {
        let parsed = match v {
            Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
            Value::String(s) => s.trim().parse::<u32>().ok(),
            _ => None,
        };
        match parsed {
            Some(0) => {
                settings.retry = 1;
                warnings.push("设置项 retry=0 无效，已按 1 处理".to_string());
            }
            Some(n) if n > MAX_RETRY => {
                settings.retry = MAX_RETRY;
                warnings.push(format!("设置项 retry={n} 超出范围，已按 {MAX_RETRY} 处理"));
            }
            Some(n) => settings.retry = n,
            None => warnings.push("设置项 retry 类型错误，已使用默认值".to_string()),
        }
    }
    if let Some(v) = obj.get("export_dir") {
        match v.as_str() {
            Some(s) => settings.export_dir = s.to_string(),
            None => warnings.push("设置项 export_dir 类型错误，已使用默认值".to_string()),
        }
    }
    if let Some(v) = obj.get("page_size") {
        let parsed = match v {
            Value::Number(n) => n.as_i64(),
            Value::String(s) => s.trim().parse::<i64>().ok(),
            _ => None,
        };
        match parsed {
            Some(n) if (1..=MAX_PAGE_SIZE).contains(&n) => settings.page_size = n,
            Some(n) => warnings.push(format!(
                "设置项 page_size={n} 超出范围，已回退为默认值 {DEFAULT_PAGE_SIZE}"
            )),
            None => warnings.push("设置项 page_size 类型错误，已使用默认值".to_string()),
        }
    }
    if let Some(v) = obj.get("window_effect") {
        match v.as_bool() {
            Some(b) => settings.window_effect = b,
            None => warnings.push("设置项 window_effect 类型错误，已使用默认值".to_string()),
        }
    }
    if let Some(v) = obj.get("theme") {
        match v.as_str() {
            Some("auto") => settings.theme = "auto".to_string(),
            Some("light") => settings.theme = "light".to_string(),
            Some("dark") => settings.theme = "dark".to_string(),
            Some(other) => {
                warnings.push(format!("设置项 theme={other:?} 无效，已按 auto 处理"));
                settings.theme = "auto".to_string();
            }
            None => warnings.push("设置项 theme 类型错误，已使用默认值".to_string()),
        }
    }
    (settings, warnings)
}

/// 保存配置：UTF-8、缩进 2、不转义中文；先写临时文件再替换，失败时回退直接写入。
pub fn save_settings(path: &Path, settings: &Settings) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| AppError::io(parent, e))?;
        }
    }
    let text = serde_json::to_string_pretty(settings)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text.as_bytes()).map_err(|e| AppError::io(&tmp, e))?;
    if let Err(rename_err) = std::fs::rename(&tmp, path) {
        // Windows 上目标文件被短暂占用时，回退为覆盖写入，保证设置仍能保存。
        if let Err(write_err) = std::fs::write(path, text.as_bytes()) {
            let _ = std::fs::remove_file(&tmp);
            return Err(AppError::io(path, write_err));
        }
        let _ = std::fs::remove_file(&tmp);
        log::debug!("设置文件替换失败，已回退直接写入：{rename_err}");
    }
    Ok(())
}

/// 供测试/校验使用：默认品目常量转字符串。
pub fn default_purchase_nature() -> &'static str {
    PURCHASE_NATURE_SERVICE
}
