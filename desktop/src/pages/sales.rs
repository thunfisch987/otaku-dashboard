use gpui_kit::component::Disableable as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, IntoElement, ParentElement, Styled, Window, div, px};
use serde_json::json;

use crate::app::{AppRoot, NoticeKind};
use crate::core::export::write_csv;
use crate::core::format::{
    add_days_input, cents_from_amount, csv_row, day_range_ms, eur, fmt_csv_datetime, fmt_short_day,
    fmt_time, parse_day, today_input,
};
use crate::core::models::Sale;
use crate::core::{CoreError, CoreResult};
use crate::pages::{LoadView, load_view};
use crate::ui::input::{TextInput, input_view, new_input};
use crate::ui::theme::*;
use crate::ui::widgets::*;

pub struct SalesState {
    pub day_input: Entity<TextInput>,
    pub day: String,
    pub sales: Vec<Sale>,
    pub loading: bool,
    pub loaded_once: bool,
    pub error: Option<String>,
    pub exporting: bool,
    pub pending_revert: Option<Sale>,
    pub reverting: bool,
    pub revert_error: Option<String>,
    pub request_seq: u64,
}

impl SalesState {
    pub fn new(cx: &mut Context<AppRoot>, window: &mut Window) -> Self {
        let today = today_input();
        let day_input = new_input(cx, window, "YYYY-MM-DD", &today);
        Self {
            day_input,
            day: today,
            sales: Vec::new(),
            loading: false,
            loaded_once: false,
            error: None,
            exporting: false,
            pending_revert: None,
            reverting: false,
            revert_error: None,
            request_seq: 0,
        }
    }
}

pub fn sales_csv(sales: &[Sale]) -> String {
    let headers = [
        "Time",
        "Sale ID",
        "Operator",
        "Helper",
        "Product",
        "Quantity",
        "Unit price",
        "Line total",
        "Sale total",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect::<Vec<_>>();
    let mut lines = vec![csv_row(&headers)];
    for sale in sales {
        let time = fmt_time(sale.timestamp.round() as i64);
        let helper = if sale.is_helper { "Yes" } else { "No" };
        let sale_total = eur(sale.total_cents());
        for (index, item) in sale.items.iter().enumerate() {
            // Sale-level fields belong to the sale, not each product line, so they
            // are written once on the first row to keep column sums accurate and
            // match the web export.
            let is_first = index == 0;
            let row_helper = if is_first { helper } else { "" };
            let row_sale_total = if is_first {
                sale_total.clone()
            } else {
                String::new()
            };
            lines.push(csv_row(&[
                time.clone(),
                sale.id.clone(),
                sale.operator_name.clone(),
                row_helper.to_string(),
                item.product_name.clone(),
                item.quantity.to_string(),
                eur(item.unit_cents()),
                eur(item.total_cents()),
                row_sale_total,
            ]));
        }
    }
    lines.join("\r\n")
}

impl AppRoot {
    pub fn load_sales(&mut self, cx: &mut Context<Self>, silent: bool) {
        if silent && self.sales.loading {
            return;
        }
        self.sales.request_seq = self.sales.request_seq.wrapping_add(1);
        let seq = self.sales.request_seq;
        self.sales.loading = true;
        if !silent {
            self.sales.error = None;
        }
        cx.notify();
        let day = self.sales.day.clone();
        let client = self.client.clone();
        self.spawn_session_task(
            cx,
            move || -> CoreResult<Vec<Sale>> {
                let date = parse_day(&day).map_err(CoreError::rejected)?;
                let (start, end) = day_range_ms(date).map_err(CoreError::rejected)?;
                client.fetch_sales_for_range(start, end)
            },
            move |this, result, cx| {
                // A newer request (for example after switching days) owns the
                // state now; discard this stale response.
                if this.sales.request_seq != seq {
                    return;
                }
                this.sales.loading = false;
                match result {
                    Ok(sales) => {
                        this.sales.sales = sales;
                        this.sales.loaded_once = true;
                        this.sales.error = None;
                    }
                    Err(error) => {
                        if error.is_auth() {
                            this.on_auth_expired(cx);
                        } else {
                            this.sales.error = Some(error.message);
                        }
                    }
                }
            },
        );
    }

    pub fn sales_apply_day(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sales.reverting {
            return;
        }
        let raw = self.sales.day_input.read(cx).value();
        match parse_day(&raw) {
            Ok(date) => {
                self.sales.day = date.format("%Y-%m-%d").to_string();
                self.sales.sales.clear();
                self.sales.loaded_once = false;
                self.sales.error = None;
                self.sales.pending_revert = None;
                self.sales.revert_error = None;
                self.load_sales(cx, false);
            }
            Err(message) => self.notify(message, NoticeKind::Warning, cx),
        }
    }

    fn sales_set_day(&mut self, day: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.sales.reverting {
            return;
        }
        self.sales.day = day.clone();
        self.sales.sales.clear();
        self.sales.loaded_once = false;
        self.sales.error = None;
        self.sales.pending_revert = None;
        self.sales.revert_error = None;
        self.sales
            .day_input
            .update(cx, |input, cx| input.set_value(day, window, cx));
        self.load_sales(cx, false);
    }

    pub fn sales_prev_day(
        &mut self,
        _: &gpui_kit::ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let day = add_days_input(&self.sales.day, -1);
        self.sales_set_day(day, window, cx);
    }

    pub fn sales_next_day(
        &mut self,
        _: &gpui_kit::ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let day = add_days_input(&self.sales.day, 1);
        self.sales_set_day(day, window, cx);
    }

    pub fn sales_today(
        &mut self,
        _: &gpui_kit::ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let day = today_input();
        self.sales_set_day(day, window, cx);
    }

    pub fn sales_refresh(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sales.reverting {
            return;
        }
        self.load_sales(cx, false);
    }

    pub fn sales_export(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sales.exporting {
            return;
        }
        if self.sales.loading {
            self.notify(
                "Sales are still loading. Try exporting again once they finish.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        if self.sales.error.is_some() {
            self.notify(
                if self.sales.loaded_once {
                    "Sales records could not be refreshed. Refresh and try again before exporting."
                } else {
                    "Sales records could not be loaded. Refresh and try again before exporting."
                },
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        if !self.sales.loaded_once {
            self.notify(
                "Sales records have not loaded yet. Refresh and try again.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        if self.sales.sales.is_empty() {
            self.notify(
                "No sales recorded for that day to export.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        let csv = sales_csv(&self.sales.sales);
        let filename = format!("sales-{}.csv", self.sales.day);
        self.sales.exporting = true;
        cx.notify();
        self.spawn_session_task(
            cx,
            move || write_csv(&filename, &csv),
            |this, result, cx| {
                this.sales.exporting = false;
                match result {
                    Ok(path) => this.notify(
                        format!("Sales CSV saved to {}", path.display()),
                        NoticeKind::Success,
                        cx,
                    ),
                    Err(error) => this.notify(error.message, NoticeKind::Error, cx),
                }
            },
        );
    }

    pub fn sales_ask_revert(
        &mut self,
        sale: Sale,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sales.reverting || self.sales.pending_revert.is_some() {
            return;
        }
        self.sales.pending_revert = Some(sale);
        self.sales.revert_error = None;
        self.sales.reverting = false;
        cx.notify();
    }

    pub fn sales_cancel_revert(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sales.reverting {
            self.notify(
                "Wait for the revert to finish before closing.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        self.sales.pending_revert = None;
        self.sales.revert_error = None;
        cx.notify();
    }

    pub fn sales_confirm_revert(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sales.reverting {
            return;
        }
        let Some(sale) = self.sales.pending_revert.clone() else {
            return;
        };
        self.sales.reverting = true;
        self.sales.revert_error = None;
        cx.notify();
        let client = self.client.clone();
        let sale_id = sale.id.clone();
        let request_sale_id = sale_id.clone();
        self.spawn_session_task(
            cx,
            move || {
                client.mutate::<serde_json::Value>(
                    "transactions:revertSale",
                    json!({ "saleId": request_sale_id }),
                )
            },
            move |this, result, cx| {
                this.sales.reverting = false;
                match result {
                    Ok(_) => {
                        if this
                            .sales
                            .pending_revert
                            .as_ref()
                            .is_some_and(|pending| pending.id == sale_id)
                        {
                            this.sales.pending_revert = None;
                            this.sales.revert_error = None;
                        }
                        this.notify(
                            "Sale reverted. Its items were removed and the stock was restored to inventory.",
                            NoticeKind::Success,
                            cx,
                        );
                        this.load_sales(cx, true);
                    }
                    Err(error) => {
                        if error.is_auth() {
                            this.on_auth_expired(cx);
                        } else if this
                            .sales
                            .pending_revert
                            .as_ref()
                            .is_some_and(|pending| pending.id == sale_id)
                        {
                            this.sales.revert_error = Some(error.message);
                        } else {
                            this.notify(
                                format!("Could not revert sale {sale_id}: {}", error.message),
                                NoticeKind::Error,
                                cx,
                            );
                        }
                    }
                }
            },
        );
    }
}

pub fn render_sales(this: &mut AppRoot, cx: &mut Context<AppRoot>) -> AnyElement {
    let loaded = this.sales.loaded_once;
    let error = this.sales.error.clone();
    let view = load_view(loaded, error.is_some());
    let exporting = this.sales.exporting;
    let loading = this.sales.loading;
    let day = this.sales.day.clone();
    let day_label = parse_day(&day)
        .map(fmt_short_day)
        .unwrap_or_else(|_| day.clone());
    let sales = this.sales.sales.clone();
    let total_cents: i64 = sales.iter().map(|s| s.total_cents()).sum();
    let items_sold: i64 = sales.iter().map(|s| s.item_quantity()).sum();
    let pending_revert = this.sales.pending_revert.clone();
    let reverting = this.sales.reverting;
    let revert_error = this.sales.revert_error.clone();

    let mut page = div()
        .id("sales-scroll")
        .size_full()
        .overflow_y_scrollbar()
        .flex()
        .flex_col()
        .gap(px(14.))
        .p(px(28.));

    let mut day_controls = div()
        .flex()
        .flex_row()
        .items_end()
        .gap(px(6.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.))
                .w(px(132.))
                .child(label("Day (YYYY-MM-DD)"))
                .child(input_view(&this.sales.day_input)),
        )
        .child(
            button("sales-apply", "Apply", BtnKind::Default, BtnSize::Md)
                .on_click(cx.listener(AppRoot::sales_apply_day)),
        )
        .child(
            button("sales-prev", "‹", BtnKind::Default, BtnSize::Md)
                .on_click(cx.listener(AppRoot::sales_prev_day)),
        )
        .child(
            button("sales-next", "›", BtnKind::Default, BtnSize::Md)
                .on_click(cx.listener(AppRoot::sales_next_day)),
        )
        .child(
            yellow_button("sales-today", "Today", BtnSize::Md, cx)
                .on_click(cx.listener(AppRoot::sales_today)),
        );
    let can_export = loaded && !loading && error.is_none() && !sales.is_empty() && !exporting;
    let mut export_btn = primary_button(
        "sales-export",
        if exporting {
            "Generating CSV…"
        } else {
            "Download CSV"
        },
        BtnSize::Md,
        cx,
    )
    .disabled(!can_export)
    .on_click(cx.listener(AppRoot::sales_export));
    if !can_export {
        export_btn = export_btn.opacity(0.45);
    }
    day_controls = day_controls.child(export_btn).child(
        button("sales-refresh", "Refresh", BtnKind::Ghost, BtnSize::Md)
            .on_click(cx.listener(AppRoot::sales_refresh)),
    );

    page = page.child(
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(12.))
            .child(page_heading(
                "THE BOOKS · SALES RECORDS",
                "Sales records",
                "Review completed checkouts, download the day’s reconciliation CSV, or revert a sale to restore its stock.",
            ))
            .child(day_controls),
    );

    if let Some(error) = &error {
        let (title, detail) = if loaded {
            (
                "Sales records could not be refreshed",
                format!("Showing the last loaded records. {error}"),
            )
        } else {
            ("Sales records could not be loaded", error.clone())
        };
        page = page.child(banner("error", title, Some(&detail)));
    }

    if view != LoadView::Ready {
        if view == LoadView::Loading {
            page = page.child(
                ticket().p(px(28.)).items_center().child(
                    div()
                        .font_family(mono())
                        .text_size(px(13.))
                        .text_color(ink_2())
                        .child(format!("Loading sales records for {day_label}…")),
                ),
            );
        }
        return page.into_any_element();
    }

    if sales.is_empty() {
        page = page.child(div().flex().flex_col().gap(px(10.)).child(empty_state(
            "▤",
            &format!("No sales recorded for {day}"),
            "Completed checkouts for the selected day in Europe/Berlin appear here.",
        )));
    } else {
        page = page.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(22.))
                .px(px(14.))
                .py(px(10.))
                .bg(yellow_soft())
                .border_1()
                .border_color(border())
                .rounded(rd(10.))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(4.))
                        .child(mono_text("SALES:", 11., ink_2()))
                        .child(bold_text(sales.len().to_string(), 15., ink())),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(4.))
                        .child(mono_text("ITEMS SOLD:", 11., ink_2()))
                        .child(bold_text(items_sold.to_string(), 15., ink())),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(4.))
                        .child(mono_text("TOTAL:", 11., ink_2()))
                        .child(bold_text(eur(total_cents), 15., ink())),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .justify_end()
                        .font_family(mono())
                        .text_size(px(11.))
                        .text_color(ink_2())
                        .child(format!("{day_label} · Europe/Berlin")),
                ),
        );

        let mut list = div().flex().flex_col().gap(px(10.));
        for (index, sale) in sales.iter().enumerate() {
            let items_summary = sale
                .items
                .iter()
                .map(|item| format!("{} × {}", item.product_name, item.quantity))
                .collect::<Vec<_>>()
                .join(", ");
            let helper_bg = if sale.is_helper {
                yellow_soft()
            } else {
                paper()
            };
            let sale_for_revert = sale.clone();
            let mut card = ticket().p(px(14.)).gap(px(8.)).child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(12.))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .justify_center()
                                    .w(px(62.))
                                    .py(px(6.))
                                    .bg(paper())
                                    .border_1()
                                    .border_color(border())
                                    .rounded(rd(8.))
                                    .child(
                                        div()
                                            .font_family(mono())
                                            .font_weight(MEDIUM)
                                            .text_size(px(16.))
                                            .text_color(ink())
                                            .child(fmt_time(sale.timestamp.round() as i64)),
                                    )
                                    .child(
                                        div()
                                            .font_family(mono())
                                            .text_size(px(9.))
                                            .text_color(muted())
                                            .child(format!("#{:02}", index + 1)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(bold_text(sale.operator_name.clone(), 16., ink()))
                                    .child(
                                        div()
                                            .font_family(mono())
                                            .text_size(px(9.))
                                            .text_color(muted())
                                            .child(sale.id.clone()),
                                    )
                                    .child(badge(
                                        sale.helper_label().to_uppercase(),
                                        helper_bg,
                                        ink(),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(12.))
                            .child(bold_text(eur(sale.total_cents()), 24., ink()))
                            .child(
                                danger_button(
                                    format!("sales-revert-{}", sale.id),
                                    "Revert",
                                    BtnSize::Sm,
                                    cx,
                                )
                                .on_click(cx.listener(
                                    move |this, ev, window, cx| {
                                        this.sales_ask_revert(
                                            sale_for_revert.clone(),
                                            ev,
                                            window,
                                            cx,
                                        )
                                    },
                                )),
                            ),
                    ),
            );
            let mut items_box = div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .px(px(12.))
                .py(px(8.))
                .bg(paper())
                .border_1()
                .border_color(ink().opacity(0.25))
                .rounded(rd(8.));
            for item in &sale.items {
                items_box = items_box.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .text_size(px(13.))
                        .text_color(ink())
                        .child(
                            div()
                                .font_weight(SEMIBOLD)
                                .child(format!("{} × {}", item.product_name, item.quantity)),
                        )
                        .child(
                            div()
                                .font_family(mono())
                                .text_size(px(11.))
                                .text_color(ink_2())
                                .child(format!(
                                    "{} each · {}",
                                    eur(item.unit_cents()),
                                    eur(item.total_cents())
                                )),
                        ),
                );
            }
            card = card.child(items_box).child(
                div()
                    .text_size(px(11.))
                    .text_color(muted())
                    .child(format!("Items: {items_summary}")),
            );
            list = list.child(card);
        }
        page = page.child(list);
    }

    if let Some(sale) = pending_revert {
        let items_summary = sale
            .items
            .iter()
            .map(|item| format!("{} × {}", item.product_name, item.quantity))
            .collect::<Vec<_>>()
            .join(", ");
        let mut modal = ticket()
            .w(px(600.))
            .max_h_full()
            .h_auto()
            .overflow_y_scrollbar()
            .p(px(24.))
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .flex_1()
                            .min_w(px(0.))
                            .child(bold_text("Revert sale", 24., ink()))
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .text_color(ink_2())
                                    .child(format!(
                                        "This deletes sale {} ({}), removes its items, and restores this stock to inventory: {}.",
                                        sale.id,
                                        eur(sale.total_cents()),
                                        items_summary
                                    )),
                            ),
                    )
                    .child(
                        button("sales-revert-x", "×", BtnKind::Ghost, BtnSize::Sm)
                            .when(reverting, |d| d.opacity(0.45))
                            .on_click(cx.listener(AppRoot::sales_cancel_revert)),
                    ),
            );
        if let Some(error) = revert_error {
            modal = modal.child(banner("error", "Could not revert the sale", Some(&error)));
        }
        modal = modal
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(muted())
                    .child("The sale, its line items, and its totals are removed from the records. Stock is added back to each product. This cannot be undone."),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("sales-revert-cancel", "Cancel", BtnKind::Ghost, BtnSize::Md)
                            .when(reverting, |d| d.opacity(0.45))
                            .on_click(cx.listener(AppRoot::sales_cancel_revert)),
                    )
                    .child(
                        danger_button(
                            "sales-revert-confirm",
                            if reverting { "Reverting…" } else { "Revert sale" },
                            BtnSize::Md,
                            cx,
                        )
                        .disabled(reverting)
                        .when(reverting, |d| d.opacity(0.55))
                        .on_click(cx.listener(AppRoot::sales_confirm_revert)),
                    ),
            );
        let root = div()
            .relative()
            .size_full()
            .child(page)
            .child(modal_overlay(modal));
        return root.into_any_element();
    }

    let _ = (cents_from_amount(0.0), fmt_csv_datetime(0));
    div().relative().size_full().child(page).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::SaleItem;

    #[test]
    fn sales_csv_puts_sale_fields_only_on_first_item_row() {
        let sales = vec![
            Sale {
                id: "sale1".to_string(),
                operator_name: "Aiko".to_string(),
                timestamp: 1_797_678_000_000.0,
                total: 6.5,
                is_helper: true,
                items: vec![
                    SaleItem {
                        product_name: "Onigiri".to_string(),
                        unit_price: 3.0,
                        quantity: 1,
                        line_total: 3.0,
                    },
                    SaleItem {
                        product_name: "Ramune".to_string(),
                        unit_price: 3.5,
                        quantity: 1,
                        line_total: 3.5,
                    },
                ],
            },
            Sale {
                id: "sale2".to_string(),
                operator_name: "Ben".to_string(),
                timestamp: 1_797_678_000_000.0,
                total: 5.5,
                is_helper: false,
                items: vec![SaleItem {
                    product_name: "Onigiri".to_string(),
                    unit_price: 5.5,
                    quantity: 1,
                    line_total: 5.5,
                }],
            },
        ];
        let csv = sales_csv(&sales);
        let expected = [
            "\"Time\",\"Sale ID\",\"Operator\",\"Helper\",\"Product\",\"Quantity\",\"Unit price\",\"Line total\",\"Sale total\"",
            "\"12:00\",\"sale1\",\"Aiko\",\"Yes\",\"Onigiri\",\"1\",\"3,00 €\",\"3,00 €\",\"6,50 €\"",
            "\"12:00\",\"sale1\",\"Aiko\",\"\",\"Ramune\",\"1\",\"3,50 €\",\"3,50 €\",\"\"",
            "\"12:00\",\"sale2\",\"Ben\",\"No\",\"Onigiri\",\"1\",\"5,50 €\",\"5,50 €\",\"5,50 €\"",
        ]
        .join("\r\n");
        assert_eq!(csv, expected);
    }
}
