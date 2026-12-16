//! 检索页渲染：表单、操作按钮、进度与结果表格。

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    h_flex,
    input::{Input, Textarea},
    popover::Popover,
    progress::Progress,
    table::DataTable,
    v_flex,
};
use gpui_kit::*;

use crate::core::constants::{NOTICE_TYPE_OPTIONS, notice_type_option};
use crate::core::keywords::parse_search_conditions;

use super::app::AppView;
use super::tables::NOTICE_HEADERS;
use super::widgets::{
    ComfortableButton as _, card, card_title, form_field, hint, option_button, page_header,
};

/// 关键词输入框下方的固定说明。
const KEYWORD_HINT_DETAIL: &str = "换行/逗号/顿号分隔；单独一行「采购单位：名称」可按采购单位检索";

impl AppView {
    pub(super) fn render_search_page(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let material = self.material;
        let criteria_collapsed = self.search_criteria_collapsed;
        let column_visibility = self.notice_column_visibility;
        let conditions = parse_search_conditions(&self.keywords.read(cx).value());
        let keyword_count = conditions.keywords.len();
        let mut keyword_hint = format!("已识别 {keyword_count} 个关键词");
        if conditions.purchaser.is_empty() {
            keyword_hint.push_str(" · ");
            keyword_hint.push_str(KEYWORD_HINT_DETAIL);
        } else {
            keyword_hint.push_str(" · 采购单位：");
            keyword_hint.push_str(&conditions.purchaser);
            if keyword_count == 0 {
                keyword_hint.push_str("（仅按采购单位检索）");
            }
        }
        let criteria_summary = if conditions.purchaser.is_empty() {
            format!("{keyword_count} 个关键词")
        } else {
            format!(
                "{keyword_count} 个关键词 · 采购单位：{}",
                conditions.purchaser
            )
        };
        let running = self.running;
        let progress_percent = if self.progress_total == 0 {
            0.0
        } else {
            (self.progress_done as f32 * 100.0 / self.progress_total as f32).min(100.0)
        };
        let progress_label = format!(
            "{} / {} 个检索条件",
            self.progress_done, self.progress_total
        );
        let show_progress = running || self.progress_total > 0;
        let status_text = self.status_text.clone();

        // ---- 检索条件卡片 ----
        // 关键词输入框高度由 TextareaState 的 auto_grow 控制：空闲 1 行、聚焦展开、随内容增长。
        let keyword_field = v_flex()
            .gap_1()
            .w_full()
            .min_w_0()
            .child(Textarea::new(&self.keywords).w_full())
            .child(hint(keyword_hint, cx));

        let nature_buttons =
            h_flex()
                .gap_1()
                .children(
                    [("服务", "3"), ("货物", "1"), ("工程", "2")].map(|(label, value)| {
                        let selected = self.purchase_nature == value;
                        let value = value.to_string();
                        option_button(format!("nature-{value}"), label, selected).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.purchase_nature = value.clone();
                                cx.notify();
                            }),
                        )
                    }),
                );

        let date_range = h_flex()
            .gap_2()
            .items_center()
            .child(Input::new(&self.start_date).w(px(128.)))
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(cx.theme().muted_foreground)
                    .child("至"),
            )
            .child(Input::new(&self.end_date).w(px(128.)));

        // 公告类型直接使用站点字典的中文名称；旧任务如带有字典之外的编码，则保留为一个历史条件选项。
        let mut notice_buttons: Vec<AnyElement> = Vec::new();
        for (index, option) in NOTICE_TYPE_OPTIONS.iter().enumerate() {
            let selected = self.notice_type == option.code;
            let code = option.code.to_string();
            notice_buttons.push(
                option_button(format!("notice-{index}"), option.label, selected)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.notice_type = code.clone();
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        if notice_type_option(&self.notice_type).is_none() {
            let code = self.notice_type.clone();
            notice_buttons.push(
                option_button("notice-legacy", "历史任务条件", true)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.notice_type = code.clone();
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }

        // 次要条件：固定宽度的发布时间与采购品目，公告类型占满剩余宽度并自动换行。
        let filter_row = h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .items_start()
            .gap_3()
            .child(form_field("发布时间", cx, date_range).flex_none())
            .child(form_field("采购品目", cx, nature_buttons).flex_none())
            .child(
                form_field(
                    "公告类型",
                    cx,
                    h_flex().gap_1().flex_wrap().children(notice_buttons),
                )
                .flex_1()
                .min_w(px(320.)),
            );

        let criteria_toggle = Button::new("search-criteria-toggle")
            .label(if criteria_collapsed {
                "展开条件"
            } else {
                "收起条件"
            })
            .icon(if criteria_collapsed {
                IconName::ChevronDown
            } else {
                IconName::ChevronUp
            })
            .ghost()
            .comfortable()
            .tooltip(if criteria_collapsed {
                "展开检索条件表单"
            } else {
                "收起检索条件表单，给结果表格更多空间"
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.search_criteria_collapsed = !this.search_criteria_collapsed;
                cx.notify();
            }));
        let mut criteria_header = h_flex()
            .w_full()
            .min_w_0()
            .items_center()
            .gap_2()
            .child(card_title("检索条件", cx))
            .child(div().flex_1());
        if criteria_collapsed {
            criteria_header = criteria_header.child(hint(criteria_summary, cx).min_w_0());
        }
        let criteria_header = criteria_header.child(criteria_toggle);

        let mut form_card = card(material, cx).child(criteria_header);
        if !criteria_collapsed {
            form_card = form_card
                .child(form_field("关键词", cx, keyword_field).w_full().min_w_0())
                .child(filter_row);
        }

        // 选择列：弹层内勾选需要显示的公告结果表列。
        let column_view = cx.entity();
        let column_selector = Popover::new("notice-column-select")
            .trigger(
                Button::new("notice-column-select-trigger")
                    .label("选择列")
                    .icon(IconName::Table2)
                    .comfortable(),
            )
            .content(move |_, _, _| {
                let column_view = column_view.clone();
                v_flex()
                    .gap_1()
                    .min_w(px(140.))
                    .children(NOTICE_HEADERS.iter().enumerate().map(|(index, label)| {
                        let column_view = column_view.clone();
                        Checkbox::new(format!("notice-column-{index}"))
                            .label(*label)
                            .checked(column_visibility[index])
                            .on_change(move |checked, _window, cx| {
                                let visible = *checked;
                                column_view.update(cx, |this, cx| {
                                    this.set_notice_column_visible(index, visible, cx);
                                });
                            })
                    }))
            });

        // ---- 操作栏：按钮 + 状态 + 紧凑进度（有进度数据时才显示） ----
        let mut toolbar = h_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .items_center()
            .child(
                Button::new("search-run")
                    .label("开始检索")
                    .comfortable()
                    .icon(IconName::Play)
                    .primary()
                    .disabled(running)
                    .on_click(cx.listener(|this, _, window, cx| this.start_search(window, cx))),
            )
            .child(
                Button::new("search-stop")
                    .label("停止")
                    .comfortable()
                    .icon(IconName::CircleStop)
                    .disabled(!running)
                    .on_click(cx.listener(|this, _, window, cx| this.stop_search(window, cx))),
            )
            .child(
                Button::new("search-export")
                    .label("导出 CSV")
                    .comfortable()
                    .icon(IconName::Download)
                    .disabled(running)
                    .on_click(
                        cx.listener(|this, _, window, cx| this.export_current_task(window, cx)),
                    ),
            )
            .child(column_selector)
            .child(div().flex_1())
            .child(
                div()
                    .min_w_0()
                    .text_size(px(13.))
                    .text_color(cx.theme().muted_foreground)
                    .child(status_text),
            );
        if show_progress {
            toolbar = toolbar
                .child(
                    div().w(px(160.)).flex_none().child(
                        Progress::new("search-progress")
                            .value(progress_percent)
                            .w_full(),
                    ),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(13.))
                        .text_color(cx.theme().muted_foreground)
                        .child(progress_label),
                );
        }

        let results = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .min_w_0()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .overflow_hidden()
            .child(
                DataTable::new(&self.notices_table)
                    .stripe(true)
                    .bordered(true),
            );

        v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .w_full()
            .p_4()
            .gap_3()
            .child(page_header(
                "检索",
                "按标题关键词检索福建省政府采购网公告，也可单独一行填写「采购单位：名称」按采购单位筛选；多个关键词逐个检索、合并去重。",
                cx,
            ))
            .child(form_card)
            .child(toolbar)
            .child(results)
            .child(self.render_pager(running, cx))
    }

    fn render_pager(&self, running: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let current_page = self.current_page.max(1);
        let total_pages = self.total_pages.max(1);
        let can_page = !running && self.last_search_values.is_some();
        let mut controls: Vec<AnyElement> = Vec::new();
        controls.push(
            Button::new("pager-prev")
                .label("上一页")
                .ghost()
                .disabled(!can_page || current_page <= 1)
                .on_click(cx.listener(|this, _, window, cx| {
                    let page = this.current_page - 1;
                    this.go_to_page(page, window, cx);
                }))
                .into_any_element(),
        );
        for item in pager_items(current_page, total_pages) {
            match item {
                Some(page) => {
                    let label = page.to_string();
                    let button = Button::new(format!("pager-page-{page}"));
                    let button = if page == current_page {
                        button.primary()
                    } else {
                        button.ghost()
                    };
                    controls.push(
                        button
                            .label(label)
                            .disabled(!can_page)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.go_to_page(page, window, cx);
                            }))
                            .into_any_element(),
                    );
                }
                None => {
                    controls.push(
                        div()
                            .px_1()
                            .text_color(cx.theme().muted_foreground)
                            .child("…")
                            .into_any_element(),
                    );
                }
            }
        }
        controls.push(
            Button::new("pager-next")
                .label("下一页")
                .ghost()
                .disabled(!can_page || current_page >= total_pages)
                .on_click(cx.listener(|this, _, window, cx| {
                    let page = this.current_page + 1;
                    this.go_to_page(page, window, cx);
                }))
                .into_any_element(),
        );
        h_flex()
            .w_full()
            .flex_none()
            .items_center()
            .justify_between()
            .px_3()
            .py_2()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("第 {current_page} / {total_pages} 页")),
            )
            .child(h_flex().gap_1().items_center().children(controls))
    }
}

/// 生成页码选择器条目；`None` 表示省略号。最多显示 7 个页码。
fn pager_items(current: i64, total: i64) -> Vec<Option<i64>> {
    if total <= 7 {
        return (1..=total).map(Some).collect();
    }
    let mut items = vec![Some(1)];
    let start = (current - 2).max(2);
    let end = (current + 2).min(total - 1);
    if start > 2 {
        items.push(None);
    }
    for page in start..=end {
        items.push(Some(page));
    }
    if end < total - 1 {
        items.push(None);
    }
    items.push(Some(total));
    items
}
