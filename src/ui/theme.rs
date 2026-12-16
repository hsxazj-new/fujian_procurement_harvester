//! 应用设计 token：借鉴 Argus 的语义色板与排版尺度，在 gpui-component 默认主题之上统一覆写。
//!
//! 设计原则：
//! - 品牌强调色采用蓝色（浅色 #0067C0 / 深色 #4CC2FF），按钮与选中态更醒目；
//! - 中性色使用低饱和灰蓝，正文 ink / 次级 ink-2 / 淡描边 stroke 分层；
//! - 字号基准 14px、行高约 1.4，圆角 8px（与 Argus theme.json 一致）；

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;

/// 浅色色板（对应 Argus resources/theme.json 的 light token）。
fn light_palette() -> Palette {
    Palette {
        background: rgb(0xf3f3f3).into(),
        foreground: rgb(0x1b1c22).into(),
        primary: rgb(0x0067c0).into(),
        primary_hover: rgb(0x005aa8).into(),
        primary_active: rgb(0x004d91).into(),
        on_primary: rgb(0xffffff).into(),
        secondary: rgb(0xffffff).opacity(0.72).into(),
        muted: rgb(0xffffff).opacity(0.5).into(),
        muted_foreground: rgb(0x5b5f6d).into(),
        border: rgb(0x000000).opacity(0.09).into(),
        accent: rgb(0x000000).opacity(0.045).into(),
        control: rgb(0xffffff).into(),
        control_hover: rgb(0xf0f2f5).into(),
        control_active: rgb(0xe4e8ee).into(),
        control_border: rgb(0x000000).opacity(0.18).into(),
    }
}

/// 深色色板（对应 Argus resources/theme.json 的 dark token）。
fn dark_palette() -> Palette {
    Palette {
        background: rgb(0x202020).into(),
        foreground: rgb(0xf1f2f6).into(),
        primary: rgb(0x4cc2ff).into(),
        primary_hover: rgb(0x6bd0ff).into(),
        primary_active: rgb(0x88dcff).into(),
        on_primary: rgb(0x00213b).into(),
        secondary: rgb(0xffffff).opacity(0.06).into(),
        muted: rgb(0xffffff).opacity(0.035).into(),
        muted_foreground: rgb(0xa9adbb).into(),
        border: rgb(0xffffff).opacity(0.09).into(),
        accent: rgb(0xffffff).opacity(0.055).into(),
        control: rgb(0xffffff).opacity(0.10).into(),
        control_hover: rgb(0xffffff).opacity(0.16).into(),
        control_active: rgb(0xffffff).opacity(0.22).into(),
        control_border: rgb(0xffffff).opacity(0.22).into(),
    }
}

#[derive(Clone, Copy)]
struct Palette {
    background: Hsla,
    foreground: Hsla,
    primary: Hsla,
    primary_hover: Hsla,
    primary_active: Hsla,
    on_primary: Hsla,
    secondary: Hsla,
    muted: Hsla,
    muted_foreground: Hsla,
    border: Hsla,
    accent: Hsla,
    control: Hsla,
    control_hover: Hsla,
    control_active: Hsla,
    control_border: Hsla,
}

/// 在 `Theme::change` 之后调用：用设计 token 覆写当前主题的语义色与排版。
pub fn apply_design_tokens(cx: &mut App) {
    let mode = Theme::global(cx).mode;
    let p = if mode.is_dark() { dark_palette() } else { light_palette() };
    Theme::update(cx, |theme| {
        let mut tokens = theme.semantic_tokens();
        tokens.colors.background = p.background;
        tokens.colors.foreground = p.foreground;
        tokens.colors.surface = p.background;
        tokens.colors.surface_foreground = p.foreground;
        tokens.colors.primary = p.primary;
        tokens.colors.primary_foreground = p.on_primary;
        tokens.colors.secondary = p.secondary;
        tokens.colors.secondary_foreground = p.foreground;
        tokens.colors.muted = p.muted;
        tokens.colors.muted_foreground = p.muted_foreground;
        tokens.colors.accent = p.accent;
        tokens.colors.accent_foreground = p.foreground;
        tokens.colors.border = p.control_border;
        tokens.colors.input = p.control;
        tokens.colors.ring = p.primary;
        // 正文 14px / 小字 13px / 辅助 12px：按钮、输入框、表格与表单标签共用这套尺度。
        tokens.typography.md.size = px(14.);
        tokens.typography.md.line_height = px(20.);
        tokens.typography.sm.size = px(13.);
        tokens.typography.sm.line_height = px(18.);
        tokens.typography.xs.size = px(12.);
        tokens.typography.xs.line_height = px(16.);
        // 圆角 8px：标题栏图标、卡片、正文容器与表格容器共用同一尺度。
        tokens.radius.md = px(8.);
        tokens.radius.lg = px(8.);
        tokens.radius.sm = px(5.);
        theme.apply_semantic_tokens(&tokens);
        theme.colors.table = p.muted.opacity(0.0);
        theme.colors.table_head = p.muted.opacity(0.0);
        theme.colors.table_even = p.muted.opacity(0.0);
        theme.colors.table_head_foreground = p.muted_foreground;
        theme.colors.table_hover = p.accent;
        theme.colors.table_row_border = p.border.opacity(0.6);
        theme.colors.table_active = p.primary.opacity(0.18);
        theme.colors.list_hover = p.accent;
        theme.colors.group_box = p.muted;
        theme.colors.link = p.primary;
        theme.colors.button = p.control;
        theme.colors.button_hover = p.control_hover;
        theme.colors.button_active = p.control_active;
        theme.colors.button_foreground = p.foreground;
        theme.colors.button_primary = p.primary;
        theme.colors.button_primary_hover = p.primary_hover;
        theme.colors.button_primary_active = p.primary_active;
        theme.colors.button_primary_foreground = p.on_primary;
        theme.colors.primary_hover = p.primary_hover;
        theme.colors.primary_active = p.primary_active;
    });
}

/// 启动时初始化主题流程：先切到目标模式，再应用设计 token。
pub fn init_theme(mode: ThemeMode, cx: &mut App) {
    Theme::change(mode, None, cx);
    apply_design_tokens(cx);
}
