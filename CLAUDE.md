# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Stack

- Rust 2024 edition (1.92+), Windows 10/11 x64, `x86_64-pc-windows-msvc` toolchain.
- Single crate `fujian_zfcg` with two binaries: `fujian-zfcg-gui` (GPUI Kit 0.12, default feature `gui`) and `fujian-zfcg-cli` (console).
- Blocking `reqwest` (native TLS), `rusqlite` (bundled SQLite), `paddleocr_rs_onnx` with OCR models loaded at runtime from `models/ocr/` next to the executable (source assets in `assets/ocr/`, staged by `build.rs`).
- All user-facing text, errors, CSV headers and logs are Chinese.
- Details: `docs/ARCHITECTURE.md`, `docs/BUILD.md`. `vendor/AGENTS.md` is inherited from the vendored upstream snapshot and references files absent from this repo.

## Commands

```powershell
cargo check --all-targets
cargo test --lib                                   # unit tests (in src/ui/app.rs, need default gui feature)
cargo test --lib <test_name>                       # single test
cargo test --no-default-features --lib             # tests without GPUI
cargo run --bin fujian-zfcg-gui
cargo run --no-default-features --bin fujian-zfcg-cli -- --help
cargo build --release --bins
cargo tree -i gpui-pre                             # confirm vendored patch resolution
.\build.bat cli|gui|all                            # release build via batch script (default all)
```

Use `--no-default-features` for CLI-only work to skip compiling GPUI.

## Architecture constraints

- One-way dependencies: `bin/gui -> ui -> services -> core`, `bin/cli -> cli -> core`; `ui` and `services` may also use `storage`; `core` and `storage` must not depend on GPUI or Win32 UI.
- `core` owns all site protocol logic: request signing (`signature.rs`), captcha OCR, retry, single-page search, row parsing. `FujianZfcg` takes a `CaptchaSolver` and base URL for tests.
- GUI searches run on a dedicated thread with its own `FujianZfcg` (OCR engine is per-client), report via `SearchEvent` over an mpsc channel and stop via `Arc<AtomicBool>`; `run_search_with_client` is the test seam. Never block the UI thread on search or OCR.
- `Database` is one `Connection` behind `Arc<Mutex<_>>` shared across threads; WAL + foreign keys; schema changes must be additive (`migrate`). Notices dedupe via unique index `(task_id, notice_time, title)`.
- `data/`, `logs/` and `models/ocr/` live next to the executable, not the working directory; `data/`, `logs/`, `*.csv` and `release/` are gitignored. Missing OCR models fail at GUI startup (message box) and CLI startup (stderr, exit 1).
- UI colors come from semantic tokens in `src/ui/theme.rs`; DWM Mica only on Windows Build >= 22621 when enabled, decided by `platform::material_for_build` with opaque fallback.
- `vendor/` holds pinned GPUI sources patched via `[patch.crates-io]`; do not edit unless required. Do not remove the MSVC `/STACK:16777216` link arg in `build.rs` (GPUI debug builds overflow the default stack).

## Conventions

- Adding a `NoticeRecord` field requires updating `core/record.rs`, `storage/db.rs` (schema + columns), `storage/exporter.rs` and `ui/tables.rs`; CSV column order is fixed.
- Site constants (base URL, channel, notice-type codes, RSA key) live in `core/constants.rs`.
- Run `cargo check --all-targets` after changes; verify Windows-specific behavior when relevant. Summarize changed files and verification results.
