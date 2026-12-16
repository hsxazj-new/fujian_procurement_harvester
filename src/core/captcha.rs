//! 验证码识别：使用 PaddleOCR-rs（PP-OCRv4 英文识别模型），完全离线。
//!
//! 预处理：图片 → RGB → 宽高各 ×6（Lanczos3）→ 识别 → 只保留字母数字。

use image::imageops::FilterType;
use image::{DynamicImage, RgbImage};
use paddleocr_rs_onnx::{OcrEngine, TextRegion};

use crate::error::AppError;

const DET_MODEL: &[u8] = include_bytes!("../../assets/ocr/det.onnx");
const REC_MODEL: &[u8] = include_bytes!("../../assets/ocr/rec.onnx");
const REC_KEYS: &[u8] = include_bytes!("../../assets/ocr/keys.txt");

/// 验证码识别器接口：生产实现是 PaddleOCR-rs，测试可替换为固定识别结果。
pub trait CaptchaSolver {
    fn classify(&mut self, image_bytes: &[u8]) -> Result<String, AppError>;
}

pub struct PaddleCaptchaSolver {
    engine: Option<OcrEngine>,
}

impl PaddleCaptchaSolver {
    pub fn new() -> Self {
        Self { engine: None }
    }

    fn engine(&mut self) -> Result<&OcrEngine, AppError> {
        if self.engine.is_none() {
            log::info!("首次加载验证码识别模型（PaddleOCR-rs / PP-OCRv4）……");
            let engine = OcrEngine::new(DET_MODEL, REC_MODEL, REC_KEYS)
                .map_err(|e| AppError::Captcha(format!("OCR 模型加载失败：{e}")))?;
            self.engine = Some(engine);
            log::info!("验证码识别模型加载完成");
        }
        self.engine.as_ref().ok_or_else(|| AppError::Captcha("OCR 引擎未初始化".into()))
    }
}

impl Default for PaddleCaptchaSolver {
    fn default() -> Self {
        Self::new()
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
        log::debug!("验证码识别结果：{:?}（置信度 {:.3}）", decoded.text, decoded.score);
        Ok(code)
    }
}
