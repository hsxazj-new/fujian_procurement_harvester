//! 统一界面样式辅助：卡片、侧栏/页面背景、字段标签、分段按钮。
//! 背景色取自应用设计 token（见 theme.rs），与 Argus 的 layer/control 分层一致。

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Theme};
use gpui_kit::*;

use crate::platform::MaterialMode;

/// 操作按钮统一尺寸。
pub trait ComfortableButton: Sized {
    fn comfortable(self) -> Self;
}

impl ComfortableButton for Button {
    fn comfortable(self) -> Self {
        self.large().h(px(34.))
    }
}

/// 主内容区的根背景：Mica 生效时透明（透出 DWM 材质），否则使用主题不透明背景。
pub fn page_background(material: MaterialMode, cx: &App) -> Hsla {
    if material.is_mica() {
        cx.theme().background.opacity(0.0)
    } else {
        cx.theme().background
    }
}

/// 卡片/面板背景：使用语义 layer token（浅色半透明白、深色 3.5% 白），Mica 下更透以保留材质。
pub fn panel_background(material: MaterialMode, cx: &App) -> Hsla {
    if material.is_mica() {
        cx.theme().muted.opacity(0.72)
    } else {
        cx.theme().muted
    }
}

/// 侧栏背景。
pub fn sidebar_background(material: MaterialMode, cx: &App) -> Hsla {
    if material.is_mica() {
        cx.theme().sidebar.opacity(0.78)
    } else {
        cx.theme().sidebar
    }
}

/// 正文大容器背景：浅色保持淡 layer，深色与侧栏一致；Mica 下保留对应的透明度以透出材质。
pub fn body_container_background(material: MaterialMode, cx: &App) -> Hsla {
    if Theme::global(cx).mode.is_dark() {
        return sidebar_background(material, cx);
    }
    if material.is_mica() {
        cx.theme().muted.opacity(0.45)
    } else {
        cx.theme().muted
    }
}

/// 标准卡片容器（Mica 感知）。
pub fn card(material: MaterialMode, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(panel_background(material, cx))
}

/// 页面标题与说明。
pub fn page_header(title: &str, subtitle: &str, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .child(
            div()
            .text_size(px(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().foreground)
                .child(title.to_string()),
        )
        .child(
            div()
                .text_size(px(14.))
                .text_color(cx.theme().muted_foreground)
                .child(subtitle.to_string()),
        )
}

/// 表单字段标签。
pub fn field_label(label: &str, cx: &App) -> Div {
    div()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.theme().muted_foreground)
        .child(label.to_string())
}

/// 标签 + 控件的纵向字段。
pub fn form_field(label: &str, cx: &App, child: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(field_label(label, cx))
        .child(child)
}

/// 说明文字。
pub fn hint(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(px(12.5))
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// 卡片小标题。
pub fn card_title(text: &str, cx: &App) -> Div {
    div()
        .text_size(px(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().foreground)
        .child(text.to_string())
}

/// 分段选择按钮：选中时主色，未选中时幽灵样式。
pub fn option_button(
    id: impl Into<ElementId>,
    label: &str,
    selected: bool,
) -> Button {
    let button = Button::new(id).label(label.to_string()).large().h(px(30.));
    if selected {
        button.primary()
    } else {
        button.ghost()
    }
}
