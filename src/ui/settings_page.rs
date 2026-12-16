//! 设置页：重试次数、导出目录、窗口材质开关与主题。

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    scroll::ScrollableElement as _,
    switch::Switch,
    v_flex,
};
use gpui_kit::*;

use crate::core::constants::MAX_PAGE_SIZE;

use super::app::AppView;
use super::widgets::{
    card, form_field, hint, option_button, page_header, ComfortableButton as _,
};

impl AppView {
    pub(super) fn render_settings_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let material = self.material;
        let (_, viewport_height) = super::app::page_viewport(window);
        let scroll_height = (viewport_height - 142.0).max(220.0);

        let retry_field = form_field(
            "验证码重试次数",
            cx,
            v_flex()
                .gap_1()
                .child(Input::new(&self.settings_retry).w(px(140.)))
                .child(hint("范围 1–20；每次重试都会刷新验证码。", cx)),
        );

        let page_size_field = form_field(
            "每页条数",
            cx,
            v_flex()
                .gap_1()
                .child(Input::new(&self.settings_page_size).w(px(140.)))
                .child(hint(
                    format!("范围 1–{MAX_PAGE_SIZE}；检索时每页抓取的公告条数。"),
                    cx,
                )),
        );

        let export_dir_field = form_field(
            "默认导出目录",
            cx,
            h_flex()
                .gap_2()
                .items_center()
                .w_full()
                .child(Input::new(&self.settings_export_dir).flex_1().min_w_0())
                .child(
                    Button::new("settings-browse")
                        .label("浏览…")
                        .comfortable()
                        .icon(IconName::FolderOpen)
                        .on_click(
                            cx.listener(|this, _, window, cx| this.browse_export_dir(window, cx)),
                        ),
                ),
        );

        let effect_field = form_field(
            "窗口背景特效",
            cx,
            v_flex()
                .gap_1()
                .child(
                    Switch::new("settings-effect")
                        .checked(self.settings_effect)
                        .label("启用（仅 Windows 11 22H2+ 使用 Mica；其他系统与失败时使用不透明背景）")
                        .on_change(cx.listener(|this, checked: &bool, _window, cx| {
                            this.settings_effect = *checked;
                            cx.notify();
                        })),
                )
                .child(hint(
                    "不会使用亚克力作为回退；Windows 10、Windows 11 21H2 及 Mica 初始化失败时均为不透明背景。",
                    cx,
                )),
        );

        let theme_buttons = h_flex().gap_1().children(
            [("跟随系统", "auto"), ("浅色", "light"), ("深色", "dark")].map(|(label, value)| {
                let selected = self.settings_theme_choice == value;
                let value = value.to_string();
                option_button(format!("theme-{value}"), label, selected).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.settings_theme_choice = value.clone();
                        cx.notify();
                    },
                ))
            }),
        );
        let theme_field = form_field("主题", cx, theme_buttons);

        let form_card = card(material, cx)
            .gap_3()
            .child(retry_field)
            .child(page_size_field)
            .child(export_dir_field)
            .child(effect_field)
            .child(theme_field);

        let button_row = h_flex()
            .gap_2()
            .items_center()
            .child(
                Button::new("settings-save")
                    .label("保存设置")
                    .comfortable()
                    .icon(IconName::Save)
                    .primary()
                    .on_click(
                        cx.listener(|this, _, window, cx| this.save_settings_form(window, cx)),
                    ),
            )
            .child(
                Button::new("settings-open-data")
                    .label("打开数据目录")
                    .comfortable()
                    .icon(IconName::FolderOpen)
                    .on_click(cx.listener(|this, _, window, cx| this.open_data_dir(window, cx))),
            )
            .child(
                Button::new("settings-open-logs")
                    .label("打开日志目录")
                    .comfortable()
                    .icon(IconName::FileText)
                    .on_click(cx.listener(|this, _, window, cx| this.open_log_dir(window, cx))),
            )
            .child(
                hint(
                    format!("配置文件：{}", self.paths.config_path().display()),
                    cx,
                )
                .flex_1()
                .min_w_0(),
            );

        v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .w_full()
            .p_4()
            .gap_3()
            .child(page_header(
                "设置",
                "配置保存在 data/settings.json，兼容旧版数据格式。",
                cx,
            ))
            .child(
                div()
                    .id("settings-scroll")
                    .h(px(scroll_height))
                    .flex_none()
                    .w_full()
                    .overflow_y_scrollbar()
                    .child(v_flex().gap_3().pb_2().child(form_card)),
            )
            .child(button_row)
    }
}
