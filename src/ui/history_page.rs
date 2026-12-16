//! 历史记录页：任务列表、公告明细与操作按钮。

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    table::DataTable,
    v_flex,
};
use gpui_kit::*;

use super::app::AppView;
use super::widgets::{page_header, ComfortableButton as _};

impl AppView {
    pub(super) fn render_history_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (_, viewport_height) = super::app::page_viewport(window);
        let table_height = ((viewport_height - 226.0) / 2.0).max(140.0);
        let selected_label = match self.selected_history_task {
            Some(id) => format!("当前选中：任务 #{id}"),
            None => "请在上方任务列表中选择一个历史任务".to_string(),
        };

        let actions_row = h_flex()
            .w_full()
            .items_center()
            .gap_2()
            .child(
                Button::new("history-refresh")
                    .label("刷新")
                    .comfortable()
                    .icon(IconName::RefreshCw)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.refresh_history_button(window, cx)
                    })),
            )
            .child(
                Button::new("history-rerun")
                    .label("重新检索")
                    .comfortable()
                    .icon(IconName::Play)
                    .primary()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.rerun_selected_task(window, cx)
                    })),
            )
            .child(
                Button::new("history-export")
                    .label("导出 CSV")
                    .comfortable()
                    .icon(IconName::Download)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.export_selected_history(window, cx)
                    })),
            )
            .child(
                Button::new("history-delete")
                    .label("删除")
                    .comfortable()
                    .icon(IconName::Trash)
                    .danger()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.confirm_delete_selected(window, cx)
                    })),
            );

        let tasks_section = v_flex()
            .h(px(table_height))
            .w_full()
            .min_w_0()
            .gap_1()
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(cx.theme().muted_foreground)
                    .child("检索任务历史（SQLite 持久化，按 ID 倒序最多加载 200 条）"),
            )
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .min_w_0()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .overflow_hidden()
                    .child(DataTable::new(&self.tasks_table).stripe(true).bordered(true)),
            );

        let detail_section = v_flex()
            .h(px(table_height))
            .w_full()
            .min_w_0()
            .gap_1()
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(cx.theme().muted_foreground)
                            .child("公告明细（最多显示 5000 条）"),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(cx.theme().muted_foreground)
                            .child(selected_label),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .min_w_0()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .overflow_hidden()
                    .child(DataTable::new(&self.history_detail_table).stripe(true).bordered(true)),
            );

        v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .w_full()
            .p_4()
            .gap_3()
            .child(page_header(
                "历史记录",
                "检索任务与公告结果保存在 SQLite（data/app.db），可重新检索、导出或删除。",
                cx,
            ))
            .child(actions_row)
            .child(tasks_section)
            .child(detail_section)
    }
}
