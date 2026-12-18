//! 验证码识别：使用 PaddleOCR-rs（PP-OCRv4 英文识别模型），完全离线。
//!
//! 模型文件不嵌入二进制，运行时从程序目录的 `models/ocr/` 读取：
//! `det.onnx`、`rec.onnx`、`keys.txt`。
//! 预处理：图片 → RGB → 宽高各 ×6（Lanczos3）→ 识别 → 只保留字母数字。

use std::path::{Path, PathBuf};

use image::imageops::FilterType;
use image::{DynamicImage, RgbImage};
use paddleocr_rs_onnx::{OcrEngine, TextRegion};

use crate::error::AppError;

pub const DET_MODEL_FILE: &str = "det.onnx";
pub const REC_MODEL_FILE: &str = "rec.onnx";
pub const KEYS_FILE: &str = "keys.txt";
pub const OCR_MODEL_FILES: [&str; 3] = [DET_MODEL_FILE, REC_MODEL_FILE, KEYS_FILE];

/// 返回 `models_dir` 中缺失的模型文件名。
pub fn missing_model_files(models_dir: &Path) -> Vec<&'static str> {
    OCR_MODEL_FILES
        .into_iter()
        .filter(|name| !models_dir.join(name).is_file())
        .collect()
}

/// 校验 OCR 模型文件是否齐全；缺失时返回面向用户的错误信息。
pub fn verify_model_files(models_dir: &Path) -> Result<(), AppError> {
    let missing = missing_model_files(models_dir);
    if missing.is_empty() {
        Ok(())
    } else {
        Err(AppError::Captcha(format!(
            "缺少 OCR 模型文件：{}（模型目录：{}）。请将 assets/ocr 中的 {} 复制到该目录",
            missing.join("、"),
            models_dir.display(),
            OCR_MODEL_FILES.join("、")
        )))
    }
}

fn read_model_file(models_dir: &Path, name: &str) -> Result<Vec<u8>, AppError> {
    let path = models_dir.join(name);
    std::fs::read(&path).map_err(|e| {
        AppError::Captcha(format!("读取 OCR 模型文件失败（{}）：{e}", path.display()))
    })
}

/// 验证码识别器接口：生产实现是 PaddleOCR-rs，测试可替换为固定识别结果。
pub trait CaptchaSolver {
    fn classify(&mut self, image_bytes: &[u8]) -> Result<String, AppError>;
}

pub struct PaddleCaptchaSolver {
    models_dir: PathBuf,
    engine: Option<OcrEngine>,
}

impl PaddleCaptchaSolver {
    pub fn new(models_dir: impl Into<PathBuf>) -> Self {
        Self {
            models_dir: models_dir.into(),
            engine: None,
        }
    }

    fn engine(&mut self) -> Result<&OcrEngine, AppError> {
        if self.engine.is_none() {
            verify_model_files(&self.models_dir)?;
            let det = read_model_file(&self.models_dir, DET_MODEL_FILE)?;
            let rec = read_model_file(&self.models_dir, REC_MODEL_FILE)?;
            let keys = read_model_file(&self.models_dir, KEYS_FILE)?;
            log::info!(
                "首次加载验证码识别模型（PaddleOCR-rs / PP-OCRv4），模型目录：{}",
                self.models_dir.display()
            );
            let engine = OcrEngine::new(&det, &rec, &keys)
                .map_err(|e| AppError::Captcha(format!("OCR 模型加载失败：{e}")))?;
            log::info!("验证码识别模型加载完成");
            self.engine = Some(engine);
        }
        self.engine
            .as_ref()
            .ok_or_else(|| AppError::Captcha("OCR 引擎未初始化".into()))
    }
}

/// 预处理放大图片（RGB，6 倍 Lanczos）。
pub fn preprocess_captcha(image_bytes: &[u8]) -> Result<DynamicImage, AppError> {
    let decoded = image::load_from_memory(image_bytes)
        .map_err(|e| AppError::Captcha(format!("验证码图片解码失败：{e}")))?;
    let rgb: RgbImage = decoded.to_rgb8();
    let (width, height) = (rgb.width().max(1), rgb.height().max(1));
    let resized = image::imageops::resize(&rgb, width * 6, height * 6, FilterType::Lanczos3);
    Ok(DynamicImage::ImageRgb8(resized))
}

/// 只保留字母数字字符。
pub fn filter_alphanumeric(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).collect()
}

impl CaptchaSolver for PaddleCaptchaSolver {
    fn classify(&mut self, image_bytes: &[u8]) -> Result<String, AppError> {
        let image = preprocess_captcha(image_bytes)?;
        let width = image.width() as f32;
        let height = image.height() as f32;
        if width < 1.0 || height < 1.0 {
            return Err(AppError::Captcha("验证码图片尺寸无效".into()));
        }
        // 识别整张验证码。站点验证码是单行短文本，直接整图识别；
        // 不先做文本检测，避免把验证码字符拆成多个区域。
        // 注：PaddleOCR-rs 的 OcrEngine 构造时需要检测模型；检测模型仅加载，不参与本路径。
        let region = TextRegion {
            bbox: [
                [0.0, 0.0],
                [width - 1.0, 0.0],
                [width - 1.0, height - 1.0],
                [0.0, height - 1.0],
            ],
            confidence: 0.0,
        };
        let engine = self.engine()?;
        let decoded = engine
            .recognize_text(&image, &region)
            .map_err(|e| AppError::Captcha(format!("OCR 识别失败：{e}")))?;
        let code = filter_alphanumeric(&decoded.text);
        log::debug!(
            "验证码识别结果：{:?}（置信度 {:.3}）",
            decoded.text,
            decoded.score
        );
        Ok(code)
    }
}

#[cfg(test)]
mod tests {
    use super::{missing_model_files, verify_model_files, OCR_MODEL_FILES};
    use std::path::Path;

    #[test]
    fn missing_models_lists_all_files_for_missing_dir() {
        let dir = std::env::temp_dir().join("fujian_zfcg_missing_ocr_models_dir");
        assert_eq!(missing_model_files(&dir), OCR_MODEL_FILES.to_vec());
        let message = verify_model_files(&dir).unwrap_err().to_string();
        for name in OCR_MODEL_FILES {
            assert!(message.contains(name), "错误信息应包含缺失文件：{name}");
        }
    }

    #[test]
    fn verify_models_accepts_complete_dir() {
        let dir = std::env::temp_dir().join(format!(
            "fujian_zfcg_ocr_models_test_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        for name in OCR_MODEL_FILES {
            std::fs::write(dir.join(name), b"stub").unwrap();
        }
        assert!(missing_model_files(&dir).is_empty());
        assert!(verify_model_files(&dir).is_ok());
        let _ = std::fs::remove_dir_all(Path::new(&dir));
    }
}
