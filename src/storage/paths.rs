//! 应用目录解析：与原发布版一致，`data/` 与 `logs/` 位于可执行文件所在目录。

use std::path::{Path, PathBuf};

use crate::error::AppError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    root: PathBuf,
}

impl AppPaths {
    pub fn from_exe_dir(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        let root = if dir.is_absolute() {
            dir
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(&dir))
                .unwrap_or(dir)
        };
        Self { root }
    }

    pub fn from_current_exe() -> Result<Self, AppError> {
        let exe = std::env::current_exe()
            .map_err(|e| AppError::Startup(format!("无法定位当前可执行文件：{e}")))?;
        let dir = exe
            .parent()
            .ok_or_else(|| AppError::Startup("无法确定可执行文件所在目录".to_string()))?;
        Ok(Self::from_exe_dir(dir.to_path_buf()))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn data_dir(&self) -> PathBuf {
        self.root.join("data")
    }

    /// 默认导出目录（`data/exports`）。
    pub fn export_dir(&self) -> PathBuf {
        self.data_dir().join("exports")
    }

    pub fn config_path(&self) -> PathBuf {
        self.data_dir().join("settings.json")
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir().join("app.db")
    }

    pub fn log_dir(&self) -> PathBuf {
        self.root.join("logs")
    }

    /// OCR 模型目录（`models/ocr`），随程序分发。
    pub fn models_dir(&self) -> PathBuf {
        self.root.join("models").join("ocr")
    }

    pub fn default_export_dir_string(&self) -> String {
        self.export_dir().display().to_string()
    }

    /// 创建 `data/`、`data/exports/`、`logs/`。
    pub fn ensure_dirs(&self) -> Result<(), AppError> {
        for dir in [self.data_dir(), self.export_dir(), self.log_dir()] {
            std::fs::create_dir_all(&dir).map_err(|e| AppError::io(&dir, e))?;
        }
        Ok(())
    }
}
