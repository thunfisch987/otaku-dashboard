use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};

use crate::app::{AppRoot, Page};
use crate::core::format::{day_range_ms, eur, fmt_time, grouped_int, today_berlin, weekday_label};
use crate::core::models::{Product, Sale};
use crate::core::{CoreError, CoreResult};
use crate::pages::{LoadView, load_view};
use crate::ui::theme::*;
use crate::ui::widgets::*;

#[derive(Default)]
pub struct DashboardState {
    pub products: Vec<Product>,
    pub sales: Vec<Sale>,
    pub loading: bool,
    pub loaded_once: bool,
    pub error: Option<String>,
}

impl AppRoot {
    pub fn load_dashboard(&mut self, cx: &mut Context<Self>, silent: bool) {
        if self.dashboard.loading {
            return;
        }
        self.dashboard.loading = true;
        if !silent {
            self.dashboard.error = None;
        }
        cx.notify();
        let client = self.client.clone();
        self.spawn_session_task(
            cx,
            move || -> CoreResult<(Vec<Product>, Vec<Sale>)> {
                let (start, end) = day_range_ms(today_berlin()).map_err(CoreError::rejected)?;
                let products = client.fetch_all_products(false)?;
                let sales = client.fetch_sales_for_range(start, end)?;
                Ok((products, sales))
            },
            |this, result, cx| {
                this.dashboard.loading = false;
                match result {
                    Ok((products, sales)) => {
                        this.dashboard.products = products;
                        this.dashboard.sales = sales;
                        this.dashboard.loaded_once = true;
                        this.dashboard.error = None;
                    }
                    Err(error) => {
                        if error.is_auth() {
                            this.on_auth_expired(cx);
                        } else {
                            this.dashboard.error = Some(error.message);
                        }
                    }
                }
            },
        );
    }
}

fn quick_card(
    this: &AppRoot,
    cx: &mut Context<AppRoot>,
    index: usize,
    title: &'static str,
    description: &'static str,
    target: Page,
    bg: gpui_kit::Rgba,
) -> AnyElement {
    let current = this.page == target;
    div()
        .id(format!("quick-card-{index}"))
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(220.))
        .h(px(132.))
        .justify_between()
        .p(px(16.))
        .bg(bg)
        .border_1()
        .border_color(border())
        .rounded(rd(12.))
        .cursor_pointer()
        .hover(move |style| style.border_color(blue()))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .font_family(mono())
                        .text_size(px(10.))
                        .text_color(ink_2())
                        .child(format!("STATION {:02}", index + 1)),
                )
                .child(
                    div()
                        .font_family(mono())
                        .text_size(px(13.))
                        .text_color(ink())
                        .child(if current { "●" } else { "→" }),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(bold_text(title, 20., ink()))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(ink_2())
                        .child(description),
                ),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.navigate(target, cx)))
        .into_any_element()
}

pub fn render_dashboard(this: &mut AppRoot, cx: &mut Context<AppRoot>) -> AnyElement {
    let today = today_berlin();
    let state = &this.dashboard;
    let loading = state.loading;
    let loaded = state.loaded_once;
    let error = state.error.clone();
    let view = load_view(loaded, error.is_some());

    // Precompute display values so we don't hold a borrow of `this` while building handlers.
    let total_cents: i64 = state.sales.iter().map(|s| s.total_cents()).sum();
    let sales_count = state.sales.len();
    let items_sold: i64 = state.sales.iter().map(|s| s.item_quantity()).sum();
    let recent: Vec<(String, String, String, String)> = state
        .sales
        .iter()
        .take(5)
        .map(|sale| {
            let summary = sale
                .items
                .iter()
                .map(|item| format!("{} × {}", item.product_name, item.quantity))
                .collect::<Vec<_>>()
                .join(", ");
            (
                fmt_time(sale.timestamp.round() as i64),
                sale.operator_name.clone(),
                if summary.is_empty() {
                    "—".to_string()
                } else {
                    summary
                },
                eur(sale.total_cents()),
            )
        })
        .collect();
    let has_recent = !recent.is_empty();
    let product_count = state.products.len();
    let units: i64 = state.products.iter().map(|p| p.amount).sum();
    let out_of_stock = state.products.iter().filter(|p| p.amount <= 0).count();

    let mut page = div()
        .id("dashboard-scroll")
        .size_full()
        .overflow_y_scrollbar()
        .flex()
        .flex_col()
        .gap(px(22.))
        .p(px(28.));

    // Header
    page = page.child(
        div()
            .flex()
            .flex_row()
            .items_end()
            .justify_between()
            .gap(px(18.))
            .child(page_heading(
                "EVENT OPERATIONS · 01",
                "Good to see you.",
                "Everything here comes straight from the shared Convex ledger. Open the counter when you’re ready to sell.",
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(8.))
                    .child(
                        button(
                            "dash-refresh",
                            if loading { "Refreshing…" } else { "Refresh" },
                            BtnKind::Ghost,
                            BtnSize::Md,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.load_dashboard(cx, false))),
                    )
                    .child(
                        primary_button("dash-open-pos", "Open point of sale →", BtnSize::Lg, cx)
                            .on_click(cx.listener(|this, _, _, cx| this.navigate(Page::Pos, cx))),
                    ),
            ),
    );

    // Quick access
    page = page.child(
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .justify_between()
                    .child(section_title("Jump back in", None))
                    .child(mono_text("Four stations, one ledger.", 12., muted())),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(12.))
                    .child(quick_card(
                        this,
                        cx,
                        0,
                        "Point of sale",
                        "Build a cart, check stock impact, commit the sale.",
                        Page::Pos,
                        red_soft(),
                    ))
                    .child(quick_card(
                        this,
                        cx,
                        1,
                        "Inventory",
                        "Count stock, set prices, export a stock CSV.",
                        Page::Inventory,
                        blue_soft(),
                    ))
                    .child(quick_card(
                        this,
                        cx,
                        2,
                        "Preorder forms",
                        "Plan menus, share a link, tally pickup prep.",
                        Page::Forms,
                        yellow_soft(),
                    ))
                    .child(quick_card(
                        this,
                        cx,
                        3,
                        "Sales records",
                        "Review a day, revert a mistake, export the CSV.",
                        Page::Sales,
                        paper_2(),
                    )),
            ),
    );

    if let Some(error) = &error {
        let (title, detail) = if loaded {
            (
                "Some dashboard data could not be refreshed",
                format!("Showing the last loaded data. {error}"),
            )
        } else {
            ("Dashboard data could not be loaded", error.clone())
        };
        page = page.child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(banner("error", title, Some(&detail)))
                .child(
                    div().flex().flex_row().child(
                        button(
                            "dash-retry",
                            if loading { "Retrying…" } else { "Try again" },
                            BtnKind::Default,
                            BtnSize::Md,
                        )
                        .when(loading, |d| d.opacity(0.55))
                        .on_click(cx.listener(|this, _, _, cx| this.load_dashboard(cx, false))),
                    ),
                ),
        );
    }

    if view != LoadView::Ready {
        if view == LoadView::Loading {
            page = page.child(
                ticket().p(px(28.)).items_center().gap(px(8.)).child(
                    div()
                        .font_family(mono())
                        .text_size(px(13.))
                        .text_color(ink_2())
                        .child("Loading today’s sales and inventory from Convex…"),
                ),
            );
        }
        return page.into_any_element();
    }

    // Today's sales
    page = page.child(
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .justify_between()
                    .child(section_title(
                        "Today’s sales",
                        Some(&format!(
                            "{} · Europe/Berlin · completed checkouts only",
                            weekday_label(today)
                        )),
                    ))
                    .child(
                        button(
                            "dash-open-sales",
                            "Open sales records →",
                            BtnKind::Default,
                            BtnSize::Sm,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.navigate(Page::Sales, cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(12.))
                    .child(stat_card(
                        "Revenue today",
                        &eur(total_cents),
                        "All recorded sales for today",
                        red(),
                    ))
                    .child(stat_card(
                        "Completed sales",
                        &sales_count.to_string(),
                        "Checkouts committed at the counter",
                        blue(),
                    ))
                    .child(stat_card(
                        "Items sold",
                        &items_sold.to_string(),
                        "Units across today’s sales",
                        yellow(),
                    )),
            )
            .when(has_recent, |d| {
                let mut table = div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .bg(paper_2())
                    .border_1()
                    .border_color(border())
                    .rounded(rd(10.))
                    .overflow_hidden()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .w_full()
                            .bg(ink())
                            .text_color(paper_2())
                            .font_family(mono())
                            .text_size(px(10.))
                            .child(div().w(px(74.)).px(px(12.)).py(px(8.)).child("TIME"))
                            .child(div().w(px(170.)).px(px(8.)).py(px(8.)).child("OPERATOR"))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .px(px(8.))
                                    .py(px(8.))
                                    .child("PRODUCTS"),
                            )
                            .child(div().w(px(110.)).px(px(12.)).py(px(8.)).child("TOTAL")),
                    );
                for row in &recent {
                    let (time, operator, products, total) = row.clone();
                    table = table.child(
                        div()
                            .flex()
                            .flex_row()
                            .w_full()
                            .items_center()
                            .border_t_1()
                            .border_color(ink().opacity(0.18))
                            .text_size(px(13.))
                            .text_color(ink())
                            .child(
                                div()
                                    .w(px(74.))
                                    .px(px(12.))
                                    .py(px(8.))
                                    .font_family(mono())
                                    .text_size(px(12.))
                                    .child(time),
                            )
                            .child(div().w(px(170.)).px(px(8.)).py(px(8.)).child(operator))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .px(px(8.))
                                    .py(px(8.))
                                    .text_color(ink_2())
                                    .child(products),
                            )
                            .child(
                                div()
                                    .w(px(110.))
                                    .px(px(12.))
                                    .py(px(8.))
                                    .font_weight(BOLD)
                                    .child(total),
                            ),
                    );
                }
                d.child(table)
            })
            .when(!has_recent, |d| {
                d.child(empty_state(
                    "▤",
                    "No sales yet today",
                    "Completed checkouts from the point of sale show up here.",
                ))
            }),
    );

    // Inventory snapshot
    page = page.child(
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .justify_between()
                    .child(section_title(
                        "Inventory snapshot",
                        Some("All products currently in the shared inventory."),
                    ))
                    .child(
                        button(
                            "dash-open-inventory",
                            "View inventory →",
                            BtnKind::Default,
                            BtnSize::Sm,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.navigate(Page::Inventory, cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(12.))
                    .child(stat_card(
                        "Products",
                        &product_count.to_string(),
                        "Every inventory record",
                        red(),
                    ))
                    .child(stat_card(
                        "Units in stock",
                        &grouped_int(units),
                        "Sum of all stock quantities",
                        blue(),
                    ))
                    .child(stat_card(
                        "Out of stock",
                        &out_of_stock.to_string(),
                        "Products at zero units",
                        yellow(),
                    )),
            )
            .when(product_count == 0, |d| {
                d.child(empty_state(
                    "□",
                    "No products yet",
                    "Create products in Inventory to see stock totals here.",
                ))
            }),
    );

    page.into_any_element()
}
