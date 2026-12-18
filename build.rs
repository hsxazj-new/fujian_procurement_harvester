use std::fs;
use std::path::PathBuf;

const OCR_FILES: [&str; 3] = ["det.onnx", "rec.onnx", "keys.txt"];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    // gpui-pre's debug frames exceed the Windows linker's default 1 MiB main stack.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/STACK:16777216");
    }

    for file in OCR_FILES {
        println!("cargo:rerun-if-changed=assets/ocr/{file}");
    }
    if let Err(error) = stage_ocr_models() {
        println!("cargo:warning=复制 OCR 模型到输出目录失败：{error}");
    }
}

/// 把 `assets/ocr/` 复制到输出目录的 `models/ocr/`（与可执行文件同级），
/// 使 `cargo run` 与直接运行构建产物时无需手工复制模型。
fn stage_ocr_models() -> std::io::Result<()> {
    let manifest_dir = PathBuf::from(
        std::env::var("CARGO_MANIFEST_DIR").map_err(std::io::Error::other)?,
    );
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").map_err(std::io::Error::other)?);
    // OUT_DIR 通常形如 <target>/<profile>/build/<pkg>-<hash>/out，
    // 不同 Cargo 版本的中间目录层级略有差异，这里向上查找名为 build 的目录。
    let profile_dir = out_dir
        .ancestors()
        .find(|path| path.file_name().and_then(|name| name.to_str()) == Some("build"))
        .and_then(|build_dir| build_dir.parent())
        .ok_or_else(|| std::io::Error::other("无法从 OUT_DIR 推断构建输出目录"))?;
    let dest_dir = profile_dir.join("models").join("ocr");
    fs::create_dir_all(&dest_dir)?;
    for file in OCR_FILES {
        let src = manifest_dir.join("assets").join("ocr").join(file);
        fs::copy(src, dest_dir.join(file))?;
    }
    Ok(())
}
