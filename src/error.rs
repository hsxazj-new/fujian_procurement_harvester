//! 应用统一错误类型：所有错误信息面向最终用户可读。

use std::path::Path;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("网络请求失败：{0}")]
    Http(#[from] reqwest::Error),

    #[error("接口返回异常：{0}")]
    Api(String),

    #[error("验证码识别失败：{0}")]
    Captcha(String),

    #[error("JSON 数据格式错误：{0}")]
    Json(#[from] serde_json::Error),

    #[error("数据库错误：{0}")]
    Database(#[from] rusqlite::Error),

    #[error("CSV 导出失败：{0}")]
    Csv(#[from] csv::Error),

    #[error("文件操作失败（{path}）：{source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("参数无效：{0}")]
    InvalidInput(String),

    #[error("签名计算失败：{0}")]
    Crypto(String),

    #[error("应用初始化失败：{0}")]
    Startup(String),

    #[error("系统操作失败：{0}")]
    Platform(String),
}

impl AppError {
    pub fn io(path: impl AsRef<Path>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.as_ref().display().to_string(),
            source,
        }
    }

    /// 把错误链展开为单行，便于写入任务的 `error` 字段并展示。
    pub fn user_message(&self) -> String {
        self.to_string()
    }
}

impl From<paddleocr_rs_onnx::PaddleOcrError> for AppError {
    fn from(value: paddleocr_rs_onnx::PaddleOcrError) -> Self {
        AppError::Captcha(value.to_string())
    }
}

impl From<image::ImageError> for AppError {
    fn from(value: image::ImageError) -> Self {
        AppError::Captcha(format!("验证码图片解码失败：{value}"))
    }
}
