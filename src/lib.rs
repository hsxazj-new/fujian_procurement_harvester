//! 福建省政府采购网招投标公告采集器 —— 核心库。
//!
//! 原生 Rust 实现；GUI 使用 GPUI Kit，CLI 为控制台程序。

pub mod cli;
pub mod core;
pub mod error;
pub mod platform;
pub mod services;
pub mod storage;
#[cfg(feature = "gui")]
pub mod ui;

pub use cli::run_cli;
