# OCR 模型来源与许可证

本目录包含验证码离线识别所需的 PP-OCRv4 模型与字典。程序运行时从可执行文件同级的 `models/ocr/` 目录加载这些文件（仓库内源文件即本目录），构建时会自动复制到输出目录。

## 文件

| 文件 | 内容 | 大小 | SHA-256 |
|---|---|---:|---|
| `det.onnx` | PaddleOCR PP-OCRv4 中文检测模型（`ch_PP-OCRv4_det`） | 4,731,945 字节 | `767e663dded50813dca0abc9a49859e345e0f74a48b387661188f096a9211d74` |
| `rec.onnx` | PaddleOCR PP-OCRv4 英文识别模型（`en_PP-OCRv4_rec`） | 7,656,612 字节 | `af88197ae6ab9f391e59f3f26ad8a6851c1cbbebb91d37834fb7bc21f779a8d7` |
| `keys.txt` | 英文识别字典 | 285 字节，95 行 | `f27a6aa993c9cb67a588e7ea9aea90bb96b8e51dec6ce98bd7e76c104c1829fe` |

## 来源

模型来自 PaddleOCR-rs 的 `model_download` 发布包：

- <https://github.com/Craun718/PaddleOCR-rs/releases/download/model_download/ppocr_v4_zh_cn.zip>
- <https://github.com/Craun718/PaddleOCR-rs/releases/download/model_download/ppocr_v4_en_us.zip>

上游项目：

- PaddleOCR-rs：<https://github.com/Craun718/PaddleOCR-rs>，MIT License。
- PaddleOCR：<https://github.com/PaddlePaddle/PaddleOCR>，Apache License 2.0。
- 英文识别模型下载页：<https://paddleocr.bj.bcebos.com/PP-OCRv4/english/en_PP-OCRv4_rec_infer.tar>。
- 中文检测模型下载页：<https://paddleocr.bj.bcebos.com/PP-OCRv4/chinese/ch_PP-OCRv4_det_infer.tar>。

## 运行时处理流程

1. 从验证码响应中读取图片字节。
2. 解码并转换为 RGB。
3. 宽、高分别放大到原来的 6 倍，使用 Lanczos3 重采样。
4. 把整张图片作为一个识别区域交给 PaddleOCR-rs。
5. 只保留识别结果中的字母和数字。

`OcrEngine` 初始化需要检测模型、识别模型和字典三类资源，但验证码是单行短文本，识别路径直接将整图作为区域提交给识别模型。引擎在检索线程首次需要验证码时懒加载，并在该任务后续验证码请求中复用。

## 类别数提示

PaddleOCR 官方英文识别模型输出 96 个字符类别和 1 个 blank，共 97 类；随包提供的英文识别字典包含 95 个字符。PaddleOCR-rs 加载时会输出：

```text
keys(95)+1 != model_classes(97)
```

解码器会忽略超出字典范围的输出索引。该差异不影响模型加载，数字验证码可正常识别。
