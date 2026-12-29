use std::collections::HashMap;

use gpui_kit::component::Disableable as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, IntoElement, ParentElement, Stateful, Styled, Window, div, px,
};
use uuid::Uuid;

use crate::app::{AppRoot, AuthState, NoticeKind};
use crate::core::cart::PricedQuote;
use crate::core::format::{category_label, cents_from_amount, eur};
use crate::core::models::{CheckoutLine, CheckoutResult, Product};
use crate::core::{CoreError, CoreResult};
use crate::pages::{LoadView, load_view};
use crate::ui::theme::*;
use crate::ui::widgets::*;

#[derive(Clone, Debug)]
pub struct PosLine {
    pub id: String,
    pub name: String,
    pub price_cents: i64,
    pub helper_cents: Option<i64>,
    pub amount: i64,
    pub category: String,
    pub quantity: i64,
}

impl PosLine {
    fn from_product(product: &Product, quantity: i64) -> Self {
        Self {
            id: product.id.clone(),
            name: product.productname.clone(),
            price_cents: product.price_cents(),
            helper_cents: product.helper_cents(),
            amount: product.amount,
            category: product.category.clone(),
            quantity,
        }
    }
}

#[derive(Clone)]
pub struct PosAlert {
    pub kind: NoticeKind,
    pub title: String,
    pub message: String,
}

#[derive(Clone)]
pub struct QuoteLine {
    pub name: String,
    pub quantity: i64,
    pub unit_cents: i64,
    pub line_cents: i64,
    pub stock_after: i64,
}

#[derive(Clone)]
pub struct QuoteState {
    pub signature: String,
    pub total_cents: i64,
    pub lines: Vec<QuoteLine>,
    pub retry_same: bool,
    pub shortage_message: Option<String>,
}

#[derive(Clone, Debug)]
pub struct CheckoutToken {
    pub signature: String,
    pub checkout_id: String,
    pub may_have_committed: bool,
    pub lines: Vec<PosLine>,
    pub is_helper: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StockShortage {
    pub name: String,
    pub requested: i64,
    pub available: i64,
}

impl StockShortage {
    pub fn shortfall(&self) -> i64 {
        (self.requested - self.available).max(0)
    }
}

fn format_shortages(shortages: &[StockShortage]) -> Option<String> {
    if shortages.is_empty() {
        return None;
    }
    Some(
        shortages
            .iter()
            .map(|shortage| {
                format!(
                    "“{}” needs {} but only {} in stock ({} short)",
                    shortage.name,
                    shortage.requested,
                    shortage.available,
                    shortage.shortfall()
                )
            })
            .collect::<Vec<_>>()
            .join("; "),
    )
}

fn analyze_quote(
    lines: &[PosLine],
    quote: &PricedQuote,
) -> (Vec<QuoteLine>, Vec<StockShortage>, bool) {
    let fresh_by_id: HashMap<&str, &Product> = quote
        .lines
        .iter()
        .map(|line| (line.product.id.as_str(), &line.product))
        .collect();
    let mut changed = false;
    for line in lines.iter().filter(|line| line.quantity > 0) {
        match fresh_by_id.get(line.id.as_str()) {
            Some(fresh) => {
                if fresh.productname != line.name
                    || fresh.price_cents() != line.price_cents
                    || fresh.helper_cents() != line.helper_cents
                    || fresh.amount != line.amount
                {
                    changed = true;
                }
            }
            None => changed = true,
        }
    }

    let mut quote_lines = Vec::with_capacity(quote.lines.len());
    let mut shortages = Vec::new();
    for priced in &quote.lines {
        let product = &priced.product;
        let quantity = priced.quantity;
        let stock_after = product.amount - quantity;
        if stock_after < 0 {
            shortages.push(StockShortage {
                name: product.productname.clone(),
                requested: quantity,
                available: product.amount,
            });
        }
        quote_lines.push(QuoteLine {
            name: product.productname.clone(),
            quantity,
            unit_cents: priced.unit_cents,
            line_cents: priced.line_cents,
            stock_after,
        });
    }
    (quote_lines, shortages, changed)
}

fn refresh_cart_lines(lines: &mut [PosLine], quote: &PricedQuote) {
    let fresh_by_id: HashMap<&str, &Product> = quote
        .lines
        .iter()
        .map(|line| (line.product.id.as_str(), &line.product))
        .collect();
    for line in lines {
        if let Some(fresh) = fresh_by_id.get(line.id.as_str()) {
            line.name = fresh.productname.clone();
            line.price_cents = fresh.price_cents();
            line.helper_cents = fresh.helper_cents();
            line.amount = fresh.amount;
            line.category = fresh.category.clone();
        }
    }
}

fn stepped_quantity(current: i64, delta: i64, stock: Option<i64>) -> i64 {
    if delta > 0 {
        match stock {
            Some(stock) if current < stock.max(0) => {
                current.saturating_add(delta).min(stock.max(0))
            }
            _ => current,
        }
    } else if delta < 0 {
        current.saturating_add(delta).max(0)
    } else {
        current
    }
}

#[derive(Default)]
pub struct PosState {
    pub products: Vec<Product>,
    pub loading: bool,
    pub loaded_once: bool,
    pub error: Option<String>,
    pub lines: Vec<PosLine>,
    pub is_helper: bool,
    pub category_filter: String,
    pub quoting: bool,
    pub checking_out: bool,
    pub confirm_quote: Option<QuoteState>,
    pub pending_restore: Option<String>,
    pub alert: Option<PosAlert>,
    pub success: Option<String>,
    pub retry_tokens: Vec<CheckoutToken>,
}

impl PosState {
    pub fn new() -> Self {
        Self {
            category_filter: "all".to_string(),
            ..Default::default()
        }
    }

    /// Clears the signed-in page state while keeping checkout retry tokens and
    /// any in-flight checkout. An unconfirmed checkout may already have
    /// committed, so its idempotency token must survive sign-out and auth expiry
    /// for the rest of the process, and a stale request must finish before a
    /// new checkout can reuse it.
    pub fn reset_for_session(&mut self) {
        let retry_tokens = std::mem::take(&mut self.retry_tokens);
        let checking_out = self.checking_out;
        *self = Self::new();
        self.retry_tokens = retry_tokens;
        self.checking_out = checking_out;
    }

    pub fn signature(&self) -> String {
        let mut sorted: Vec<String> = self
            .lines
            .iter()
            .filter(|line| line.quantity > 0)
            .map(|line| format!("{}:{}", line.id, line.quantity))
            .collect();
        sorted.sort();
        format!("{}|isHelper:{}", sorted.join("|"), self.is_helper)
    }

    pub fn total_cents(&self) -> i64 {
        self.lines
            .iter()
            .map(|line| unit_cents(line, self.is_helper) * line.quantity)
            .sum()
    }

    pub fn total_quantity(&self) -> i64 {
        self.lines.iter().map(|line| line.quantity).sum()
    }

    fn busy(&self) -> bool {
        self.checking_out
            || self.quoting
            || self.confirm_quote.is_some()
            || self.pending_restore.is_some()
    }

    fn token_for(&self, signature: &str) -> Option<&CheckoutToken> {
        self.retry_tokens
            .iter()
            .find(|token| token.signature == signature)
    }

    fn upsert_attempt_token(
        &mut self,
        signature: &str,
        lines: Vec<PosLine>,
        is_helper: bool,
    ) -> CheckoutToken {
        if let Some(existing) = self
            .retry_tokens
            .iter_mut()
            .find(|token| token.signature == signature)
        {
            existing.lines = lines;
            existing.is_helper = is_helper;
            existing.clone()
        } else {
            let token = CheckoutToken {
                signature: signature.to_string(),
                checkout_id: Uuid::new_v4().to_string(),
                may_have_committed: false,
                lines,
                is_helper,
            };
            self.retry_tokens.push(token.clone());
            token
        }
    }

    fn set_token_unconfirmed(&mut self, checkout_id: &str, unconfirmed: bool) {
        if let Some(token) = self
            .retry_tokens
            .iter_mut()
            .find(|token| token.checkout_id == checkout_id)
        {
            token.may_have_committed = unconfirmed;
        }
    }

    fn remove_token(&mut self, checkout_id: &str) {
        self.retry_tokens
            .retain(|token| token.checkout_id != checkout_id);
    }

    fn finish_stale_checkout(
        &mut self,
        checkout_id: &str,
        was_unconfirmed: bool,
        result: &CoreResult<CheckoutResult>,
    ) -> bool {
        self.checking_out = false;
        match result {
            Ok(_) => {
                self.remove_token(checkout_id);
                false
            }
            Err(error) if error.is_rejected() => {
                let still_unconfirmed = was_unconfirmed && !error.is_definitive_rejection();
                self.set_token_unconfirmed(checkout_id, still_unconfirmed);
                still_unconfirmed
            }
            Err(error) if error.is_auth() => false,
            Err(_) => {
                self.set_token_unconfirmed(checkout_id, true);
                true
            }
        }
    }
}

pub fn unit_cents(line: &PosLine, is_helper: bool) -> i64 {
    if is_helper {
        line.helper_cents.unwrap_or(line.price_cents)
    } else {
        line.price_cents
    }
}

fn checkout_items(lines: &[PosLine]) -> Vec<CheckoutLine> {
    lines
        .iter()
        .filter(|line| line.quantity > 0)
        .map(|line| CheckoutLine {
            product_id: line.id.clone(),
            quantity: line.quantity,
        })
        .collect()
}

fn effective_unit(product: &Product, is_helper: bool) -> i64 {
    if is_helper {
        product
            .helper_cents()
            .unwrap_or_else(|| product.price_cents())
    } else {
        product.price_cents()
    }
}

impl AppRoot {
    pub fn load_pos(&mut self, cx: &mut Context<Self>, silent: bool) {
        if self.pos.loading || self.pos.checking_out || self.pos.quoting {
            return;
        }
        self.pos.loading = true;
        if !silent {
            self.pos.error = None;
        }
        cx.notify();
        let client = self.client.clone();
        self.spawn_session_task(
            cx,
            move || client.fetch_all_products(true),
            |this, result, cx| {
                this.pos.loading = false;
                match result {
                    Ok(products) => {
                        for line in &mut this.pos.lines {
                            if let Some(fresh) = products.iter().find(|p| p.id == line.id) {
                                line.name = fresh.productname.clone();
                                line.price_cents = fresh.price_cents();
                                line.helper_cents = fresh.helper_cents();
                                line.amount = fresh.amount;
                                line.category = fresh.category.clone();
                            }
                        }
                        this.pos.products = products;
                        this.pos.loaded_once = true;
                        this.pos.error = None;
                    }
                    Err(error) => {
                        if error.is_auth() {
                            this.on_auth_expired(cx);
                        } else {
                            this.pos.error = Some(error.message);
                        }
                    }
                }
            },
        );
    }

    pub fn pos_set_category(&mut self, value: &str, cx: &mut Context<Self>) {
        self.pos.category_filter = value.to_string();
        cx.notify();
    }

    pub fn pos_add_to_cart(
        &mut self,
        product_id: String,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pos.busy() {
            return;
        }
        let Some(product) = self
            .pos
            .products
            .iter()
            .find(|p| p.id == product_id)
            .cloned()
        else {
            return;
        };
        let current = self
            .pos
            .lines
            .iter()
            .find(|line| line.id == product.id)
            .map(|line| line.quantity)
            .unwrap_or(0);
        if current >= product.amount {
            return;
        }
        if let Some(line) = self.pos.lines.iter_mut().find(|line| line.id == product.id) {
            line.quantity += 1;
            line.name = product.productname.clone();
            line.price_cents = product.price_cents();
            line.helper_cents = product.helper_cents();
            line.amount = product.amount;
            line.category = product.category.clone();
        } else {
            self.pos.lines.push(PosLine::from_product(&product, 1));
        }
        self.pos.alert = None;
        self.pos.success = None;
        cx.notify();
    }

    pub fn pos_change_qty(
        &mut self,
        product_id: String,
        delta: i64,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pos.busy() {
            return;
        }
        let product = self
            .pos
            .products
            .iter()
            .find(|p| p.id == product_id)
            .cloned();
        let Some(index) = self.pos.lines.iter().position(|line| line.id == product_id) else {
            return;
        };
        let current = self.pos.lines[index].quantity;
        let next = stepped_quantity(current, delta, product.as_ref().map(|p| p.amount));
        if next == current {
            return;
        }
        if next == 0 {
            self.pos.lines.remove(index);
        } else {
            let line = &mut self.pos.lines[index];
            line.quantity = next;
            if let Some(product) = &product {
                line.name = product.productname.clone();
                line.price_cents = product.price_cents();
                line.helper_cents = product.helper_cents();
                line.amount = product.amount;
                line.category = product.category.clone();
            }
        }
        self.pos.alert = None;
        self.pos.success = None;
        cx.notify();
    }

    pub fn pos_clear_cart(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pos.busy() {
            return;
        }
        self.pos.lines.clear();
        self.pos.is_helper = false;
        self.pos.alert = None;
        self.pos.success = None;
        cx.notify();
    }

    pub fn pos_toggle_helper(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pos.busy() {
            return;
        }
        self.pos.is_helper = !self.pos.is_helper;
        self.pos.alert = None;
        self.pos.success = None;
        cx.notify();
    }

    fn apply_restore_token(&mut self, token: CheckoutToken) {
        self.pos.lines = token.lines;
        self.pos.is_helper = token.is_helper;
        self.pos.confirm_quote = None;
        self.pos.pending_restore = None;
        self.pos.alert = None;
        self.pos.success = None;
    }

    pub fn pos_request_restore_token(
        &mut self,
        checkout_id: String,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pos.busy() {
            return;
        }
        let Some(token) = self
            .pos
            .retry_tokens
            .iter()
            .find(|token| token.checkout_id == checkout_id && token.may_have_committed)
            .cloned()
        else {
            return;
        };
        if self.pos.lines.is_empty() {
            self.apply_restore_token(token);
        } else {
            self.pos.pending_restore = Some(checkout_id);
            self.pos.alert = None;
            self.pos.success = None;
        }
        cx.notify();
    }

    pub fn pos_confirm_restore(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pos.checking_out || self.pos.quoting {
            return;
        }
        let Some(checkout_id) = self.pos.pending_restore.clone() else {
            return;
        };
        let Some(token) = self
            .pos
            .retry_tokens
            .iter()
            .find(|token| token.checkout_id == checkout_id && token.may_have_committed)
            .cloned()
        else {
            self.pos.pending_restore = None;
            cx.notify();
            return;
        };
        self.apply_restore_token(token);
        cx.notify();
    }

    pub fn pos_cancel_restore(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pos.checking_out {
            return;
        }
        self.pos.pending_restore = None;
        cx.notify();
    }

    pub fn pos_begin_quote(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pos.busy() || self.pos.lines.is_empty() {
            return;
        }
        self.pos.quoting = true;
        self.pos.alert = None;
        self.pos.success = None;
        cx.notify();
        let client = self.client.clone();
        let items = checkout_items(&self.pos.lines);
        let is_helper = self.pos.is_helper;
        // Snapshot lines for comparison after the background pricing round trip.
        let snapshot: Vec<PosLine> = self.pos.lines.clone();
        let signature = self.pos.signature();

        self.spawn_session_task(
            cx,
            move || -> CoreResult<(Vec<PosLine>, PricedQuote)> {
                let quote = client.quote_cart(is_helper, &items)?;
                Ok((snapshot, quote))
            },
            move |this, result, cx| {
                this.pos.quoting = false;
                let (lines, quote) = match result {
                    Ok(value) => value,
                    Err(error) => {
                        if error.is_auth() {
                            this.on_auth_expired(cx);
                        } else {
                            this.pos.alert = Some(PosAlert {
                                kind: NoticeKind::Error,
                                title: "Could not check current prices".to_string(),
                                message: format!("{} Nothing was recorded.", error.message),
                            });
                        }
                        return;
                    }
                };
                if this.pos.signature() != signature {
                    this.pos.alert = Some(PosAlert {
                        kind: NoticeKind::Warning,
                        title: "Cart changed".to_string(),
                        message: "Review the cart and press Complete checkout again. Nothing was recorded."
                            .to_string(),
                    });
                    return;
                }
                let retry_same = this
                    .pos
                    .token_for(&signature)
                    .is_some_and(|token| token.may_have_committed);
                let (quote_lines, shortages, changed) = analyze_quote(&lines, &quote);
                let shortage_message = format_shortages(&shortages);
                let changed_message = if retry_same {
                    "The cart was updated to the current values. Review it, then press Complete checkout again. This did not record a new sale; the earlier unconfirmed checkout for this cart is still unresolved."
                } else {
                    "The cart was updated to the current values. Review it, then press Complete checkout again. Nothing was recorded."
                };

                // Fresh stock and price checks run on every confirmation,
                // including retries of an unconfirmed earlier checkout.
                if let Some(problem) = &shortage_message {
                    refresh_cart_lines(&mut this.pos.lines, &quote);
                    if !retry_same {
                        this.pos.alert = Some(PosAlert {
                            kind: NoticeKind::Error,
                            title: "Stock changed".to_string(),
                            message: format!(
                                "{problem}. Adjust the cart and try again. Nothing was recorded."
                            ),
                        });
                        return;
                    }
                    if changed {
                        this.pos.alert = Some(PosAlert {
                            kind: NoticeKind::Warning,
                            title: "Prices or stock changed".to_string(),
                            message: changed_message.to_string(),
                        });
                        return;
                    }
                    // Resolving an unconfirmed attempt may show a shortage
                    // because that earlier sale already deducted the stock.
                    // The same checkoutId lets Convex resolve it safely.
                    this.pos.confirm_quote = Some(QuoteState {
                        signature,
                        total_cents: quote.total_cents,
                        lines: quote_lines,
                        retry_same: true,
                        shortage_message: shortage_message.clone(),
                    });
                    this.pos.alert = None;
                    return;
                }
                if changed {
                    refresh_cart_lines(&mut this.pos.lines, &quote);
                    this.pos.alert = Some(PosAlert {
                        kind: NoticeKind::Warning,
                        title: "Prices or stock changed".to_string(),
                        message: changed_message.to_string(),
                    });
                    return;
                }

                this.pos.confirm_quote = Some(QuoteState {
                    signature,
                    total_cents: quote.total_cents,
                    lines: quote_lines,
                    retry_same,
                    shortage_message: None,
                });
                this.pos.alert = None;
            },
        );
    }

    pub fn pos_cancel_confirm(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pos.checking_out {
            self.notify(
                "Wait for the checkout to finish before closing.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        self.pos.confirm_quote = None;
        cx.notify();
    }

    pub fn pos_commit_checkout(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pos.checking_out {
            self.notify("Checkout is already in progress.", NoticeKind::Warning, cx);
            return;
        }
        let Some(quote) = self.pos.confirm_quote.take() else {
            return;
        };
        let current_signature = self.pos.signature();
        if current_signature != quote.signature {
            self.pos.alert = Some(PosAlert {
                kind: NoticeKind::Warning,
                title: "Cart changed".to_string(),
                message: "Review the cart and press Complete checkout again. Nothing was recorded."
                    .to_string(),
            });
            return;
        }
        let items = checkout_items(&self.pos.lines);
        let is_helper = self.pos.is_helper;
        // Persist the attempt token in memory BEFORE the request so an
        // unconfirmed checkout can be retried with the same idempotency key.
        // Tokens stay keyed by cart signature until that cart is confirmed.
        let token =
            self.pos
                .upsert_attempt_token(&quote.signature, self.pos.lines.clone(), is_helper);
        let work_checkout_id = token.checkout_id.clone();
        let handler_checkout_id = token.checkout_id.clone();
        let was_unconfirmed = token.may_have_committed;
        self.pos.checking_out = true;
        self.pos.alert = None;
        self.pos.success = None;
        cx.notify();

        let client = self.client.clone();
        let expected_total = quote.total_cents;
        let session_epoch = self.session_epoch;
        Self::spawn_task(
            cx,
            move || {
                client.checkout_sale(&work_checkout_id, is_helper, &items, Some(expected_total))
            },
            move |this, result, cx| {
                // Sign-out is blocked during checkout, so a changed session means
                // auth expiry raced another request. Still report the outcome so
                // an operator never rebuilds a cart without knowing what happened.
                if this.auth != AuthState::SignedIn || this.session_epoch != session_epoch {
                    let still_unconfirmed = this.pos.finish_stale_checkout(
                        &handler_checkout_id,
                        was_unconfirmed,
                        &result,
                    );
                    match result {
                        Ok(result) => {
                            let total = eur(cents_from_amount(result.total));
                            this.notify(
                                format!(
                                    "Sale committed for {total}, but your session ended before confirmation. Check Sales records before starting another cart."
                                ),
                                NoticeKind::Warning,
                                cx,
                            );
                        }
                        Err(error) if error.is_rejected() => {
                            let message = if still_unconfirmed {
                                format!(
                                    "{} This attempt was rejected before any sale was recorded, but an earlier unconfirmed checkout for this cart is still unresolved. Check Sales records before starting another cart.",
                                    error.message
                                )
                            } else {
                                "Checkout rejected — nothing was recorded.".to_string()
                            };
                            this.notify(message, NoticeKind::Warning, cx);
                        }
                        Err(error) if error.is_auth() => {
                            this.notify(
                                "Your session ended during checkout. Check Sales records before starting another cart.",
                                NoticeKind::Warning,
                                cx,
                            );
                        }
                        Err(_) => {
                            this.notify(
                                "Checkout was unconfirmed when your session ended — the sale may or may not be recorded. Check Sales records before starting another cart.",
                                NoticeKind::Error,
                                cx,
                            );
                        }
                    }
                    return;
                }
                this.pos.checking_out = false;
                match result {
                    Ok(result) => {
                        let total = eur(cents_from_amount(result.total));
                        this.pos.remove_token(&handler_checkout_id);
                        this.pos.lines.clear();
                        this.pos.is_helper = false;
                        this.pos.alert = None;
                        this.pos.success = Some(format!(
                            "Checkout complete. Sale total: {total}{}.",
                            if result.duplicate {
                                " (already recorded — not charged twice)"
                            } else {
                                ""
                            }
                        ));
                        this.notify(
                            format!("Sale committed for {total}."),
                            NoticeKind::Success,
                            cx,
                        );
                        this.load_pos(cx, true);
                    }
                    Err(error) if error.is_auth() => {
                        this.on_auth_expired(cx);
                    }
                    Err(error) if error.is_rejected() => {
                        // A definitive server rejection proves nothing was
                        // recorded for this checkout id; a local preflight
                        // rejection has not consulted the idempotency key, so
                        // an earlier unconfirmed attempt is still unresolved.
                        let still_unconfirmed = was_unconfirmed && !error.is_definitive_rejection();
                        this.pos
                            .set_token_unconfirmed(&handler_checkout_id, still_unconfirmed);
                        if still_unconfirmed {
                            this.pos.alert = Some(PosAlert {
                                kind: NoticeKind::Error,
                                title: "Checkout rejected — earlier checkout still unconfirmed"
                                    .to_string(),
                                message: format!(
                                    "{} This attempt was rejected before any sale was recorded, but an earlier unconfirmed checkout for this cart is still unresolved. Check Sales records or press Complete checkout again to resolve it safely.",
                                    error.message
                                ),
                            });
                        } else {
                            this.pos.alert = Some(PosAlert {
                                kind: NoticeKind::Error,
                                title: "Checkout rejected — nothing was recorded".to_string(),
                                message: format!(
                                    "{} Press Complete checkout again to review the current cart and retry safely.",
                                    error.message
                                ),
                            });
                        }
                    }
                    Err(_) => {
                        // Keep the attempt token and cart for a safe retry.
                        this.pos.set_token_unconfirmed(&handler_checkout_id, true);
                        this.pos.alert = Some(PosAlert {
                            kind: NoticeKind::Warning,
                            title: "Checkout unconfirmed — the sale may or may not be recorded"
                                .to_string(),
                            message: "Do not change the cart. Press Complete checkout again with this same cart: if the sale was already recorded, it will not be duplicated. If you must change the cart, check Sales records first."
                                .to_string(),
                        });
                    }
                }
            },
        );
    }
}

fn pos_product_card(
    product: &Product,
    in_cart: i64,
    is_helper: bool,
    busy: bool,
    cx: &mut Context<AppRoot>,
) -> Stateful<gpui_kit::Div> {
    let remaining = (product.amount - in_cart).max(0);
    let enabled = remaining > 0 && !busy;
    let id = product.id.clone();
    let unit = effective_unit(product, is_helper);
    let helper_note = is_helper && product.helper_cents().is_none();
    let mut card = div()
        .id(format!("pos-product-{}", product.id))
        .flex()
        .flex_col()
        .justify_between()
        .w(px(196.))
        .h(px(118.))
        .p(px(12.))
        .bg(if in_cart > 0 { blue_soft() } else { paper_2() })
        .border_1()
        .border_color(border())
        .rounded(rd(11.))
        .gap(px(4.))
        .on_click(cx.listener(move |this, ev, window, cx| {
            this.pos_add_to_cart(id.clone(), ev, window, cx)
        }));
    if enabled {
        card = card
            .cursor_pointer()
            .hover(|style| style.bg(yellow_soft()).border_color(blue()));
    } else {
        card = card.opacity(0.45);
    }
    if in_cart > 0 {
        card = card.child(div().flex().flex_row().items_center().child(badge(
            format!("×{in_cart} IN CART"),
            ink(),
            paper_2(),
        )));
    } else {
        card = card.child(
            div()
                .font_family(mono())
                .text_size(px(9.))
                .text_color(muted())
                .child(category_label(&product.category).to_uppercase()),
        );
    }
    card = card.child(
        div().flex().flex_col().gap(px(2.)).child(
            div()
                .font_family(sans())
                .font_weight(BOLD)
                .text_size(px(15.))
                .text_color(ink())
                .child(product.productname.clone()),
        ),
    );
    card = card.child(
        div()
            .flex()
            .flex_col()
            .gap(px(1.))
            .child(bold_text(eur(unit), 16., ink()))
            .when(helper_note, |d| {
                d.child(
                    div()
                        .font_family(mono())
                        .text_size(px(9.))
                        .text_color(red_2())
                        .child("Regular price"),
                )
            })
            .child(
                div()
                    .font_family(mono())
                    .text_size(px(10.))
                    .text_color(if remaining <= 0 { red_2() } else { ink_2() })
                    .child(if remaining <= 0 {
                        "Out of stock".to_string()
                    } else {
                        format!("{remaining} in stock")
                    }),
            ),
    );
    card
}

fn render_cart_panel(this: &mut AppRoot, cx: &mut Context<AppRoot>) -> AnyElement {
    let lines = this.pos.lines.clone();
    let is_helper = this.pos.is_helper;
    let busy = this.pos.busy();
    let quoting = this.pos.quoting;
    let checking_out = this.pos.checking_out;
    let total_quantity = this.pos.total_quantity();
    let total_cents = this.pos.total_cents();
    let alert = this.pos.alert.clone();
    let success = this.pos.success.clone();
    let retry_tokens = this.pos.retry_tokens.clone();
    let signature = this.pos.signature();

    let mut panel = ticket().w(px(400.)).h_full().p(px(16.)).gap(px(8.)).child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(bold_text("Review cart", 22., ink()))
            .child(
                button("pos-clear", "Clear cart", BtnKind::Ghost, BtnSize::Sm)
                    .disabled(lines.is_empty() || busy)
                    .when(lines.is_empty() || busy, |d| d.opacity(0.45))
                    .on_click(cx.listener(AppRoot::pos_clear_cart)),
            ),
    );

    if let Some(alert) = alert {
        panel = panel.child(banner(
            alert.kind.class(),
            &alert.title,
            Some(&alert.message),
        ));
    }
    if let Some(success) = &success {
        panel = panel.child(banner("success", success, None));
    }
    for token in retry_tokens.iter().filter(|token| token.may_have_committed) {
        let matches_current = token.signature == signature;
        let message = if matches_current {
            "Earlier checkout unconfirmed for this cart. Press Complete checkout again with the same cart: if the sale was already recorded, it will not be duplicated.".to_string()
        } else {
            let summary = token
                .lines
                .iter()
                .filter(|line| line.quantity > 0)
                .map(|line| format!("{} ×{}", line.name, line.quantity))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "Earlier checkout unconfirmed for a different cart ({summary}{}). Restore that cart to resolve it safely, or check Sales records. Completing this different cart records a new sale.",
                if token.is_helper {
                    " · helper pricing"
                } else {
                    ""
                }
            )
        };
        let mut pending = banner("warning", "Earlier checkout unconfirmed", Some(&message));
        if !matches_current {
            let checkout_id = token.checkout_id.clone();
            pending = pending.child(
                div().flex_none().child(
                    button(
                        format!("pos-restore-{}", token.checkout_id),
                        "Restore cart",
                        BtnKind::Default,
                        BtnSize::Sm,
                    )
                    .disabled(busy)
                    .when(busy, |d| d.opacity(0.45))
                    .on_click(cx.listener(move |this, ev, window, cx| {
                        this.pos_request_restore_token(checkout_id.clone(), ev, window, cx)
                    })),
                ),
            );
        }
        panel = panel.child(pending);
    }

    // Cart lines
    let mut lines_box = div()
        .id("pos-cart-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(100.))
        .overflow_y_scrollbar();
    if lines.is_empty() {
        lines_box = lines_box.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(4.))
                .py(px(34.))
                .child(div().text_size(px(30.)).child("🛒"))
                .child(bold_text("No products selected yet.", 16., ink()))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(muted())
                        .child("Tap a product card to add it to the cart."),
                ),
        );
    } else {
        for line in &lines {
            let unit = unit_cents(line, is_helper);
            let missing = !this.pos.products.iter().any(|p| p.id == line.id);
            let stock_note = if missing {
                "No longer in inventory — remove this line before checkout.".to_string()
            } else if line.quantity <= line.amount {
                format!(
                    "Leaves {} in stock after checkout",
                    line.amount - line.quantity
                )
            } else {
                format!(
                    "Not enough stock: {} in cart, {} available ({} short)",
                    line.quantity,
                    line.amount,
                    line.quantity - line.amount
                )
            };
            let warn = missing || line.quantity > line.amount;
            let plus_disabled = busy || missing || line.quantity >= line.amount;
            let id_dec = line.id.clone();
            let id_inc = line.id.clone();
            lines_box = lines_box.child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .justify_between()
                    .gap(px(10.))
                    .py(px(9.))
                    .border_b_1()
                    .border_color(ink().opacity(0.16))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .flex_1()
                            .min_w(px(0.))
                            .child(bold_text(line.name.clone(), 15., ink()))
                            .child(div().text_size(px(12.)).text_color(ink_2()).child(format!(
                                "{} each · {}",
                                eur(unit),
                                eur(unit * line.quantity)
                            )))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_weight(SEMIBOLD)
                                    .text_color(if warn { red_2() } else { green() })
                                    .child(stock_note),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.))
                            .flex_none()
                            .child(
                                button(
                                    format!("pos-minus-{}", line.id),
                                    "−",
                                    BtnKind::Default,
                                    BtnSize::Sm,
                                )
                                .w(px(30.))
                                .disabled(busy)
                                .when(busy, |d| d.opacity(0.45))
                                .on_click(cx.listener(
                                    move |this, ev, window, cx| {
                                        this.pos_change_qty(id_dec.clone(), -1, ev, window, cx)
                                    },
                                )),
                            )
                            .child(
                                div()
                                    .w(px(26.))
                                    .flex()
                                    .justify_center()
                                    .font_family(sans())
                                    .font_weight(BOLD)
                                    .text_size(px(15.))
                                    .child(line.quantity.to_string()),
                            )
                            .child(
                                button(
                                    format!("pos-plus-{}", line.id),
                                    "+",
                                    BtnKind::Default,
                                    BtnSize::Sm,
                                )
                                .w(px(30.))
                                .disabled(plus_disabled)
                                .when(plus_disabled, |d| d.opacity(0.45))
                                .on_click(cx.listener(
                                    move |this, ev, window, cx| {
                                        this.pos_change_qty(id_inc.clone(), 1, ev, window, cx)
                                    },
                                )),
                            ),
                    ),
            );
        }
    }
    panel = panel.child(lines_box);

    panel = panel.child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .pt(px(8.))
            .border_t_1()
            .border_color(border())
            .child(bold_text("Total", 20., ink()))
            .child(bold_text(eur(total_cents), 22., ink())),
    );

    // Helper pricing toggle
    let helper_bg = if is_helper { yellow_soft() } else { paper() };
    panel = panel.child(
        Checkbox::new("pos-helper-toggle")
            .checked(is_helper)
            .accessibility_label("Helper checkout pricing")
            .cursor_pointer()
            .disabled(busy)
            .when(busy, |d| d.opacity(0.55))
            .w_full()
            .p(px(10.))
            .gap(px(9.))
            .items_start()
            .bg(helper_bg)
            .border_1()
            .border_color(border())
            .rounded(rd(9.))
            .on_click(cx.listener(|this, _checked, window, cx| {
                this.pos_toggle_helper(&gpui_kit::ClickEvent::default(), window, cx)
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .flex_1()
                    .min_w(px(0.))
                    .child(bold_text("Helper checkout pricing", 13., ink()))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(ink_2())
                            .child("Products use their helper price when set; otherwise the regular price applies."),
                    ),
            ),
    );

    panel = panel
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(badge(
                    if is_helper {
                        "HELPER CHECKOUT PRICING ACTIVE"
                    } else {
                        "REGULAR CHECKOUT PRICING"
                    },
                    if is_helper { yellow_soft() } else { blue_soft() },
                    ink(),
                ))
                .child(
                    div()
                        .font_family(mono())
                        .text_size(px(11.))
                        .text_color(muted())
                        .child(format!(
                            "{total_quantity} {}",
                            if total_quantity == 1 { "item" } else { "items" }
                        )),
                ),
        )
        .child(
            primary_button("pos-complete", if checking_out {
                    "Saving checkout…"
                } else if quoting {
                    "Checking prices…"
                } else {
                    "Complete checkout"
                }, BtnSize::Lg, cx)
            .w_full()
            .disabled(lines.is_empty() || busy)
            .when(lines.is_empty() || busy, |d| d.opacity(0.48))
            .on_click(cx.listener(AppRoot::pos_begin_quote)),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(muted())
                .child("Checkout commits only after you confirm the summary in the next step. If the connection drops, retrying the same cart is safe."),
        );

    panel.into_any_element()
}

fn render_confirm_overlay(
    quote: &QuoteState,
    is_helper: bool,
    checking_out: bool,
    cx: &mut Context<AppRoot>,
) -> AnyElement {
    let title = if quote.retry_same {
        "Resolve earlier checkout"
    } else {
        "Confirm checkout"
    };
    let description = if quote.retry_same {
        "An earlier checkout for this same cart was unconfirmed. Committing resolves it safely: if the sale was already recorded it is not charged twice; otherwise it commits now at the total shown."
    } else {
        "Check items, quantities, total, and the stock each line leaves behind. Nothing is recorded until you commit."
    };
    let mut card = ticket()
        .w(px(820.))
        .max_h_full()
        .h_auto()
        .overflow_y_scrollbar()
        .p(px(24.))
        .gap(px(14.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(bold_text(title, 24., ink()))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(ink_2())
                        .child(description),
                ),
        );
    if let Some(shortage) = &quote.shortage_message {
        card = card.child(banner(
            "error",
            "Stock shortage",
            Some(&format!(
                "{shortage}. Resolving reuses the earlier checkout ID: if the earlier sale was recorded it will not be charged twice; if it was not recorded, the server will reject this attempt and nothing will be charged."
            )),
        ));
    }

    let mut table = div()
        .flex()
        .flex_col()
        .w_full()
        .bg(paper_2())
        .border_1()
        .border_color(border())
        .rounded(rd(9.))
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
                .child(div().flex_1().px(px(10.)).py(px(7.)).child("PRODUCT"))
                .child(div().w(px(50.)).px(px(6.)).py(px(7.)).child("QTY"))
                .child(div().w(px(88.)).px(px(6.)).py(px(7.)).child("UNIT"))
                .child(div().w(px(88.)).px(px(6.)).py(px(7.)).child("LINE"))
                .child(
                    div()
                        .w(px(120.))
                        .px(px(10.))
                        .py(px(7.))
                        .child("STOCK AFTER"),
                ),
        );
    for line in &quote.lines {
        let stock_after = if line.stock_after < 0 {
            format!("{} (short {})", line.stock_after, -line.stock_after)
        } else {
            line.stock_after.to_string()
        };
        table = table.child(
            div()
                .flex()
                .flex_row()
                .w_full()
                .items_center()
                .border_t_1()
                .border_color(ink().opacity(0.16))
                .text_size(px(13.))
                .text_color(ink())
                .child(
                    div()
                        .flex_1()
                        .px(px(10.))
                        .py(px(8.))
                        .font_weight(SEMIBOLD)
                        .child(line.name.clone()),
                )
                .child(
                    div()
                        .w(px(50.))
                        .px(px(6.))
                        .py(px(8.))
                        .child(line.quantity.to_string()),
                )
                .child(
                    div()
                        .w(px(88.))
                        .px(px(6.))
                        .py(px(8.))
                        .child(eur(line.unit_cents)),
                )
                .child(
                    div()
                        .w(px(88.))
                        .px(px(6.))
                        .py(px(8.))
                        .font_weight(BOLD)
                        .child(eur(line.line_cents)),
                )
                .child(
                    div()
                        .w(px(120.))
                        .px(px(10.))
                        .py(px(8.))
                        .font_family(mono())
                        .text_size(px(12.))
                        .text_color(if line.stock_after < 0 { red_2() } else { ink() })
                        .child(stock_after),
                ),
        );
    }
    card = card
        .child(table)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .pt(px(8.))
                .border_t_1()
                .border_color(border())
                .child(bold_text("Total", 20., ink()))
                .child(bold_text(eur(quote.total_cents), 24., ink())),
        )
        .child(div().text_size(px(12.)).text_color(muted()).child(format!(
            "{} {}",
            if is_helper {
                "Helper pricing is active."
            } else {
                "Regular pricing."
            },
            if quote.retry_same {
                "If the earlier checkout was already recorded, resolving returns that sale without charging stock or money twice."
            } else {
                "Nothing has been recorded yet. Stock is deducted only when you commit."
            }
        )))
        .child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap(px(8.))
                .child(
                    button(
                        "pos-confirm-back",
                        "Back to cart",
                        BtnKind::Ghost,
                        BtnSize::Md,
                    )
                    .disabled(checking_out)
                    .when(checking_out, |d| d.opacity(0.45))
                    .on_click(cx.listener(AppRoot::pos_cancel_confirm)),
                )
                .child(
                    primary_button(
                        "pos-confirm-commit",
                        if checking_out {
                            "Committing…".to_string()
                        } else if quote.retry_same {
                            "Resolve & commit".to_string()
                        } else {
                            "Commit sale".to_string()
                        },
                        BtnSize::Md,
                        cx,
                    )
                    .disabled(checking_out)
                    .when(checking_out, |d| d.opacity(0.55))
                    .on_click(cx.listener(AppRoot::pos_commit_checkout)),
                ),
        );
    card.into_any_element()
}

fn restore_cart_box(
    title: &str,
    lines: &[PosLine],
    is_helper: bool,
    empty_text: &str,
) -> gpui_kit::Div {
    let mut boxed = div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .w_full()
        .p(px(12.))
        .bg(paper())
        .border_1()
        .border_color(border())
        .rounded(rd(8.))
        .child(
            div()
                .font_family(mono())
                .text_size(px(10.))
                .text_color(muted())
                .child(title.to_string()),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(ink_2())
                .child(if is_helper {
                    "Helper pricing active"
                } else {
                    "Regular pricing"
                }),
        );
    let mut any = false;
    for line in lines.iter().filter(|line| line.quantity > 0) {
        any = true;
        boxed = boxed.child(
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
                        .child(format!("{} ×{}", line.name, line.quantity)),
                )
                .child(
                    div()
                        .font_family(mono())
                        .text_size(px(11.))
                        .text_color(ink_2())
                        .child(eur(unit_cents(line, is_helper) * line.quantity)),
                ),
        );
    }
    if !any {
        boxed = boxed.child(
            div()
                .text_size(px(13.))
                .text_color(muted())
                .child(empty_text.to_string()),
        );
    }
    boxed
}

fn render_restore_overlay(
    current_lines: &[PosLine],
    current_is_helper: bool,
    target: &CheckoutToken,
    cx: &mut Context<AppRoot>,
) -> AnyElement {
    ticket()
        .w(px(640.))
        .max_h(px(720.))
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
                        .child(bold_text("Replace current cart?", 24., ink()))
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(ink_2())
                                .child("Restoring the earlier unconfirmed checkout replaces the current cart. Nothing is recorded or removed from inventory until you complete checkout."),
                        ),
                )
                .child(
                    button("pos-restore-x", "×", BtnKind::Ghost, BtnSize::Sm)
                        .on_click(cx.listener(AppRoot::pos_cancel_restore)),
                ),
        )
        .child(restore_cart_box(
            "CURRENT CART — WILL BE REPLACED",
            current_lines,
            current_is_helper,
            "Current cart is empty.",
        ))
        .child(restore_cart_box(
            "EARLIER UNCONFIRMED CART — WILL BE RESTORED",
            &target.lines,
            target.is_helper,
            "No items in the earlier cart.",
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap(px(8.))
                .child(
                    button(
                        "pos-restore-cancel",
                        "Keep current cart",
                        BtnKind::Ghost,
                        BtnSize::Md,
                    )
                    .on_click(cx.listener(AppRoot::pos_cancel_restore)),
                )
                .child(
                    blue_button("pos-restore-confirm", "Replace cart", BtnSize::Md, cx)
                        .on_click(cx.listener(AppRoot::pos_confirm_restore)),
                ),
        )
        .into_any_element()
}

pub fn render_pos(this: &mut AppRoot, cx: &mut Context<AppRoot>) -> AnyElement {
    let busy = this.pos.busy();
    let is_helper = this.pos.is_helper;
    let filter = this.pos.category_filter.clone();
    let products = this.pos.products.clone();
    let lines = this.pos.lines.clone();
    let loading = this.pos.loading;
    let loaded = this.pos.loaded_once;
    let error = this.pos.error.clone();
    let view = load_view(loaded, error.is_some());
    let confirm_quote = this.pos.confirm_quote.clone();
    let restore_token = this
        .pos
        .pending_restore
        .as_ref()
        .and_then(|checkout_id| {
            this.pos
                .retry_tokens
                .iter()
                .find(|token| token.checkout_id == *checkout_id && token.may_have_committed)
        })
        .cloned();
    let checking_out = this.pos.checking_out;

    let mut page = div()
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(12.))
        .p(px(24.));

    page = page.child(
        div()
            .flex()
            .flex_row()
            .items_end()
            .justify_between()
            .child(page_heading(
                "THE COUNTER · POINT OF SALE",
                "Point of Sale",
                "Tap products into the cart, check the stock each line leaves behind, then commit the sale at the counter.",
            ))
            .child(badge("CASH DESK OPEN", yellow(), on_warning())),
    );
    if let Some(error) = &error {
        let (title, detail) = if loaded {
            (
                "Products could not be refreshed",
                format!("Showing the last loaded products. {error}"),
            )
        } else {
            ("Products could not be loaded", error.clone())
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
                            "pos-retry",
                            if loading { "Retrying…" } else { "Try again" },
                            BtnKind::Default,
                            BtnSize::Md,
                        )
                        .when(loading, |d| d.opacity(0.55))
                        .on_click(cx.listener(|this, _, _, cx| this.load_pos(cx, false))),
                    ),
                ),
        );
    }

    if view != LoadView::Ready {
        if view == LoadView::Loading {
            page = page.child(
                ticket().p(px(28.)).items_center().child(
                    div()
                        .font_family(mono())
                        .text_size(px(13.))
                        .text_color(ink_2())
                        .child("Loading products from Convex…"),
                ),
            );
        }
        return page.into_any_element();
    }

    let mut body = div()
        .flex()
        .flex_row()
        .gap(px(16.))
        .flex_1()
        .min_h(px(0.))
        .w_full();

    // Left: products
    let mut left = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .gap(px(10.))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(bold_text("Products", 22., ink()))
                .child(
                    div()
                        .font_family(mono())
                        .text_size(px(10.))
                        .text_color(muted())
                        .child("Prices in € · stock updates every 5 s"),
                ),
        );

    let mut chips = div().flex().flex_row().items_center().gap(px(6.));
    for (value, label) in [
        ("all", "All"),
        ("onigiri", "Onigiri"),
        ("food", "Food"),
        ("snacks", "Snacks"),
        ("other", "Other"),
    ] {
        let active = filter == value;
        let value_owned = value.to_string();
        chips = chips.child(filter_chip(
            format!("pos-cat-{value}"),
            label,
            active,
            cx.listener(move |this, _, _, cx| this.pos_set_category(&value_owned, cx)),
        ));
    }
    left = left.child(chips);

    let mut catalog = div()
        .id("pos-catalog-scroll")
        .flex()
        .flex_row()
        .flex_wrap()
        .content_start()
        .items_start()
        .gap(px(10.))
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scrollbar();

    let shown: Vec<&Product> = products
        .iter()
        .filter(|p| filter == "all" || p.category == filter)
        .collect();
    if shown.is_empty() {
        catalog = catalog.child(empty_state(
            "◌",
            "Nothing to sell here",
            if filter == "all" {
                "No products are available."
            } else {
                "No products are available in this category."
            },
        ));
    } else {
        for product in shown {
            let in_cart = lines
                .iter()
                .find(|line| line.id == product.id)
                .map(|line| line.quantity)
                .unwrap_or(0);
            catalog = catalog.child(pos_product_card(product, in_cart, is_helper, busy, cx));
        }
    }
    left = left.child(catalog);

    // Right: cart panel
    let cart_panel = render_cart_panel(this, cx);
    body = body.child(left).child(cart_panel);
    page = page.child(body);

    if let Some(quote) = &confirm_quote {
        let overlay_card = render_confirm_overlay(quote, is_helper, checking_out, cx);
        page = page.child(modal_overlay(overlay_card));
    }
    if let Some(target) = &restore_token {
        let overlay_card = render_restore_overlay(&lines, is_helper, target, cx);
        page = page.child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(overlay())
                .child(overlay_card),
        );
    }

    let _ = CoreError::rejected("");
    page.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cart::PricedLine;

    fn product(amount: i64) -> Product {
        Product {
            id: "p1".to_string(),
            productname: "Onigiri".to_string(),
            picture: None,
            price: 3.0,
            helper_price: None,
            supply_cost: None,
            category: "onigiri".to_string(),
            supplier: "Otaku".to_string(),
            amount,
            updated_at: 0.0,
        }
    }

    fn pos_line(quantity: i64, amount: i64) -> PosLine {
        PosLine {
            id: "p1".to_string(),
            name: "Onigiri".to_string(),
            price_cents: 300,
            helper_cents: None,
            amount,
            category: "onigiri".to_string(),
            quantity,
        }
    }

    fn quote(amount: i64, quantity: i64) -> PricedQuote {
        PricedQuote {
            lines: vec![PricedLine {
                product: product(amount),
                quantity,
                unit_cents: 300,
                line_cents: 300 * quantity,
            }],
            total_cents: 300 * quantity,
        }
    }

    #[test]
    fn quantity_stepper_decrements_without_clamping_to_stock() {
        assert_eq!(stepped_quantity(5, -1, Some(3)), 4);
        assert_eq!(stepped_quantity(4, -1, Some(3)), 3);
        assert_eq!(stepped_quantity(1, -1, Some(3)), 0);
    }

    #[test]
    fn quantity_stepper_guards_missing_products_and_stock_cap() {
        assert_eq!(stepped_quantity(5, 1, Some(3)), 5);
        assert_eq!(stepped_quantity(2, 1, Some(3)), 3);
        assert_eq!(stepped_quantity(2, 1, None), 2);
        assert_eq!(stepped_quantity(2, -1, None), 1);
        assert_eq!(stepped_quantity(2, 1, Some(0)), 2);
    }

    #[test]
    fn quote_analysis_reports_real_shortage_without_clamping() {
        let lines = vec![pos_line(5, 3)];
        let (quote_lines, shortages, changed) = analyze_quote(&lines, &quote(3, 5));
        assert!(!changed);
        assert_eq!(quote_lines[0].stock_after, -2);
        assert_eq!(
            shortages,
            vec![StockShortage {
                name: "Onigiri".to_string(),
                requested: 5,
                available: 3,
            }]
        );
        assert_eq!(shortages[0].shortfall(), 2);
        assert_eq!(
            format_shortages(&shortages).as_deref(),
            Some("“Onigiri” needs 5 but only 3 in stock (2 short)")
        );
    }

    #[test]
    fn quote_analysis_detects_price_and_stock_changes() {
        let lines = vec![pos_line(2, 3)];
        let (quote_lines, shortages, changed) = analyze_quote(&lines, &quote(5, 2));
        assert!(changed);
        assert!(shortages.is_empty());
        assert_eq!(quote_lines[0].stock_after, 3);
    }

    #[test]
    fn retry_tokens_are_kept_per_cart_signature_until_confirmed() {
        let mut state = PosState::new();
        let first = state.upsert_attempt_token("a", vec![pos_line(1, 5)], false);
        let second = state.upsert_attempt_token("b", vec![pos_line(2, 5)], true);
        assert_ne!(first.checkout_id, second.checkout_id);
        assert_eq!(state.retry_tokens.len(), 2);

        let same = state.upsert_attempt_token("a", vec![pos_line(3, 5)], false);
        assert_eq!(same.checkout_id, first.checkout_id);
        assert_eq!(same.lines[0].quantity, 3);
        assert_eq!(state.retry_tokens.len(), 2);

        state.set_token_unconfirmed(&first.checkout_id, true);
        assert!(
            state
                .token_for("a")
                .is_some_and(|token| token.may_have_committed)
        );

        state.remove_token(&second.checkout_id);
        assert_eq!(state.retry_tokens.len(), 1);
        assert!(state.retry_tokens[0].may_have_committed);
        assert_eq!(state.retry_tokens[0].checkout_id, first.checkout_id);

        state.remove_token(&first.checkout_id);
        assert!(state.retry_tokens.is_empty());
    }

    #[test]
    fn unconfirmed_checkout_token_survives_session_reset() {
        let mut state = PosState::new();
        state.lines = vec![pos_line(1, 5)];
        state.is_helper = true;
        state.checking_out = true;
        state.alert = Some(PosAlert {
            kind: NoticeKind::Warning,
            title: "Unconfirmed".to_string(),
            message: "Check Sales records.".to_string(),
        });
        let token = state.upsert_attempt_token("a", vec![pos_line(2, 5)], true);
        state.set_token_unconfirmed(&token.checkout_id, true);

        state.reset_for_session();

        assert!(state.lines.is_empty());
        assert!(!state.is_helper);
        assert!(state.alert.is_none());
        assert_eq!(state.category_filter, "all");
        assert!(state.checking_out);
        assert!(state.busy());
        let kept = state
            .token_for("a")
            .expect("unconfirmed checkout token survives session reset");
        assert_eq!(kept.checkout_id, token.checkout_id);
        assert!(kept.may_have_committed);

        state.finish_stale_checkout(
            &token.checkout_id,
            true,
            &Ok(CheckoutResult {
                total: 5.0,
                duplicate: false,
            }),
        );
        assert!(!state.checking_out);
        assert!(state.token_for("a").is_none());
    }

    #[test]
    fn stale_checkout_results_update_retry_tokens() {
        let mut state = PosState::new();
        let success_token = state.upsert_attempt_token("a", vec![pos_line(1, 5)], false);
        state.set_token_unconfirmed(&success_token.checkout_id, true);
        assert!(!state.finish_stale_checkout(
            &success_token.checkout_id,
            true,
            &Ok(CheckoutResult {
                total: 5.0,
                duplicate: false,
            }),
        ));
        assert!(state.token_for("a").is_none());

        let unconfirmed_token = state.upsert_attempt_token("b", vec![pos_line(1, 5)], false);
        assert!(state.finish_stale_checkout(
            &unconfirmed_token.checkout_id,
            false,
            &Err(CoreError::unconfirmed("connection lost")),
        ));
        assert!(
            state
                .token_for("b")
                .is_some_and(|token| token.may_have_committed)
        );

        assert!(state.finish_stale_checkout(
            &unconfirmed_token.checkout_id,
            true,
            &Err(CoreError::precondition("prices changed")),
        ));
        assert!(
            state
                .token_for("b")
                .is_some_and(|token| token.may_have_committed)
        );

        assert!(!state.finish_stale_checkout(
            &unconfirmed_token.checkout_id,
            true,
            &Err(CoreError::rejected("server refused the sale")),
        ));
        assert!(
            state
                .token_for("b")
                .is_some_and(|token| !token.may_have_committed)
        );
    }
}
