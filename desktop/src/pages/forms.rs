use gpui_kit::component::Disableable as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, Entity, IntoElement, ParentElement, Styled, Window, div,
    px, relative,
};
use serde_json::json;

use crate::app::{AppRoot, NoticeKind};
use crate::core::convex::CreateFormItem;
use crate::core::export::write_csv;
use crate::core::format::{
    cents_from_amount, csv_row, eur, fmt_csv_datetime, fmt_date, fmt_datetime, local_date_ms,
    local_datetime_ms, money_input, now_ms, parse_day, parse_money_cents, section_label,
    sentence_prefix, slugify, today_input,
};
use crate::core::models::{CreateFormResult, PreorderForm, PrepTotal, Product, Submission};
use crate::core::pricing::OnigiriPricingState;
use crate::core::{CoreError, CoreResult};
use crate::pages::{LoadView, load_view};
use crate::ui::input::TextInput;
use crate::ui::theme::*;
use crate::ui::widgets::*;

#[derive(Clone)]
pub struct FormBuilderState {
    pub name: Entity<TextInput>,
    pub event_date: Entity<TextInput>,
    pub close_date: Entity<TextInput>,
    pub close_time: Entity<TextInput>,
    pub include_food: bool,
    pub include_snacks: bool,
    pub is_active: bool,
    pub items: Vec<(String, String)>, // (product_id, section)
    pub create_token: String,
    pub saving: bool,
    pub error: Option<String>,
    pub unconfirmed: Option<String>,
    pub conflict: Option<String>,
}

impl FormBuilderState {
    pub fn locked(&self) -> bool {
        self.unconfirmed.is_some() || self.conflict.is_some()
    }
}

/// Derived save state for the preorder form builder. An unconfirmed create
/// keeps fields locked so the create fingerprint stays stable but must remain
/// retryable; only an in-flight save, real conflict, or pricing block disables save.
#[derive(Clone, Copy)]
pub struct FormSaveGate {
    pub saving: bool,
    pub unconfirmed: bool,
    pub conflict: bool,
    pub pricing_blocked: bool,
}

impl FormSaveGate {
    pub fn fields_locked(self) -> bool {
        self.saving || self.unconfirmed || self.conflict
    }

    pub fn save_click_allowed(self) -> bool {
        !self.saving && !self.conflict
    }

    pub fn save_disabled(self) -> bool {
        !self.save_click_allowed() || self.pricing_blocked
    }

    pub fn save_label(self) -> &'static str {
        if self.saving {
            if self.unconfirmed {
                "Retrying form save…"
            } else {
                "Saving form…"
            }
        } else if self.conflict {
            "Close and check forms"
        } else if self.unconfirmed {
            "Retry save"
        } else {
            "Save form"
        }
    }
}

pub struct PendingRemove {
    pub submission: Submission,
    pub busy: bool,
    pub error: Option<String>,
}

pub struct PendingSupplyCost {
    pub form_id: String,
    pub product_id: String,
    pub product_name: String,
    pub input: Entity<TextInput>,
    pub saving: bool,
    pub validation_error: Option<String>,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct FormsState {
    pub forms: Vec<PreorderForm>,
    pub products: Vec<Product>,
    pub pricing: OnigiriPricingState,
    pub loading: bool,
    pub loaded_once: bool,
    pub error: Option<String>,
    pub products_error: Option<String>,
    pub selected_form_id: Option<String>,
    pub review_loading: bool,
    pub review_loaded: bool,
    pub totals_loaded: bool,
    pub submissions_loaded: bool,
    pub totals: Vec<PrepTotal>,
    pub submissions: Vec<Submission>,
    pub totals_error: Option<String>,
    pub submissions_error: Option<String>,
    pub prep_totals_reloading: bool,
    pub builder: Option<FormBuilderState>,
    pub builder_seq: u64,
    pub pending_remove: Option<PendingRemove>,
    pub pending_supply_cost: Option<PendingSupplyCost>,
    pub action_busy_form: Option<String>,
    pub exporting_totals: bool,
    pub exporting_orders: bool,
    pub review_seq: u64,
    pub prep_seq: u64,
}

/// Parses the supply-cost editor input: empty clears the snapshot to unknown,
/// otherwise parses a non-negative euro amount into cents.
pub fn parse_supply_cost_input(input: &str) -> Result<Option<i64>, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    parse_money_cents(trimmed).map(Some).map_err(|_| {
        "Enter a valid non-negative supply cost with up to two decimals or leave it empty."
            .to_string()
    })
}

pub fn supply_cost_args(
    form_id: &str,
    product_id: &str,
    supply_cents: Option<i64>,
) -> serde_json::Value {
    json!({
        "formId": form_id,
        "productId": product_id,
        "supplyCost": supply_cents.map(|cents| cents as f64 / 100.0),
    })
}

fn close_text(form: &PreorderForm) -> String {
    match form.close_at {
        None => "No closing time".to_string(),
        Some(ts) => format!("Closes {}", fmt_datetime(ts.round() as i64)),
    }
}

fn status_of(form: &PreorderForm, now: i64) -> (&'static str, &'static str) {
    form.status(now)
}

fn preorder_base_url(this: &AppRoot) -> String {
    this.config
        .preorder_public_url
        .trim_end_matches('/')
        .to_string()
}

pub fn supply_summary(totals: &[PrepTotal]) -> Option<(String, bool)> {
    if totals.is_empty() {
        return None;
    }
    let all_known = totals.iter().all(|t| t.total_supply_cost.is_some());
    let known: i64 = totals
        .iter()
        .filter_map(|t| t.total_supply_cost.map(cents_from_amount))
        .sum();
    Some(if all_known {
        (format!("Supply cost total: {}", eur(known)), true)
    } else {
        (
            format!("Incomplete — {} for items with known costs", eur(known)),
            false,
        )
    })
}

pub fn totals_csv(totals: &[PrepTotal]) -> String {
    let headers = [
        "Section",
        "Product",
        "Ordered quantity",
        "Unit supply cost",
        "Total supply cost",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect::<Vec<_>>();
    let mut lines = vec![csv_row(&headers)];
    for item in totals {
        lines.push(csv_row(&[
            section_label(&item.section),
            item.product_name.clone(),
            item.total_quantity.to_string(),
            item.unit_supply_cost
                .map(|v| eur(cents_from_amount(v)))
                .unwrap_or_else(|| "Unknown".to_string()),
            item.total_supply_cost
                .map(|v| eur(cents_from_amount(v)))
                .unwrap_or_else(|| "Unknown".to_string()),
        ]));
    }
    lines.join("\r\n")
}

pub fn orders_csv(submissions: &[Submission]) -> String {
    let headers = [
        "Order time",
        "First name",
        "Last name",
        "Helper",
        "Product",
        "Quantity",
        "Items in order",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect::<Vec<_>>();
    let mut lines = vec![csv_row(&headers)];
    for submission in submissions {
        let time = fmt_csv_datetime(submission.creation_time.round() as i64);
        let helper = if submission.is_helper { "Yes" } else { "No" };
        let count = submission.total_quantity().to_string();
        for item in &submission.items {
            lines.push(csv_row(&[
                time.clone(),
                submission.first_name.clone(),
                submission.last_name.clone(),
                helper.to_string(),
                item.product_name.clone(),
                item.quantity.to_string(),
                count.clone(),
            ]));
        }
    }
    lines.join("\r\n")
}

impl AppRoot {
    fn forms_mutating(&self) -> bool {
        self.forms.builder.as_ref().is_some_and(|b| b.saving)
            || self.forms.pending_remove.as_ref().is_some_and(|p| p.busy)
            || self
                .forms
                .pending_supply_cost
                .as_ref()
                .is_some_and(|p| p.saving)
            || self.forms.action_busy_form.is_some()
    }

    pub fn load_forms(&mut self, cx: &mut Context<Self>, silent: bool) {
        if self.forms.loading {
            return;
        }
        self.forms.loading = true;
        if !silent {
            self.forms.error = None;
        }
        cx.notify();
        let client = self.client.clone();
        self.spawn_session_task(
            cx,
            move || {
                let forms = client.fetch_forms();
                let products = client.fetch_all_products(false);
                let pricing = client.fetch_onigiri_pricing();
                Ok((forms, products, pricing))
            },
            |this, result, cx| {
                this.forms.loading = false;
                let Ok((forms, products, pricing)) = result else {
                    return;
                };
                if let Err(error) = &forms
                    && error.is_auth()
                {
                    this.on_auth_expired(cx);
                    return;
                }
                if let Err(error) = &products
                    && error.is_auth()
                {
                    this.on_auth_expired(cx);
                    return;
                }
                if let Err(error) = &pricing
                    && error.is_auth()
                {
                    this.on_auth_expired(cx);
                    return;
                }
                match forms {
                    Ok(forms) => {
                        this.forms.forms = forms;
                        this.forms.loaded_once = true;
                        this.forms.error = None;
                        // If a reviewed form vanished, leave the review.
                        if let Some(selected) = &this.forms.selected_form_id
                            && !this.forms.forms.iter().any(|f| &f.id == selected)
                        {
                            this.forms.selected_form_id = None;
                            this.forms.review_loaded = false;
                            this.forms.review_loading = false;
                            this.forms.review_seq = this.forms.review_seq.wrapping_add(1);
                            this.forms.prep_seq = this.forms.prep_seq.wrapping_add(1);
                            this.forms.totals_loaded = false;
                            this.forms.submissions_loaded = false;
                            this.forms.totals.clear();
                            this.forms.submissions.clear();
                            this.forms.totals_error = None;
                            this.forms.submissions_error = None;
                            this.forms.prep_totals_reloading = false;
                            if this.forms.pending_supply_cost.take().is_some() {
                                this._modal_subs.clear();
                            }
                        }
                    }
                    Err(error) => this.forms.error = Some(error.message),
                }
                match products {
                    Ok(products) => {
                        this.forms.products = products;
                        this.forms.products_error = None;
                    }
                    Err(error) => this.forms.products_error = Some(error.message),
                }
                this.forms.pricing = OnigiriPricingState::from_result(pricing);
                if this.forms.selected_form_id.is_some() {
                    this.load_review(cx, true);
                }
            },
        );
    }

    pub fn load_review(&mut self, cx: &mut Context<Self>, silent: bool) {
        let Some(form_id) = self.forms.selected_form_id.clone() else {
            return;
        };
        if silent && self.forms.review_loading {
            return;
        }
        self.forms.review_seq = self.forms.review_seq.wrapping_add(1);
        let seq = self.forms.review_seq;
        self.forms.prep_seq = self.forms.prep_seq.wrapping_add(1);
        let prep_seq = self.forms.prep_seq;
        self.forms.review_loading = true;
        self.forms.prep_totals_reloading = false;
        if !silent {
            self.forms.totals_error = None;
            self.forms.submissions_error = None;
        }
        cx.notify();
        let client = self.client.clone();
        let requested_form_id = form_id.clone();
        self.spawn_session_task(
            cx,
            move || {
                let totals = client.fetch_prep_totals(&form_id);
                let submissions = client.fetch_submissions(&form_id);
                Ok((totals, submissions))
            },
            move |this, result, cx| {
                if this.forms.review_seq != seq {
                    return;
                }
                this.forms.review_loading = false;
                let Ok((totals, submissions)) = result else {
                    return;
                };
                let auth_failed = totals.as_ref().err().is_some_and(CoreError::is_auth)
                    || submissions.as_ref().err().is_some_and(CoreError::is_auth);
                if auth_failed {
                    this.on_auth_expired(cx);
                    return;
                }
                if this.forms.selected_form_id.as_deref() != Some(requested_form_id.as_str()) {
                    return;
                }
                if this.forms.prep_seq == prep_seq {
                    match totals {
                        Ok(totals) => {
                            this.forms.totals = totals;
                            this.forms.totals_loaded = true;
                            this.forms.totals_error = None;
                        }
                        Err(error) => this.forms.totals_error = Some(error.message),
                    }
                }
                match submissions {
                    Ok(submissions) => {
                        this.forms.submissions = submissions;
                        this.forms.submissions_loaded = true;
                        this.forms.submissions_error = None;
                    }
                    Err(error) => this.forms.submissions_error = Some(error.message),
                }
                this.forms.review_loaded = true;
            },
        );
    }

    /// Reloads only the preparation totals for the selected form, so a
    /// supply-cost edit does not wait on or replace the submitted-orders list.
    pub fn reload_prep_totals(&mut self, cx: &mut Context<Self>) {
        let Some(form_id) = self.forms.selected_form_id.clone() else {
            return;
        };
        self.forms.prep_seq = self.forms.prep_seq.wrapping_add(1);
        let seq = self.forms.prep_seq;
        self.forms.prep_totals_reloading = true;
        self.forms.totals_error = None;
        cx.notify();
        let client = self.client.clone();
        let requested_form_id = form_id.clone();
        self.spawn_session_task(
            cx,
            move || client.fetch_prep_totals(&form_id),
            move |this, result, cx| {
                if this.forms.prep_seq != seq {
                    return;
                }
                this.forms.prep_totals_reloading = false;
                if this.forms.selected_form_id.as_deref() != Some(requested_form_id.as_str()) {
                    return;
                }
                match result {
                    Ok(totals) => {
                        this.forms.totals = totals;
                        this.forms.totals_loaded = true;
                        this.forms.totals_error = None;
                    }
                    Err(error) => {
                        if error.is_auth() {
                            this.on_auth_expired(cx);
                        } else {
                            this.forms.totals_error = Some(error.message);
                        }
                    }
                }
            },
        );
    }

    pub fn forms_refresh(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.forms_mutating() {
            self.notify(
                "Wait for the current form change to finish before refreshing.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        self.load_forms(cx, false);
        if self.forms.selected_form_id.is_some() {
            self.load_review(cx, false);
        }
    }

    pub fn forms_select(&mut self, form_id: String, cx: &mut Context<Self>) {
        if self.forms_mutating() {
            self.notify(
                "Wait for the current form change to finish before switching forms.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        self.forms.selected_form_id = Some(form_id);
        self.forms.review_seq = self.forms.review_seq.wrapping_add(1);
        self.forms.prep_seq = self.forms.prep_seq.wrapping_add(1);
        self.forms.review_loaded = false;
        self.forms.review_loading = false;
        self.forms.totals_loaded = false;
        self.forms.submissions_loaded = false;
        self.forms.totals.clear();
        self.forms.submissions.clear();
        self.forms.totals_error = None;
        self.forms.submissions_error = None;
        self.forms.prep_totals_reloading = false;
        if self.forms.pending_supply_cost.take().is_some() {
            self._modal_subs.clear();
        }
        self.load_review(cx, false);
    }

    pub fn forms_back(&mut self, _: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.forms_mutating() {
            self.notify(
                "Wait for the current form change to finish before leaving this form.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        self.forms.selected_form_id = None;
        self.forms.review_seq = self.forms.review_seq.wrapping_add(1);
        self.forms.prep_seq = self.forms.prep_seq.wrapping_add(1);
        self.forms.review_loaded = false;
        self.forms.review_loading = false;
        self.forms.totals_loaded = false;
        self.forms.submissions_loaded = false;
        self.forms.totals.clear();
        self.forms.submissions.clear();
        self.forms.totals_error = None;
        self.forms.submissions_error = None;
        self.forms.prep_totals_reloading = false;
        self.forms.pending_remove = None;
        if self.forms.pending_supply_cost.take().is_some() {
            self._modal_subs.clear();
        }
        cx.notify();
    }

    pub fn forms_toggle_active(&mut self, form_id: String, activate: bool, cx: &mut Context<Self>) {
        if self.forms_mutating() {
            return;
        }
        if activate
            && let Some(form) = self.forms.forms.iter().find(|form| form.id == form_id)
            && form
                .close_at
                .is_some_and(|close_at| close_at <= now_ms() as f64)
        {
            self.notify(
                "This form’s closing time has passed. Create a new form to accept preorders again.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        self.forms.action_busy_form = Some(form_id.clone());
        cx.notify();
        let client = self.client.clone();
        self.spawn_session_task(
            cx,
            move || {
                client.mutate::<serde_json::Value>(
                    "preorders:setActive",
                    json!({ "formId": form_id, "isActive": activate }),
                )
            },
            move |this, result, cx| {
                this.forms.action_busy_form = None;
                match result {
                    Ok(_) => {
                        this.notify(
                            if activate {
                                "Preorder form enabled — its public link now accepts orders."
                            } else {
                                "Preorder form disabled — its public link no longer accepts orders."
                            },
                            NoticeKind::Success,
                            cx,
                        );
                        this.load_forms(cx, true);
                        if this.forms.selected_form_id.is_some() {
                            this.load_review(cx, true);
                        }
                    }
                    Err(error) => {
                        if error.is_auth() {
                            this.on_auth_expired(cx);
                        } else {
                            this.notify(error.message, NoticeKind::Error, cx);
                        }
                    }
                }
            },
        );
    }

    pub fn forms_toggle_clicked(
        &mut self,
        form_id: String,
        activate: bool,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.forms_toggle_active(form_id, activate, cx);
    }

    pub fn forms_copy_link(&mut self, form: &PreorderForm, cx: &mut Context<Self>) {
        let link = format!("{}/preorder/{}", preorder_base_url(self), form.slug);
        cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
        let (status, _) = status_of(form, now_ms());
        if status == "Open" {
            self.notify(
                format!("Public link copied: {link}"),
                NoticeKind::Success,
                cx,
            );
        } else {
            self.notify(
                format!(
                    "Public link copied — this form is {} and will not accept orders: {link}",
                    status.to_lowercase()
                ),
                NoticeKind::Warning,
                cx,
            );
        }
    }

    // ---------- builder ----------

    pub fn forms_open_builder(
        &mut self,
        _: &gpui_kit::ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.forms_mutating()
            || self.forms.builder.is_some()
            || self.forms.pending_remove.is_some()
        {
            return;
        }
        let name = self.modal_input(cx, window, "Spring event preorder", "");
        let event_date = self.modal_input(cx, window, "YYYY-MM-DD", "");
        let close_date = self.modal_input(cx, window, "YYYY-MM-DD (optional)", "");
        let close_time = self.modal_input(cx, window, "HH:MM", "18:00");
        let focus = name.clone();
        let create_token = self.form_create_token.current();
        self.forms.builder_seq = self.forms.builder_seq.wrapping_add(1);
        self.forms.builder = Some(FormBuilderState {
            name,
            event_date,
            close_date,
            close_time,
            include_food: false,
            include_snacks: false,
            is_active: false,
            items: Vec::new(),
            create_token,
            saving: false,
            error: None,
            unconfirmed: None,
            conflict: None,
        });
        cx.notify();
        focus.update(cx, |state, cx| state.focus(window, cx));
    }

    pub fn forms_close_builder(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.forms_try_close_builder(cx);
    }

    /// Closes the builder through its normal path. Returns false while a save
    /// is in flight; unconfirmed creates and conflicts refresh forms and warn.
    pub fn forms_try_close_builder(&mut self, cx: &mut Context<Self>) -> bool {
        if self.forms.builder.as_ref().is_some_and(|b| b.saving) {
            self.notify(
                "Wait for the form save to finish before closing.",
                NoticeKind::Warning,
                cx,
            );
            return false;
        }
        let needs_refresh = self
            .forms
            .builder
            .as_ref()
            .is_some_and(FormBuilderState::locked);
        self.forms.builder_seq = self.forms.builder_seq.wrapping_add(1);
        self.forms.builder = None;
        self._modal_subs.clear();
        if needs_refresh {
            self.load_forms(cx, true);
            self.notify(
                "The last create attempt needs review. Forms are refreshing — check the list before creating the form again.",
                NoticeKind::Warning,
                cx,
            );
        }
        cx.notify();
        true
    }

    /// Closes the builder only when it is still the one that started the save.
    pub fn builder_force_close(&mut self, builder_seq: u64, cx: &mut Context<Self>) -> bool {
        if self.forms.builder_seq != builder_seq {
            return false;
        }
        self.forms.builder_seq = self.forms.builder_seq.wrapping_add(1);
        self.forms.builder = None;
        self._modal_subs.clear();
        cx.notify();
        true
    }

    fn builder_set_error(
        &mut self,
        builder_seq: u64,
        error: CoreError,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.forms.builder_seq != builder_seq || self.forms.builder.is_none() {
            return false;
        }
        let replacement_token = self.form_create_token.resolve_error(&error);
        let rejected = error.is_rejected();
        let message = error.message;
        {
            let Some(builder) = self.forms.builder.as_mut() else {
                return false;
            };
            if let Some(token) = replacement_token {
                builder.create_token = token;
            }
            builder.saving = false;
            if rejected && !message.contains("already used with different") {
                builder.error = Some(message);
                builder.unconfirmed = None;
                builder.conflict = None;
            } else if rejected {
                builder.error = None;
                builder.unconfirmed = None;
                builder.conflict = Some(message);
            } else {
                builder.error = None;
                builder.conflict = None;
                builder.unconfirmed = Some(message);
            }
        }
        cx.notify();
        true
    }

    pub fn builder_toggle_food(&mut self, cx: &mut Context<Self>) {
        if let Some(builder) = self.forms.builder.as_mut() {
            if builder.saving || builder.locked() {
                return;
            }
            builder.include_food = !builder.include_food;
            if !builder.include_food {
                builder.items.retain(|(_, section)| section != "food");
            }
            builder.error = None;
            cx.notify();
        }
    }

    pub fn builder_toggle_snacks(&mut self, cx: &mut Context<Self>) {
        if let Some(builder) = self.forms.builder.as_mut() {
            if builder.saving || builder.locked() {
                return;
            }
            builder.include_snacks = !builder.include_snacks;
            if !builder.include_snacks {
                builder.items.retain(|(_, section)| section != "snacks");
            }
            builder.error = None;
            cx.notify();
        }
    }

    pub fn builder_toggle_active(&mut self, cx: &mut Context<Self>) {
        if let Some(builder) = self.forms.builder.as_mut() {
            if builder.saving || builder.locked() {
                return;
            }
            builder.is_active = !builder.is_active;
            builder.error = None;
            cx.notify();
        }
    }

    pub fn builder_add_product(
        &mut self,
        product_id: String,
        section: String,
        cx: &mut Context<Self>,
    ) {
        let Some(builder) = self.forms.builder.as_mut() else {
            return;
        };
        if builder.saving || builder.locked() {
            return;
        }
        let valid = self
            .forms
            .products
            .iter()
            .any(|p| p.id == product_id && p.category == section);
        if valid && !builder.items.iter().any(|(id, _)| id == &product_id) {
            builder.items.push((product_id, section));
            builder.error = None;
            cx.notify();
        }
    }

    pub fn builder_remove_product(&mut self, product_id: String, cx: &mut Context<Self>) {
        let Some(builder) = self.forms.builder.as_mut() else {
            return;
        };
        if builder.saving || builder.locked() {
            return;
        }
        builder.items.retain(|(id, _)| id != &product_id);
        cx.notify();
    }

    pub fn builder_save(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(builder) = self.forms.builder.as_ref() else {
            return;
        };
        let gate = FormSaveGate {
            saving: builder.saving,
            unconfirmed: builder.unconfirmed.is_some(),
            conflict: builder.conflict.is_some(),
            pricing_blocked: false,
        };
        if !gate.save_click_allowed() {
            return;
        }
        let name = builder.name.read(cx).value().trim().to_string();
        let event_raw = builder.event_date.read(cx).value();
        let close_date_raw = builder.close_date.read(cx).value();
        let close_time_raw = builder.close_time.read(cx).value();
        let include_food = builder.include_food;
        let include_snacks = builder.include_snacks;
        let is_active = builder.is_active;
        let items = builder.items.clone();
        let create_token = builder.create_token.clone();
        let set_error = |this: &mut Self, message: String, cx: &mut Context<Self>| {
            if let Some(builder) = this.forms.builder.as_mut() {
                builder.saving = false;
                builder.error = Some(message);
                cx.notify();
            }
        };

        if let Some(reason) = self.forms.pricing.onigiri_save_block_reason() {
            return set_error(
                self,
                format!("{reason} Refresh forms and try again before creating a preorder form."),
                cx,
            );
        }

        if name.is_empty() {
            return set_error(self, "Enter a form name.".to_string(), cx);
        }
        if name.chars().count() > 120 {
            return set_error(
                self,
                "Form name must be at most 120 characters.".to_string(),
                cx,
            );
        }
        let event_date = match parse_day(&event_raw) {
            Ok(date) => date,
            Err(message) => return set_error(self, format!("Event date: {message}"), cx),
        };
        let event_ms = match local_date_ms(event_date) {
            Ok(ms) => ms,
            Err(message) => return set_error(self, message, cx),
        };
        let close_date_raw = close_date_raw.trim().to_string();
        let close_at_ms: Option<i64> = if close_date_raw.is_empty() {
            None
        } else {
            let close_date = match parse_day(&close_date_raw) {
                Ok(date) => date,
                Err(message) => return set_error(self, format!("Close date: {message}"), cx),
            };
            let close_time = close_time_raw.trim().to_string();
            if close_time.is_empty() {
                return set_error(
                    self,
                    "Choose a closing time, or clear the closing date to leave the form open."
                        .to_string(),
                    cx,
                );
            }
            let mut parts = close_time.split(':');
            let hour = parts.next().and_then(|v| v.parse::<u32>().ok());
            let minute = parts.next().and_then(|v| v.parse::<u32>().ok());
            let (Some(hour), Some(minute)) = (hour, minute) else {
                return set_error(
                    self,
                    "Closing time must be HH:MM (for example 18:00).".to_string(),
                    cx,
                );
            };
            if parts.next().is_some() || hour > 23 || minute > 59 {
                return set_error(
                    self,
                    "Closing time must be HH:MM (for example 18:00).".to_string(),
                    cx,
                );
            }
            let close_ms = match local_datetime_ms(close_date, hour, minute) {
                Ok(ms) => ms,
                Err(message) => return set_error(self, message, cx),
            };
            if is_active && close_ms <= now_ms() {
                return set_error(
                    self,
                    "An active form must close in the future.".to_string(),
                    cx,
                );
            }
            Some(close_ms)
        };
        if items.is_empty() {
            return set_error(
                self,
                "Add at least one Onigiri product to the menu.".to_string(),
                cx,
            );
        }
        let mut has_onigiri = false;
        let mut seen = std::collections::HashSet::new();
        for (product_id, section) in &items {
            if !seen.insert(product_id.clone()) {
                return set_error(
                    self,
                    "Each product can only appear once per form.".to_string(),
                    cx,
                );
            }
            let Some(product) = self.forms.products.iter().find(|p| &p.id == product_id) else {
                return set_error(
                    self,
                    "A selected product no longer exists. Remove it and try again.".to_string(),
                    cx,
                );
            };
            if product.category != *section {
                return set_error(
                    self,
                    format!(
                        "{} is no longer categorized as {}.",
                        product.productname,
                        section_label(section)
                    ),
                    cx,
                );
            }
            match section.as_str() {
                "onigiri" => has_onigiri = true,
                "food" if !include_food => {
                    return set_error(
                        self,
                        "Enable the Food section or remove its items.".to_string(),
                        cx,
                    );
                }
                "snacks" if !include_snacks => {
                    return set_error(
                        self,
                        "Enable the Snacks section or remove its items.".to_string(),
                        cx,
                    );
                }
                _ => {}
            }
        }
        if !has_onigiri {
            return set_error(
                self,
                "At least one Onigiri product is required.".to_string(),
                cx,
            );
        }
        let items_payload: Vec<CreateFormItem> = items
            .iter()
            .map(|(product_id, section)| CreateFormItem {
                product_id: product_id.clone(),
                section: section.clone(),
            })
            .collect();
        let builder_seq = self.forms.builder_seq;
        if let Some(builder) = self.forms.builder.as_mut() {
            builder.saving = true;
            builder.error = None;
        }
        cx.notify();

        let client = self.client.clone();
        let form_name = name.clone();
        self.spawn_session_task(
            cx,
            move || -> CoreResult<CreateFormResult> {
                client.create_form(
                    &create_token,
                    &name,
                    event_ms,
                    close_at_ms,
                    include_food,
                    include_snacks,
                    is_active,
                    &items_payload,
                )
            },
            move |this, result, cx| match result {
                Ok(created) => {
                    this.form_create_token.clear();
                    this.builder_force_close(builder_seq, cx);
                    let duplicate_note = if created.duplicate {
                        " (already saved — no duplicate created)"
                    } else {
                        ""
                    };
                    this.notify(
                        if is_active {
                            format!(
                                "Preorder form “{form_name}” created{duplicate_note} and active. Public link: {}/preorder/{}",
                                preorder_base_url(this),
                                created.slug
                            )
                        } else {
                            format!("Preorder form “{form_name}” created{duplicate_note} inactive — enable it before sharing its public link.")
                        },
                        NoticeKind::Success,
                        cx,
                    );
                    this.forms.selected_form_id = Some(created.form_id);
                    this.forms.review_loaded = false;
                    this.forms.review_loading = false;
                    this.forms.totals_loaded = false;
                    this.forms.submissions_loaded = false;
                    this.forms.totals.clear();
                    this.forms.submissions.clear();
                    this.load_forms(cx, true);
                    this.load_review(cx, false);
                }
                Err(error) => {
                    if error.is_auth() {
                        this.on_auth_expired(cx);
                    } else {
                        let message = error.message.clone();
                        if !this.builder_set_error(builder_seq, error, cx) {
                            this.notify(
                                format!("Could not create preorder form “{form_name}”: {message}"),
                                NoticeKind::Error,
                                cx,
                            );
                        }
                    }
                }
            },
        );
    }

    // ---------- review ----------

    pub fn forms_export_totals(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.forms.exporting_totals {
            return;
        }
        if self.forms.review_loading {
            self.notify(
                "Preparation totals are still loading. Try exporting again once they finish.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        if self.forms.totals_error.is_some() {
            self.notify(
                if self.forms.totals_loaded {
                    "Preparation totals could not be refreshed. Refresh and try again before exporting."
                } else {
                    "Preparation totals could not be loaded. Refresh and try again before exporting."
                },
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        if !self.forms.totals_loaded {
            self.notify(
                "Preparation totals have not loaded yet.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        if self.forms.totals.is_empty() {
            self.notify(
                "No preparation totals are available to export for this form.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        let Some(form) = self.current_review_form(cx) else {
            return;
        };
        let slug = {
            let s = slugify(&form.name);
            if s.is_empty() { "form".to_string() } else { s }
        };
        let csv = totals_csv(&self.forms.totals);
        let filename = format!("preorder-{slug}-{}-totals.csv", today_input());
        self.forms.exporting_totals = true;
        cx.notify();
        self.spawn_session_task(
            cx,
            move || write_csv(&filename, &csv),
            |this, result, cx| {
                this.forms.exporting_totals = false;
                match result {
                    Ok(path) => this.notify(
                        format!("Totals CSV saved to {}", path.display()),
                        NoticeKind::Success,
                        cx,
                    ),
                    Err(error) => this.notify(error.message, NoticeKind::Error, cx),
                }
            },
        );
    }

    pub fn forms_export_orders(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.forms.exporting_orders {
            return;
        }
        if self.forms.review_loading {
            self.notify(
                "Submitted orders are still loading. Try exporting again once they finish.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        if self.forms.submissions_error.is_some() {
            self.notify(
                if self.forms.submissions_loaded {
                    "Submitted orders could not be refreshed. Refresh and try again before exporting."
                } else {
                    "Submitted orders could not be loaded. Refresh and try again before exporting."
                },
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        if !self.forms.submissions_loaded {
            self.notify(
                "Submitted orders have not loaded yet.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        if self.forms.submissions.is_empty() {
            self.notify(
                "No ordered items to export for this form. The preparation totals export is still available.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        let Some(form) = self.current_review_form(cx) else {
            return;
        };
        let slug = {
            let s = slugify(&form.name);
            if s.is_empty() { "form".to_string() } else { s }
        };
        let csv = orders_csv(&self.forms.submissions);
        let filename = format!("preorder-{slug}-{}-orders.csv", today_input());
        self.forms.exporting_orders = true;
        cx.notify();
        self.spawn_session_task(
            cx,
            move || write_csv(&filename, &csv),
            |this, result, cx| {
                this.forms.exporting_orders = false;
                match result {
                    Ok(path) => this.notify(
                        format!("Orders CSV saved to {}", path.display()),
                        NoticeKind::Success,
                        cx,
                    ),
                    Err(error) => this.notify(error.message, NoticeKind::Error, cx),
                }
            },
        );
    }

    fn current_review_form(&self, cx: &Context<Self>) -> Option<PreorderForm> {
        let _ = cx;
        let selected = self.forms.selected_form_id.as_ref()?;
        self.forms.forms.iter().find(|f| &f.id == selected).cloned()
    }

    pub fn review_ask_supply_cost(
        &mut self,
        item: PrepTotal,
        _: &gpui_kit::ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.forms_mutating()
            || self.forms.prep_totals_reloading
            || self.forms.builder.is_some()
            || self.forms.pending_remove.is_some()
            || self.forms.pending_supply_cost.is_some()
        {
            return;
        }
        let Some(form_id) = self.forms.selected_form_id.clone() else {
            return;
        };
        let initial = item.unit_supply_cost.map(money_input).unwrap_or_default();
        let input = self.modal_input(cx, window, "0,00", &initial);
        let focus = input.clone();
        self.forms.pending_supply_cost = Some(PendingSupplyCost {
            form_id,
            product_id: item.product_id,
            product_name: item.product_name,
            input,
            saving: false,
            validation_error: None,
            error: None,
        });
        cx.notify();
        focus.update(cx, |state, cx| state.focus(window, cx));
    }

    pub fn review_cancel_supply_cost(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .forms
            .pending_supply_cost
            .as_ref()
            .is_some_and(|pending| pending.saving)
        {
            self.notify(
                "Wait for the supply cost update to finish before closing.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        self.forms.pending_supply_cost = None;
        self._modal_subs.clear();
        cx.notify();
    }

    pub fn review_save_supply_cost(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pending) = self.forms.pending_supply_cost.as_ref() else {
            return;
        };
        if pending.saving {
            return;
        }
        let form_id = pending.form_id.clone();
        let product_id = pending.product_id.clone();
        let product_name = pending.product_name.clone();
        let input = pending.input.read(cx).value().to_string();
        let supply_cents = match parse_supply_cost_input(&input) {
            Ok(value) => value,
            Err(message) => {
                if let Some(pending) = self.forms.pending_supply_cost.as_mut() {
                    pending.validation_error = Some(message);
                    pending.error = None;
                }
                cx.notify();
                return;
            }
        };
        if let Some(pending) = self.forms.pending_supply_cost.as_mut() {
            pending.saving = true;
            pending.validation_error = None;
            pending.error = None;
        }
        cx.notify();
        let client = self.client.clone();
        let args = supply_cost_args(&form_id, &product_id, supply_cents);
        self.spawn_session_task(
            cx,
            move || {
                client.mutate::<serde_json::Value>("preorders:updateFormItemSupplyCost", args)
            },
            move |this, result, cx| match result {
                Ok(_) => {
                    let still_same = this
                        .forms
                        .pending_supply_cost
                        .as_ref()
                        .is_some_and(|pending| {
                            pending.form_id == form_id && pending.product_id == product_id
                        });
                    if still_same {
                        this.forms.pending_supply_cost = None;
                        this._modal_subs.clear();
                        let message = match supply_cents {
                            Some(cents) => {
                                format!("Set {} to {} each for this form.", product_name, eur(cents))
                            }
                            None => format!(
                                "Cleared the supply cost for {product_name}; preparation totals are incomplete until a cost is set."
                            ),
                        };
                        this.notify(message, NoticeKind::Success, cx);
                    }
                    if this.forms.selected_form_id.as_deref() == Some(form_id.as_str()) {
                        this.reload_prep_totals(cx);
                    }
                }
                Err(error) => {
                    if error.is_auth() {
                        this.on_auth_expired(cx);
                        return;
                    }
                    let message = error.message;
                    if let Some(pending) = this.forms.pending_supply_cost.as_mut()
                        && pending.form_id == form_id
                        && pending.product_id == product_id
                    {
                        pending.saving = false;
                        pending.error = Some(message);
                    } else {
                        this.notify(
                            format!(
                                "Could not update the supply cost for {product_name}: {message}"
                            ),
                            NoticeKind::Error,
                            cx,
                        );
                    }
                }
            },
        );
    }

    pub fn review_ask_remove(
        &mut self,
        submission: Submission,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.forms_mutating()
            || self.forms.builder.is_some()
            || self.forms.pending_remove.is_some()
            || self.forms.pending_supply_cost.is_some()
        {
            return;
        }
        self.forms.pending_remove = Some(PendingRemove {
            submission,
            busy: false,
            error: None,
        });
        cx.notify();
    }

    pub fn review_cancel_remove(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.forms.pending_remove.as_ref().is_some_and(|p| p.busy) {
            self.notify(
                "Wait for the preorder removal to finish before closing.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        self.forms.pending_remove = None;
        cx.notify();
    }

    pub fn review_confirm_remove(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pending) = self.forms.pending_remove.as_ref() else {
            return;
        };
        if pending.busy {
            return;
        }
        let submission_id = pending.submission.id.clone();
        let request_submission_id = submission_id.clone();
        let name = pending.submission.full_name();
        if let Some(pending) = self.forms.pending_remove.as_mut() {
            pending.busy = true;
            pending.error = None;
        }
        cx.notify();
        let client = self.client.clone();
        self.spawn_session_task(
            cx,
            move || {
                client.mutate::<serde_json::Value>(
                    "preorders:removeSubmission",
                    json!({ "submissionId": request_submission_id }),
                )
            },
            move |this, result, cx| match result {
                Ok(_) => {
                    if this
                        .forms
                        .pending_remove
                        .as_ref()
                        .is_some_and(|pending| pending.submission.id == submission_id)
                    {
                        this.forms.pending_remove = None;
                    }
                    this.notify(
                        format!("Preorder removed for {name}. Preparation totals and the submission count were reduced."),
                        NoticeKind::Success,
                        cx,
                    );
                    this.load_review(cx, true);
                }
                Err(error) => {
                    if error.is_auth() {
                        this.on_auth_expired(cx);
                    } else if this
                        .forms
                        .pending_remove
                        .as_ref()
                        .is_some_and(|pending| pending.submission.id == submission_id)
                    {
                        if let Some(pending) = this.forms.pending_remove.as_mut() {
                            pending.busy = false;
                            pending.error = Some(error.message);
                        }
                    } else {
                        this.notify(
                            format!("Could not remove preorder for {name}: {}", error.message),
                            NoticeKind::Error,
                            cx,
                        );
                    }
                }
            },
        );
    }
}

fn review_button(button: Button, enabled: bool) -> Button {
    button
        .disabled(!enabled)
        .when(!enabled, |d| d.opacity(0.45))
}

pub fn render_forms(this: &mut AppRoot, cx: &mut Context<AppRoot>) -> AnyElement {
    let mut root = div().relative().size_full();
    let content = if this.forms.selected_form_id.is_some() {
        render_review(this, cx)
    } else {
        render_forms_list(this, cx)
    };
    root = root.child(content);

    let overlay_card = if let Some(builder) = this.forms.builder.clone() {
        Some(render_builder(this, cx, builder))
    } else if let Some(pending) = this.forms.pending_remove.as_ref() {
        let name = pending.submission.full_name();
        let quantity = pending.submission.total_quantity();
        let items = pending.submission.items_summary();
        let busy = pending.busy;
        let error = pending.error.clone();
        let card = ticket()
            .w(px(580.))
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
                            .child(bold_text("Remove preorder", 24., ink()))
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .text_color(ink_2())
                                    .child(format!(
                                        "This permanently removes the preorder from {name} ({quantity} {}). Preparation totals are reduced accordingly:",
                                        if quantity == 1 { "item" } else { "items" }
                                    )),
                            ),
                    )
                    .child(
                        button("remove-x", "×", BtnKind::Ghost, BtnSize::Sm)
                            .when(busy, |d| d.opacity(0.45))
                            .on_click(cx.listener(AppRoot::review_cancel_remove)),
                    ),
            )
            .child(
                div()
                    .px(px(12.))
                    .py(px(8.))
                    .bg(paper())
                    .border_1()
                    .border_color(border())
                    .rounded(rd(8.))
                    .font_family(sans())
                    .font_weight(SEMIBOLD)
                    .text_size(px(13.))
                    .text_color(ink())
                    .child(items),
            );
        let mut card = card.child(
            div()
                .text_size(px(13.))
                .text_color(muted())
                .child("Preparation totals are reduced accordingly. This cannot be undone."),
        );
        if let Some(error) = error {
            card = card.child(banner(
                "error",
                "Could not remove the preorder",
                Some(&error),
            ));
        }
        card = card.child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap(px(8.))
                .child(
                    button("remove-cancel", "Cancel", BtnKind::Ghost, BtnSize::Md)
                        .when(busy, |d| d.opacity(0.45))
                        .on_click(cx.listener(AppRoot::review_cancel_remove)),
                )
                .child(
                    danger_button(
                        "remove-confirm",
                        if busy {
                            "Removing…"
                        } else {
                            "Remove preorder"
                        },
                        BtnSize::Md,
                        cx,
                    )
                    .when(busy, |d| d.opacity(0.55))
                    .on_click(cx.listener(AppRoot::review_confirm_remove)),
                ),
        );
        Some(card.into_any_element())
    } else if let Some(pending) = this.forms.pending_supply_cost.as_ref() {
        let name = pending.product_name.clone();
        let input = pending.input.clone();
        let saving = pending.saving;
        let validation_error = pending.validation_error.clone();
        let error = pending.error.clone();
        let mut card = ticket()
            .w(px(540.))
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
                            .child(bold_text("Edit supply cost", 24., ink()))
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .text_color(ink_2())
                                    .child(format!(
                                        "Set the per-item supply cost snapshot for {name} on this form. This does not change the inventory product or other forms. Leave empty to mark the cost as unknown."
                                    )),
                            ),
                    )
                    .child(
                        button("supply-cost-x", "×", BtnKind::Ghost, BtnSize::Sm)
                            .disabled(saving)
                            .when(saving, |d| d.opacity(0.45))
                            .on_click(cx.listener(AppRoot::review_cancel_supply_cost)),
                    ),
            )
            .child(field_input_locked(
                "Supply cost per item (€)",
                &input,
                saving,
            ));
        if let Some(message) = validation_error {
            card = card.child(div().text_size(px(12.)).text_color(red_2()).child(message));
        }
        if let Some(error) = error {
            card = card.child(banner(
                "error",
                "Could not update supply cost",
                Some(&error),
            ));
        }
        card = card.child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap(px(8.))
                .child(
                    button("supply-cost-cancel", "Cancel", BtnKind::Ghost, BtnSize::Md)
                        .disabled(saving)
                        .when(saving, |d| d.opacity(0.45))
                        .on_click(cx.listener(AppRoot::review_cancel_supply_cost)),
                )
                .child(
                    primary_button(
                        "supply-cost-save",
                        if saving {
                            "Saving cost…"
                        } else {
                            "Save cost"
                        },
                        BtnSize::Md,
                        cx,
                    )
                    .disabled(saving)
                    .when(saving, |d| d.opacity(0.55))
                    .on_click(cx.listener(AppRoot::review_save_supply_cost)),
                ),
        );
        Some(card.into_any_element())
    } else {
        None
    };

    if let Some(card) = overlay_card {
        root = root.child(modal_overlay(card));
    }
    root.into_any_element()
}

fn render_forms_list(this: &mut AppRoot, cx: &mut Context<AppRoot>) -> AnyElement {
    let now = now_ms();
    let loaded = this.forms.loaded_once;
    let error = this.forms.error.clone();
    let view = load_view(loaded, error.is_some());
    let products_error = this.forms.products_error.clone();
    let forms = this.forms.forms.clone();

    let mut page = div()
        .id("forms-list-scroll")
        .size_full()
        .overflow_y_scrollbar()
        .flex()
        .flex_col()
        .gap(px(16.))
        .p(px(28.));

    page = page.child(
        div()
            .flex()
            .flex_row()
            .items_end()
            .justify_between()
            .gap(px(16.))
            .child(page_heading(
                "PICKUP DESK · PREORDERS",
                "Preorder forms",
                "Plan an event menu, share a public link, and turn submitted orders into a pickup prep list. Preorders never reserve stock or create sales.",
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(8.))
                    .child(
                        button("forms-refresh", "Refresh", BtnKind::Ghost, BtnSize::Md)
                            .on_click(cx.listener(AppRoot::forms_refresh)),
                    )
                    .child(
                        primary_button("forms-new", "+ New preorder form", BtnSize::Lg, cx)
                            .on_click(cx.listener(AppRoot::forms_open_builder)),
                    ),
            ),
    );

    if let Some(error) = &error {
        let (title, detail) = if loaded {
            (
                "Preorder forms could not be refreshed",
                format!("Showing the last loaded forms. {error}"),
            )
        } else {
            ("Preorder forms could not be loaded", error.clone())
        };
        page = page.child(banner("error", title, Some(&detail)));
    }
    if let Some(error) = &products_error {
        page = page.child(banner(
            "warning",
            "Inventory products could not be loaded",
            Some(&format!(
                "{error} Menu pickers may be incomplete until inventory loads."
            )),
        ));
    }

    if view != LoadView::Ready {
        if view == LoadView::Loading {
            page = page.child(
                ticket().p(px(28.)).items_center().child(
                    div()
                        .font_family(mono())
                        .text_size(px(13.))
                        .text_color(ink_2())
                        .child("Loading preorder forms from Convex…"),
                ),
            );
        }
        return page.into_any_element();
    }

    if forms.is_empty() {
        page = page.child(empty_state(
            "▤",
            "No preorder forms yet",
            "Create a menu with the New preorder form button, save it, and share its public link when it’s ready.",
        ));
        return page.into_any_element();
    }

    let mut grid = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(12.))
        .w_full();
    let action_busy = this.forms.action_busy_form.is_some();
    for form in &forms {
        let (status, class) = status_of(form, now);
        let form_id_toggle = form.id.clone();
        let form_id_toggle2 = form.id.clone();
        let form_for_copy = form.clone();
        let form_for_select = form.id.clone();
        let is_active = form.is_active;
        let can_enable = form.close_at.is_none_or(|close_at| close_at > now as f64);
        let toggle_control: AnyElement = if !is_active && !can_enable {
            badge("PAST CLOSE", yellow_soft(), ink()).into_any_element()
        } else {
            let toggle_button = if is_active {
                button(
                    format!("form-toggle-{}", form.id),
                    "Disable",
                    BtnKind::Default,
                    BtnSize::Sm,
                )
            } else {
                yellow_button(
                    format!("form-toggle-{}", form.id),
                    "Enable",
                    BtnSize::Sm,
                    cx,
                )
            };
            toggle_button
                .disabled(action_busy)
                .when(action_busy, |d| d.opacity(0.45))
                .on_click(cx.listener(move |this, ev, window, cx| {
                    this.forms_toggle_clicked(form_id_toggle2.clone(), !is_active, ev, window, cx)
                }))
                .into_any_element()
        };
        let mut card = ticket().w(px(440.)).p(px(16.)).gap(px(10.)).child(
            div()
                .flex()
                .flex_row()
                .items_start()
                .justify_between()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .flex_1()
                        .min_w(px(0.))
                        .child(bold_text(form.name.clone(), 21., ink()))
                        .child(div().flex().flex_row().child(status_badge(status, class))),
                )
                .child(toggle_control),
        );
        card = card.child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(13.)).text_color(ink_2()).child(format!(
                    "Event: {}",
                    fmt_date(form.event_date.round() as i64)
                )))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(ink_2())
                        .child(close_text(form)),
                )
                .when(!is_active && !can_enable, |d| {
                    d.child(div().text_size(px(11.)).text_color(muted()).child(
                        "Close time has passed — create a new form to accept preorders again.",
                    ))
                }),
        );
        let mut badges = div().flex().flex_row().flex_wrap().gap(px(6.)).child(badge(
            "ONIGIRI",
            blue_soft(),
            ink(),
        ));
        if form.include_food {
            badges = badges.child(badge("FOOD", yellow_soft(), ink()));
        }
        if form.include_snacks {
            badges = badges.child(badge("SNACKS", green_soft(), ink()));
        }
        card = card.child(badges);
        card = card
            .child(div().text_size(px(11.)).text_color(muted()).child(format!(
                "Public link: {}/preorder/{}",
                preorder_base_url(this),
                form.slug
            )))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(
                        button(
                            format!("form-copy-{}", form.id),
                            "Copy public link",
                            BtnKind::Default,
                            BtnSize::Sm,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.forms_copy_link(&form_for_copy, cx)
                        })),
                    )
                    .child(
                        blue_button(
                            format!("form-prepare-{}", form.id),
                            "View preparation →",
                            BtnSize::Sm,
                            cx,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.forms_select(form_for_select.clone(), cx)
                        })),
                    ),
            );
        let _ = form_id_toggle;
        grid = grid.child(card);
    }
    page = page.child(grid);
    page.into_any_element()
}

fn render_review(this: &mut AppRoot, cx: &mut Context<AppRoot>) -> AnyElement {
    let now = now_ms();
    let Some(form) = this.current_review_form(cx) else {
        return empty_state(
            "▤",
            "Form not found",
            "Return to the forms list and choose a form again.",
        )
        .into_any_element();
    };
    let (status, class) = status_of(&form, now);
    let loading = this.forms.review_loading;
    let loaded = this.forms.review_loaded;
    let totals_loaded = this.forms.totals_loaded;
    let submissions_loaded = this.forms.submissions_loaded;
    let totals = this.forms.totals.clone();
    let submissions = this.forms.submissions.clone();
    let totals_error = this.forms.totals_error.clone();
    let submissions_error = this.forms.submissions_error.clone();
    let totals_view = load_view(totals_loaded, totals_error.is_some());
    let submissions_view = load_view(submissions_loaded, submissions_error.is_some());
    let review_loading = this.forms.review_loading;
    let prep_totals_reloading = this.forms.prep_totals_reloading;
    let exporting_totals = this.forms.exporting_totals;
    let exporting_orders = this.forms.exporting_orders;
    let can_export_totals = loaded
        && !review_loading
        && !prep_totals_reloading
        && totals_error.is_none()
        && !totals.is_empty()
        && !exporting_totals;
    let can_export_orders = loaded
        && !review_loading
        && submissions_error.is_none()
        && !submissions.is_empty()
        && !exporting_orders;
    let action_busy = this.forms.action_busy_form.is_some();
    let form_for_copy = form.clone();
    let form_id_toggle = form.id.clone();
    let is_active = form.is_active;
    let can_enable = form.close_at.is_none_or(|close_at| close_at > now as f64);
    let toggle_control: AnyElement = if !is_active && !can_enable {
        badge("PAST CLOSE", yellow_soft(), ink()).into_any_element()
    } else {
        let toggle_button = if is_active {
            button(
                format!("review-toggle-{}", form.id),
                "Disable form",
                BtnKind::Default,
                BtnSize::Sm,
            )
        } else {
            yellow_button(
                format!("review-toggle-{}", form.id),
                "Enable form",
                BtnSize::Sm,
                cx,
            )
        };
        toggle_button
            .disabled(action_busy)
            .when(action_busy, |d| d.opacity(0.45))
            .on_click(cx.listener(move |this, ev, window, cx| {
                this.forms_toggle_clicked(form_id_toggle.clone(), !is_active, ev, window, cx)
            }))
            .into_any_element()
    };

    let mut page = div()
        .id("forms-review-scroll")
        .size_full()
        .overflow_y_scrollbar()
        .flex()
        .flex_col()
        .gap(px(14.))
        .p(px(28.));

    page = page.child(
        div()
            .flex()
            .flex_row()
            .items_start()
            .justify_between()
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        button("review-back", "← All forms", BtnKind::Ghost, BtnSize::Sm)
                            .on_click(cx.listener(AppRoot::forms_back)),
                    )
                    .child(
                        div()
                            .font_family(mono())
                            .text_size(px(12.))
                            .text_color(red())
                            .child("PICKUP PREPARATION"),
                    )
                    .child(bold_text(format!("Preorders — {}", form.name), 30., ink()))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .child(status_badge(status, class))
                            .child(
                                div()
                                    .font_family(mono())
                                    .text_size(px(10.))
                                    .text_color(muted())
                                    .child(format!(
                                        "{}/preorder/{}",
                                        preorder_base_url(this),
                                        form.slug
                                    )),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(6.))
                    .child(toggle_control)
                    .child(
                        button(
                            "review-copy-link",
                            "Copy public link",
                            BtnKind::Default,
                            BtnSize::Sm,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.forms_copy_link(&form_for_copy, cx)
                        })),
                    )
                    .child(
                        button("review-refresh", "Refresh", BtnKind::Ghost, BtnSize::Sm)
                            .on_click(cx.listener(AppRoot::forms_refresh)),
                    ),
            ),
    );

    if !is_active && !can_enable {
        page = page.child(banner(
            "warning",
            "This form’s closing time has passed",
            Some(
                "Enable is disabled for closed forms. Create a new form to accept preorders again.",
            ),
        ));
    }

    if !loaded && loading {
        page = page.child(
            ticket().p(px(28.)).items_center().child(
                div()
                    .font_family(mono())
                    .text_size(px(13.))
                    .text_color(ink_2())
                    .child("Loading preparation totals and submitted orders…"),
            ),
        );
        return page.into_any_element();
    }

    let mut columns = div().flex().flex_row().items_start().gap(px(16.)).w_full();

    // Left: preparation totals
    let mut left = ticket().flex_1().min_w(px(0.)).p(px(16.)).gap(px(10.));
    left = left.child(
        div()
            .flex()
            .flex_row()
            .items_start()
            .justify_between()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(bold_text("Preparation totals", 20., ink()))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(muted())
                            .child(
                                "Quantities across all submitted orders. Supply costs are per-form snapshots; edit an item to correct or clear it.",
                            ),
                    ),
            )
            .child(review_button(
                button(
                    "review-export-totals",
                    if exporting_totals {
                        "Generating CSV…"
                    } else {
                        "Download totals CSV"
                    },
                    BtnKind::Default,
                    BtnSize::Sm,
                )
                .on_click(cx.listener(AppRoot::forms_export_totals)),
                can_export_totals,
            )),
    );
    if let Some(error) = &totals_error {
        let (title, detail) = if totals_loaded {
            (
                "Preparation totals could not be refreshed",
                format!("Showing the last loaded totals. {error}"),
            )
        } else {
            ("Preparation totals could not be loaded", error.clone())
        };
        left = left.child(banner("error", title, Some(&detail)));
    }
    match totals_view {
        LoadView::Ready => {
            if totals.is_empty() {
                left = left.child(
                    div()
                        .text_size(px(13.))
                        .text_color(muted())
                        .child("No items are configured for this form."),
                );
            } else {
                if let Some((summary, complete)) = supply_summary(&totals) {
                    left = left.child(
                        div()
                            .px(px(12.))
                            .py(px(9.))
                            .bg(if complete { yellow_soft() } else { red_soft() })
                            .border_1()
                            .border_color(border())
                            .rounded(rd(9.))
                            .text_size(px(13.))
                            .font_weight(BOLD)
                            .text_color(ink())
                            .child(summary),
                    );
                }
                if prep_totals_reloading {
                    left = left.child(
                        div()
                            .font_family(mono())
                            .text_size(px(11.))
                            .text_color(ink_2())
                            .child("Refreshing preparation totals…"),
                    );
                }
                let mut list = div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .bg(paper_2())
                    .border_1()
                    .border_color(border())
                    .rounded(rd(9.))
                    .overflow_hidden();
                for item in &totals {
                    let item_for_edit = item.clone();
                    list = list.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(10.))
                            .px(px(12.))
                            .py(px(9.))
                            .border_b_1()
                            .border_color(ink().opacity(0.14))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(bold_text(item.product_name.clone(), 14., ink()))
                                    .child(div().text_size(px(11.)).text_color(muted()).child(
                                        format!(
                                            "{} · {} each · {} total",
                                            section_label(&item.section),
                                            item.unit_supply_cost
                                                .map(|v| eur(cents_from_amount(v)))
                                                .unwrap_or_else(|| "Unknown".to_string()),
                                            item.total_supply_cost
                                                .map(|v| eur(cents_from_amount(v)))
                                                .unwrap_or_else(|| "Unknown".to_string()),
                                        ),
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        button(
                                            format!("review-supply-edit-{}", item.product_id),
                                            if item.unit_supply_cost.is_none() {
                                                "Set cost"
                                            } else {
                                                "Edit cost"
                                            },
                                            BtnKind::Ghost,
                                            BtnSize::Sm,
                                        )
                                        .disabled(prep_totals_reloading)
                                        .when(prep_totals_reloading, |d| d.opacity(0.45))
                                        .on_click(
                                            cx.listener(move |this, ev, window, cx| {
                                                this.review_ask_supply_cost(
                                                    item_for_edit.clone(),
                                                    ev,
                                                    window,
                                                    cx,
                                                )
                                            }),
                                        ),
                                    )
                                    .child(badge(
                                        item.total_quantity.to_string(),
                                        blue_soft(),
                                        ink(),
                                    )),
                            ),
                    );
                }
                left = left.child(list);
            }
        }
        LoadView::Loading => {
            left = left.child(
                div()
                    .font_family(mono())
                    .text_size(px(12.))
                    .text_color(ink_2())
                    .child("Loading preparation totals…"),
            );
        }
        LoadView::FirstLoadError => {}
    }

    // Right: submitted orders
    let orders_title = if submissions_view == LoadView::Ready {
        format!("Submitted orders ({})", submissions.len())
    } else {
        "Submitted orders".to_string()
    };
    let mut right = ticket().flex_1().min_w(px(0.)).p(px(16.)).gap(px(10.));
    right = right.child(
        div()
            .flex()
            .flex_row()
            .items_start()
            .justify_between()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(bold_text(orders_title, 20., ink()))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(muted())
                            .child("Newest first. Removing an order reduces prep totals."),
                    ),
            )
            .child(
                button(
                    "review-export-orders",
                    if exporting_orders {
                        "Generating CSV…"
                    } else {
                        "Download orders CSV"
                    },
                    BtnKind::Default,
                    BtnSize::Sm,
                )
                .disabled(!can_export_orders)
                .when(!can_export_orders, |d| d.opacity(0.45))
                .on_click(cx.listener(AppRoot::forms_export_orders)),
            ),
    );
    if let Some(error) = &submissions_error {
        let (title, detail) = if submissions_loaded {
            (
                "Submitted orders could not be refreshed",
                format!("Showing the last loaded orders. {error}"),
            )
        } else {
            ("Submitted orders could not be loaded", error.clone())
        };
        right = right.child(banner("error", title, Some(&detail)));
    }
    match submissions_view {
        LoadView::Ready => {
            if submissions.is_empty() {
                right = right.child(empty_state(
                    "✉",
                    "No preorders submitted yet",
                    "Share the public link while the form is open; orders land here with a prep tally.",
                ));
            } else {
                for submission in &submissions {
                    let name = submission.full_name();
                    let quantity = submission.total_quantity();
                    let helper = submission.is_helper;
                    let created = fmt_datetime(submission.creation_time.round() as i64);
                    let mut card = div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .p(px(12.))
                        .bg(paper())
                        .border_1()
                        .border_color(border())
                        .rounded(rd(9.))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_start()
                                .justify_between()
                                .gap(px(10.))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.))
                                        .flex_1()
                                        .min_w(px(0.))
                                        .child(bold_text(name, 15., ink()))
                                        .child(div().text_size(px(11.)).text_color(muted()).child(
                                            format!(
                                                "Helper (self-declared): {} · {} {} · {}",
                                                if helper { "Yes" } else { "No" },
                                                quantity,
                                                if quantity == 1 { "item" } else { "items" },
                                                created
                                            ),
                                        )),
                                )
                                .child({
                                    let submission_for_remove = submission.clone();
                                    button(
                                        format!("review-remove-{}", submission.id),
                                        "Remove",
                                        BtnKind::Ghost,
                                        BtnSize::Sm,
                                    )
                                    .text_color(red_2())
                                    .on_click(cx.listener(
                                        move |this, ev, window, cx| {
                                            this.review_ask_remove(
                                                submission_for_remove.clone(),
                                                ev,
                                                window,
                                                cx,
                                            )
                                        },
                                    ))
                                }),
                        );
                    for item in &submission.items {
                        card = card.child(
                            div()
                                .text_size(px(13.))
                                .text_color(ink_2())
                                .child(format!("• {} × {}", item.product_name, item.quantity)),
                        );
                    }
                    right = right.child(card);
                }
            }
        }
        LoadView::Loading => {
            right = right.child(
                div()
                    .font_family(mono())
                    .text_size(px(12.))
                    .text_color(ink_2())
                    .child("Loading submitted orders…"),
            );
        }
        LoadView::FirstLoadError => {}
    }

    columns = columns.child(left).child(right);
    page = page.child(columns);
    page.into_any_element()
}

fn render_builder(
    this: &mut AppRoot,
    cx: &mut Context<AppRoot>,
    builder: FormBuilderState,
) -> AnyElement {
    let products = this.forms.products.clone();
    let pricing = this.forms.pricing.clone();
    let pricing_blocked = pricing.onigiri_save_block_reason().is_some();
    let saving = builder.saving;
    let error = builder.error.clone();
    let unconfirmed = builder.unconfirmed.clone();
    let conflict = builder.conflict.clone();
    let gate = FormSaveGate {
        saving,
        unconfirmed: unconfirmed.is_some(),
        conflict: conflict.is_some(),
        pricing_blocked,
    };
    let locked = gate.fields_locked();
    let save_disabled = gate.save_disabled();
    let include_food = builder.include_food;
    let include_snacks = builder.include_snacks;
    let is_active = builder.is_active;
    let items = builder.items.clone();
    let selected_ids: std::collections::HashSet<String> =
        items.iter().map(|(id, _)| id.clone()).collect();

    let mut card = ticket()
        .w(px(920.))
        .max_h_full()
        .h_auto()
        .overflow_y_scrollbar()
        .p(px(24.))
        .gap(px(12.));
    card = card.child(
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
                    .gap(px(3.))
                    .child(bold_text("Create a preorder form", 24., ink()))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(ink_2())
                            .child("Onigiri is always included. Food and snack sections are optional. Dates use YYYY-MM-DD, times HH:MM in Europe/Berlin."),
                    ),
            )
            .child(
                button("builder-x", "×", BtnKind::Ghost, BtnSize::Sm)
                    .disabled(saving)
                    .when(saving, |d| d.opacity(0.45))
                    .on_click(cx.listener(AppRoot::forms_close_builder)),
            ),
    );
    if let Some(error) = error {
        card = card.child(banner(
            "error",
            "Could not create preorder form",
            Some(&error),
        ));
    }
    if let Some(detail) = unconfirmed {
        card = card.child(banner(
            "warning",
            "Save unconfirmed — the form may or may not have been created",
            Some(&format!(
                "{}Retry save with the same details: if it was already created, it will not be duplicated. Close to refresh forms and check before changing details.",
                sentence_prefix(&detail)
            )),
        ));
    }
    if let Some(detail) = conflict {
        card = card.child(banner(
            "warning",
            "This create attempt was already saved with different details",
            Some(&detail),
        ));
    }

    let input_locked = locked;
    card = card.child(field_input_locked("Form name", &builder.name, input_locked));
    card = card.child(
        div()
            .flex()
            .flex_row()
            .gap(px(10.))
            .child(
                field_input_locked("Event date (YYYY-MM-DD)", &builder.event_date, input_locked)
                    .flex_1(),
            )
            .child(
                field_input_locked(
                    "Close date — optional (YYYY-MM-DD)",
                    &builder.close_date,
                    input_locked,
                )
                .flex_1(),
            )
            .child(
                field_input_locked("Close time (HH:MM)", &builder.close_time, input_locked)
                    .flex_1(),
            ),
    );

    let toggles = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap(px(8.))
        .child(
            Checkbox::new("builder-toggle-food")
                .checked(include_food)
                .label("Include food step")
                .cursor_pointer()
                .disabled(locked || saving)
                .when(saving || locked, |d| d.opacity(0.55))
                .on_click(cx.listener(|this, _checked, _, cx| this.builder_toggle_food(cx)))
                .px(px(10.))
                .py(px(6.))
                .bg(if include_food {
                    yellow_soft()
                } else {
                    paper_2()
                })
                .border_1()
                .border_color(border())
                .rounded(rd(8.))
                .font_family(sans())
                .font_weight(SEMIBOLD)
                .text_size(px(13.))
                .line_height(relative(1.25)),
        )
        .child(
            Checkbox::new("builder-toggle-snacks")
                .checked(include_snacks)
                .label("Include snacks step")
                .cursor_pointer()
                .disabled(locked || saving)
                .when(saving || locked, |d| d.opacity(0.55))
                .on_click(cx.listener(|this, _checked, _, cx| this.builder_toggle_snacks(cx)))
                .px(px(10.))
                .py(px(6.))
                .bg(if include_snacks {
                    yellow_soft()
                } else {
                    paper_2()
                })
                .border_1()
                .border_color(border())
                .rounded(rd(8.))
                .font_family(sans())
                .font_weight(SEMIBOLD)
                .text_size(px(13.))
                .line_height(relative(1.25)),
        )
        .child(
            Checkbox::new("builder-toggle-active")
                .checked(is_active)
                .label("Activate after creating")
                .cursor_pointer()
                .disabled(locked || saving)
                .when(saving || locked, |d| d.opacity(0.55))
                .on_click(cx.listener(|this, _checked, _, cx| this.builder_toggle_active(cx)))
                .px(px(10.))
                .py(px(6.))
                .bg(if is_active { yellow_soft() } else { paper_2() })
                .border_1()
                .border_color(border())
                .rounded(rd(8.))
                .font_family(sans())
                .font_weight(SEMIBOLD)
                .text_size(px(13.))
                .line_height(relative(1.25)),
        );
    card = card.child(toggles);

    match &pricing {
        OnigiriPricingState::Loading => {
            card = card.child(banner(
                "info",
                "Shared Onigiri prices are still loading",
                Some("Saving the form is disabled until shared pricing finishes loading."),
            ));
        }
        OnigiriPricingState::Failed(error) => {
            card = card.child(banner(
                "error",
                "Shared Onigiri prices could not be loaded",
                Some(&format!(
                    "{error} Saving the form is disabled; refresh forms and try again."
                )),
            ));
        }
        OnigiriPricingState::NotConfigured => {
            card = card.child(banner(
                "warning",
                "Shared Onigiri prices are not configured yet",
                Some("The first Onigiri product or a shared-price save sets the price used by every Onigiri product."),
            ));
        }
        OnigiriPricingState::Loaded(_) => {}
    }

    let sections: Vec<(&str, &str, bool, &str)> = vec![
        (
            "onigiri",
            "Onigiri",
            true,
            "Onigiri is always included. Add at least one product categorized as Onigiri.",
        ),
        (
            "food",
            "Food",
            include_food,
            "Only products categorized as Food appear here.",
        ),
        (
            "snacks",
            "Snacks",
            include_snacks,
            "Only products categorized as Snacks appear here.",
        ),
    ];

    for (section_key, section_title_text, enabled, description) in sections {
        if !enabled {
            continue;
        }
        let mut section = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(12.))
            .bg(paper())
            .border_1()
            .border_color(border())
            .rounded(rd(10.))
            .child(bold_text(section_title_text, 16., ink()))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(muted())
                    .child(description),
            );

        let chosen: Vec<(String, Product)> = items
            .iter()
            .filter(|(_, sec)| sec == section_key)
            .filter_map(|(id, _)| {
                products
                    .iter()
                    .find(|p| &p.id == id)
                    .map(|p| (id.clone(), p.clone()))
            })
            .collect();
        if !chosen.is_empty() {
            let mut chips = div().flex().flex_row().flex_wrap().gap(px(6.));
            for (id, product) in &chosen {
                let id = id.clone();
                let product = product.clone();
                let name = product.productname.clone();
                let remove_id = id.clone();
                let mut chip = badge(
                    format!("{} · {}", name, eur(cents_from_amount(product.price))),
                    paper_2(),
                    ink(),
                )
                .gap(px(4.))
                .pr(px(3.))
                .py(px(3.))
                .font_family(sans())
                .font_weight(SEMIBOLD)
                .text_size(px(12.));
                chip = chip.child(
                    button(
                        format!("builder-remove-{}", id),
                        "×",
                        BtnKind::Ink,
                        BtnSize::Sm,
                    )
                    .disabled(locked || saving)
                    .when(saving || locked, |d| d.opacity(0.45))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.builder_remove_product(remove_id.clone(), cx)
                    })),
                );
                chips = chips.child(chip);
            }
            section = section.child(chips);
        }

        let available: Vec<Product> = products
            .iter()
            .filter(|p| p.category == section_key && !selected_ids.contains(&p.id))
            .cloned()
            .collect();
        if products.is_empty() {
            section = section.child(
                div()
                    .text_size(px(12.))
                    .text_color(muted())
                    .child("Inventory products have not loaded. Refresh or create products in Inventory first."),
            );
        } else if available.is_empty() {
            section = section.child(div().text_size(px(12.)).text_color(muted()).child(
                if chosen.is_empty() {
                    "No inventory products in this category yet. Create one in Inventory first."
                } else {
                    "All products in this category are already on the menu."
                },
            ));
        } else {
            let mut picks = div().flex().flex_row().flex_wrap().gap(px(6.));
            for product in available {
                let id = product.id.clone();
                let section_owned = section_key.to_string();
                picks = picks.child(
                    Button::new(format!("builder-add-{}-{}", section_key, product.id))
                        .label(format!(
                            "+ {} · {}",
                            product.productname,
                            eur(cents_from_amount(product.price))
                        ))
                        .xsmall()
                        .h(px(28.))
                        .px(px(9.))
                        .rounded(rd(999.))
                        .border_1()
                        .border_color(border())
                        .bg(blue_soft())
                        .font_family(sans())
                        .font_weight(SEMIBOLD)
                        .text_size(px(12.))
                        .cursor_pointer()
                        .disabled(locked || saving)
                        .when(saving || locked, |d| d.opacity(0.45))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.builder_add_product(id.clone(), section_owned.clone(), cx)
                        })),
                );
            }
            section = section.child(picks);
        }
        card = card.child(section);
    }

    let menu_count = items.len();
    let onigiri_count = items.iter().filter(|(_, sec)| sec == "onigiri").count();
    card = card
        .child(
            div()
                .text_size(px(12.))
                .text_color(if onigiri_count == 0 { red_2() } else { muted() })
                .child(if menu_count == 0 {
                    "Add a name, an event date, and at least one Onigiri product.".to_string()
                } else if onigiri_count == 0 {
                    "At least one Onigiri product is required.".to_string()
                } else {
                    format!(
                        "{menu_count} menu {} selected · {onigiri_count} Onigiri",
                        if menu_count == 1 { "item" } else { "items" }
                    )
                }),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap(px(8.))
                .child(
                    button("builder-cancel", "Close", BtnKind::Ghost, BtnSize::Md)
                        .disabled(saving)
                        .when(saving, |d| d.opacity(0.45))
                        .on_click(cx.listener(AppRoot::forms_close_builder)),
                )
                .child(
                    primary_button("builder-save", gate.save_label(), BtnSize::Md, cx)
                        .disabled(save_disabled)
                        .when(save_disabled, |d| d.opacity(0.55))
                        .on_click(cx.listener(AppRoot::builder_save)),
                ),
        );
    card.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gate(
        saving: bool,
        unconfirmed: bool,
        conflict: bool,
        pricing_blocked: bool,
    ) -> FormSaveGate {
        FormSaveGate {
            saving,
            unconfirmed,
            conflict,
            pricing_blocked,
        }
    }

    #[test]
    fn supply_cost_input_accepts_euro_amounts_and_empty_clear() {
        assert_eq!(parse_supply_cost_input(""), Ok(None));
        assert_eq!(parse_supply_cost_input("   "), Ok(None));
        assert_eq!(parse_supply_cost_input("3"), Ok(Some(300)));
        assert_eq!(parse_supply_cost_input(" 2,50 "), Ok(Some(250)));
        assert_eq!(parse_supply_cost_input("0"), Ok(Some(0)));
        assert!(parse_supply_cost_input("-1").is_err());
        assert!(parse_supply_cost_input("1,234").is_err());
        assert!(parse_supply_cost_input("abc").is_err());
    }

    #[test]
    fn supply_cost_args_sends_null_when_clearing() {
        assert_eq!(
            supply_cost_args("form1", "prod1", Some(275)),
            serde_json::json!({
                "formId": "form1",
                "productId": "prod1",
                "supplyCost": 2.75,
            })
        );
        assert_eq!(
            supply_cost_args("form1", "prod1", None),
            serde_json::json!({
                "formId": "form1",
                "productId": "prod1",
                "supplyCost": null,
            })
        );
    }

    #[test]
    fn prep_total_reads_product_id_for_supply_cost_updates() {
        let total: PrepTotal = serde_json::from_value(serde_json::json!({
            "productId": "prod1",
            "productName": "Salmon Onigiri",
            "section": "onigiri",
            "totalQuantity": 4,
            "unitSupplyCost": null,
            "totalSupplyCost": null,
        }))
        .expect("backend preparation total payload should deserialize");
        assert_eq!(total.product_id, "prod1");
        assert_eq!(total.unit_supply_cost, None);
        assert_eq!(total.total_supply_cost, None);
        assert_eq!(total.total_quantity, 4);
    }

    #[test]
    fn unconfirmed_create_keeps_fields_locked_but_allows_retry() {
        let state = gate(false, true, false, false);
        assert!(state.fields_locked());
        assert!(state.save_click_allowed());
        assert!(!state.save_disabled());
        assert_eq!(state.save_label(), "Retry save");
    }

    #[test]
    fn form_conflict_and_pricing_block_disable_save() {
        let conflict = gate(false, false, true, false);
        assert!(conflict.fields_locked());
        assert!(!conflict.save_click_allowed());
        assert!(conflict.save_disabled());
        assert_eq!(conflict.save_label(), "Close and check forms");

        let blocked = gate(false, true, false, true);
        assert!(blocked.save_click_allowed());
        assert!(blocked.save_disabled());

        let saving = gate(true, true, false, false);
        assert!(saving.save_disabled());
        assert_eq!(saving.save_label(), "Retrying form save…");
    }
}
