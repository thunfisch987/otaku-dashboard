use gpui_kit::component::Disableable as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, IntoElement, ParentElement, Rgba, Styled, Window, div, px,
};
use serde_json::{Value, json};

use crate::app::{AppRoot, NoticeKind};
use crate::core::export::write_csv;
use crate::core::format::{
    category_label, cents_from_amount, csv_row, eur, eur_opt, money_input, now_ms,
    parse_money_cents, parse_optional_money_cents, sentence_prefix, today_input,
};
use crate::core::models::{
    CreateProductResult, OnigiriImpact, OnigiriPricing, PreorderFormUsage, Product,
};
use crate::core::pricing::{
    OnigiriImpactState, OnigiriPricingState, format_confirmation_description, format_impact_counts,
    format_impact_unavailable_statement, parse_onigiri_pricing_inputs,
};
use crate::core::{CoreError, CoreResult};
use crate::pages::{LoadView, load_view};
use crate::ui::input::{TextInput, input_view, new_input, subscribe_input};
use crate::ui::theme::*;
use crate::ui::widgets::*;
use gpui_kit::component::scroll::ScrollableElement as _;

type InventoryLoadResult = (
    CoreResult<Vec<Product>>,
    CoreResult<Option<OnigiriPricing>>,
    CoreResult<OnigiriImpact>,
);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum InventorySort {
    NameAsc,
    PriceAsc,
    PriceDesc,
    StockAsc,
    StockDesc,
}

impl InventorySort {
    fn label(self) -> &'static str {
        match self {
            InventorySort::NameAsc => "Name A–Z",
            InventorySort::PriceAsc => "Price low–high",
            InventorySort::PriceDesc => "Price high–low",
            InventorySort::StockAsc => "Stock low–high",
            InventorySort::StockDesc => "Stock high–low",
        }
    }
    fn next(self) -> Self {
        match self {
            InventorySort::NameAsc => InventorySort::PriceAsc,
            InventorySort::PriceAsc => InventorySort::PriceDesc,
            InventorySort::PriceDesc => InventorySort::StockAsc,
            InventorySort::StockAsc => InventorySort::StockDesc,
            InventorySort::StockDesc => InventorySort::NameAsc,
        }
    }
}

#[derive(Clone)]
pub struct ProductFormInputs {
    pub name: Entity<TextInput>,
    pub price: Entity<TextInput>,
    pub helper: Entity<TextInput>,
    pub supply: Entity<TextInput>,
    pub amount: Entity<TextInput>,
    pub picture: Entity<TextInput>,
    pub category: String,
    pub supplier: String,
    pub create_token: String,
    pub saving: bool,
    pub error: Option<String>,
    pub unconfirmed: Option<String>,
    pub conflict: Option<String>,
}

#[derive(Clone, Debug)]
pub struct PendingStockChange {
    pub product_name: String,
    pub current_amount: i64,
    pub new_amount: i64,
    /// Exact mutation arguments shown in the confirmation step.
    pub args: Value,
}

enum ProductSaveMode {
    Create {
        token: String,
    },
    Edit {
        id: String,
        updated_at: i64,
        original_category: String,
        category: String,
        category_confirmed: bool,
    },
}

enum ProductSaveOutcome {
    Saved { duplicate: bool },
    Missing,
    Conflict(Product),
    NeedsCategoryConfirmation(PreorderFormUsage),
}

/// Adopts the latest saved row after a stale edit conflict, including its
/// stock quantity, so the next update uses matching preconditions.
fn resolve_edit_conflict(
    updated_at: &mut i64,
    expected_amount: &mut i64,
    conflict: &mut Option<Box<Product>>,
    pending_stock: &mut Option<PendingStockChange>,
    latest: &Product,
) {
    *updated_at = latest.updated_at.round() as i64;
    *expected_amount = latest.amount;
    *conflict = None;
    *pending_stock = None;
}

fn stock_change_confirmation(
    product_name: &str,
    current_amount: i64,
    new_amount: i64,
    args: &Value,
) -> Option<PendingStockChange> {
    (new_amount != current_amount).then(|| PendingStockChange {
        product_name: product_name.to_string(),
        current_amount,
        new_amount,
        args: args.clone(),
    })
}

pub enum InventoryModal {
    Create(ProductFormInputs),
    Edit {
        id: String,
        updated_at: i64,
        expected_amount: i64,
        original_category: String,
        form: ProductFormInputs,
        /// Latest saved product fetched after Convex rejected a stale edit.
        conflict: Option<Box<Product>>,
        /// Preorder forms affected by a category change awaiting confirmation.
        category_warning: Option<Box<PreorderFormUsage>>,
        /// Stock change awaiting explicit product/quantity confirmation.
        pending_stock: Option<PendingStockChange>,
    },
    Delete {
        id: String,
        name: String,
        amount: i64,
        busy: bool,
        error: Option<String>,
    },
    BulkDelete {
        ids: Vec<String>,
        items: Vec<(String, i64)>,
        busy: bool,
        error: Option<String>,
    },
}

impl InventoryModal {
    pub fn is_busy(&self) -> bool {
        match self {
            InventoryModal::Create(form) | InventoryModal::Edit { form, .. } => form.saving,
            InventoryModal::Delete { busy, .. } | InventoryModal::BulkDelete { busy, .. } => *busy,
        }
    }

    pub fn has_unresolved_state(&self) -> bool {
        match self {
            InventoryModal::Create(form) => form.unconfirmed.is_some() || form.conflict.is_some(),
            InventoryModal::Edit { conflict, .. } => conflict.is_some(),
            InventoryModal::Delete { .. } | InventoryModal::BulkDelete { .. } => false,
        }
    }
}

/// Derived lock/disable state for the product form. An unconfirmed create
/// keeps its fields locked to preserve the create fingerprint but must remain
/// retryable; only saving, real conflicts, or blocked shared pricing disable save.
#[derive(Clone, Copy)]
pub struct ProductSaveGate {
    pub saving: bool,
    pub unconfirmed: bool,
    pub create_conflict: bool,
    pub edit_conflict: bool,
    pub pricing_blocked: bool,
}

impl ProductSaveGate {
    pub fn fields_locked(self) -> bool {
        self.saving || self.unconfirmed || self.create_conflict || self.edit_conflict
    }

    pub fn save_disabled(self) -> bool {
        self.saving || self.create_conflict || self.edit_conflict || self.pricing_blocked
    }

    pub fn save_label(self, editing: bool) -> &'static str {
        if self.saving {
            if self.unconfirmed {
                "Retrying…"
            } else {
                "Saving…"
            }
        } else if self.edit_conflict {
            "Resolve conflict first"
        } else if self.create_conflict {
            "Close and check inventory"
        } else if self.unconfirmed {
            "Retry save"
        } else if editing {
            "Save changes"
        } else {
            "Create product"
        }
    }
}

#[derive(Clone)]
pub struct PricingConfirmState {
    pub regular_cents: i64,
    pub helper_cents: Option<i64>,
    /// Impact snapshot shown when the confirmation was triggered.
    pub impact: OnigiriImpactState,
}

pub struct InventoryState {
    pub products: Vec<Product>,
    pub pricing: OnigiriPricingState,
    pub impact: OnigiriImpactState,
    pub loading: bool,
    pub loaded_once: bool,
    pub error: Option<String>,
    pub search: Entity<TextInput>,
    pub pricing_regular: Entity<TextInput>,
    pub pricing_helper: Entity<TextInput>,
    pub pricing_open: bool,
    pub pricing_saving: bool,
    pub pricing_refreshing_impact: bool,
    pub pricing_confirm: Option<PricingConfirmState>,
    pub pricing_seq: u64,
    pub pricing_error_inline: Option<String>,
    pub supplier_filter: String,
    pub category_filter: String,
    pub stock_filter: String,
    pub sort: InventorySort,
    pub selected: Vec<String>,
    pub exporting_all: bool,
    pub exporting_filtered: bool,
    pub exporting_selected: bool,
    pub modal: Option<InventoryModal>,
    pub modal_seq: u64,
}

impl InventoryState {
    pub fn new(cx: &mut Context<AppRoot>, window: &mut Window) -> Self {
        let search = new_input(cx, window, "Search products…", "");
        let pricing_regular = new_input(cx, window, "e.g. 3,00", "");
        let pricing_helper = new_input(cx, window, "Use regular price", "");
        Self {
            products: Vec::new(),
            pricing: OnigiriPricingState::Loading,
            impact: OnigiriImpactState::Loading,
            loading: false,
            loaded_once: false,
            error: None,
            search,
            pricing_regular,
            pricing_helper,
            pricing_open: false,
            pricing_saving: false,
            pricing_refreshing_impact: false,
            pricing_confirm: None,
            pricing_seq: 0,
            pricing_error_inline: None,
            supplier_filter: "all".to_string(),
            category_filter: "all".to_string(),
            stock_filter: "all".to_string(),
            sort: InventorySort::NameAsc,
            selected: Vec::new(),
            exporting_all: false,
            exporting_filtered: false,
            exporting_selected: false,
            modal: None,
            modal_seq: 0,
        }
    }

    fn has_active_filters(&self, search: &str) -> bool {
        !search.trim().is_empty()
            || self.supplier_filter != "all"
            || self.category_filter != "all"
            || self.stock_filter != "all"
    }
}

impl AppRoot {
    pub(crate) fn modal_input(
        &mut self,
        cx: &mut Context<Self>,
        window: &mut Window,
        placeholder: &str,
        initial: &str,
    ) -> Entity<TextInput> {
        let input = new_input(cx, window, placeholder, initial);
        self._modal_subs.push(subscribe_input(cx, &input));
        input
    }

    #[allow(clippy::too_many_arguments)]
    fn new_product_form(
        &mut self,
        cx: &mut Context<Self>,
        window: &mut Window,
        category: &str,
        price: &str,
        helper: &str,
        supply: &str,
        amount: &str,
        picture: &str,
        create_token: String,
    ) -> ProductFormInputs {
        ProductFormInputs {
            name: self.modal_input(cx, window, "e.g. Salmon Onigiri", ""),
            price: self.modal_input(cx, window, "0,00", price),
            helper: self.modal_input(cx, window, "Use regular price", helper),
            supply: self.modal_input(cx, window, "Optional", supply),
            amount: self.modal_input(cx, window, "0", amount),
            picture: self.modal_input(cx, window, "https://… (optional)", picture),
            category: category.to_string(),
            supplier: "Otaku".to_string(),
            create_token,
            saving: false,
            error: None,
            unconfirmed: None,
            conflict: None,
        }
    }

    pub fn load_inventory(&mut self, cx: &mut Context<Self>, silent: bool) {
        if self.inventory.loading {
            return;
        }
        self.inventory.loading = true;
        if !silent {
            self.inventory.error = None;
        }
        cx.notify();
        let client = self.client.clone();
        self.spawn_session_task(
            cx,
            move || -> CoreResult<InventoryLoadResult> {
                let products = client.fetch_all_products(false);
                let pricing = client.fetch_onigiri_pricing();
                let impact = client.fetch_pricing_impact(now_ms());
                Ok((products, pricing, impact))
            },
            |this, result, cx| {
                this.inventory.loading = false;
                match result {
                    Ok((products, pricing, impact)) => {
                        if products.as_ref().err().is_some_and(CoreError::is_auth)
                            || pricing.as_ref().err().is_some_and(CoreError::is_auth)
                            || impact.as_ref().err().is_some_and(CoreError::is_auth)
                        {
                            this.on_auth_expired(cx);
                            return;
                        }
                        match products {
                            Ok(products) => {
                                let existing: std::collections::HashSet<String> =
                                    products.iter().map(|p| p.id.clone()).collect();
                                this.inventory.selected.retain(|id| existing.contains(id));
                                this.inventory.products = products;
                                this.inventory.loaded_once = true;
                                this.inventory.error = None;
                            }
                            Err(error) => this.inventory.error = Some(error.message),
                        }
                        this.inventory.pricing = OnigiriPricingState::from_result(pricing);
                        this.inventory.impact = OnigiriImpactState::from_result(impact);
                    }
                    Err(error) => {
                        if error.is_auth() {
                            this.on_auth_expired(cx);
                        } else {
                            this.inventory.pricing =
                                OnigiriPricingState::Failed(error.message.clone());
                            this.inventory.impact =
                                OnigiriImpactState::Failed(error.message.clone());
                            this.inventory.error = Some(error.message);
                        }
                    }
                }
            },
        );
    }

    // ---------- modal openers ----------

    pub fn inv_open_create(
        &mut self,
        _: &gpui_kit::ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.inventory.modal.is_some() || self.inv_product_change_blocked(cx) {
            return;
        }
        let create_token = self.product_create_token.current();
        let form = self.new_product_form(cx, window, "other", "", "", "", "0", "", create_token);
        let focus = form.name.clone();
        self.inventory.modal_seq = self.inventory.modal_seq.wrapping_add(1);
        self.inventory.modal = Some(InventoryModal::Create(form));
        cx.notify();
        focus.update(cx, |state, cx| state.focus(window, cx));
    }

    pub fn inv_edit_modal_from_product(
        &mut self,
        product: &Product,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.inventory.modal.is_some() || self.inv_product_change_blocked(cx) {
            return;
        }
        let form = self.new_product_form(
            cx,
            window,
            &product.category,
            &money_input(product.price),
            &product.helper_price.map(money_input).unwrap_or_default(),
            &product.supply_cost.map(money_input).unwrap_or_default(),
            &product.amount.to_string(),
            product.picture.as_deref().unwrap_or(""),
            String::new(),
        );
        let name_input = form.name.clone();
        name_input.update(cx, |input, cx| {
            input.set_value(product.productname.clone(), window, cx)
        });
        self.inventory.modal_seq = self.inventory.modal_seq.wrapping_add(1);
        self.inventory.modal = Some(InventoryModal::Edit {
            id: product.id.clone(),
            updated_at: product.updated_at.round() as i64,
            expected_amount: product.amount,
            original_category: product.category.clone(),
            form,
            conflict: None,
            category_warning: None,
            pending_stock: None,
        });
        cx.notify();
        name_input.update(cx, |state, cx| state.focus(window, cx));
    }

    pub fn inv_edit_selected(
        &mut self,
        product: &Product,
        _: &gpui_kit::ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.inv_edit_modal_from_product(product, window, cx);
    }

    pub fn inv_delete_from_product(
        &mut self,
        product: &Product,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.inventory.modal.is_some() || self.inv_product_change_blocked(cx) {
            return;
        }
        self.inventory.modal_seq = self.inventory.modal_seq.wrapping_add(1);
        self.inventory.modal = Some(InventoryModal::Delete {
            id: product.id.clone(),
            name: product.productname.clone(),
            amount: product.amount,
            busy: false,
            error: None,
        });
        cx.notify();
    }

    pub fn inv_open_bulk_delete(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.inventory.modal.is_some() || self.inv_product_change_blocked(cx) {
            return;
        }
        let mut ids = Vec::new();
        let mut items = Vec::new();
        for id in &self.inventory.selected {
            if let Some(product) = self.inventory.products.iter().find(|p| &p.id == id) {
                ids.push(product.id.clone());
                items.push((product.productname.clone(), product.amount));
            }
        }
        if ids.is_empty() {
            return;
        }
        self.inventory.modal_seq = self.inventory.modal_seq.wrapping_add(1);
        self.inventory.modal = Some(InventoryModal::BulkDelete {
            ids,
            items,
            busy: false,
            error: None,
        });
        cx.notify();
    }

    pub fn inv_close_modal(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.inv_try_close_modal(cx);
    }

    /// Closes the inventory dialog through its normal path. Returns false when
    /// a mutation is still in flight; unconfirmed creates and edit conflicts
    /// refresh the list and warn before the dialog is dismissed.
    pub fn inv_try_close_modal(&mut self, cx: &mut Context<Self>) -> bool {
        if self
            .inventory
            .modal
            .as_ref()
            .is_some_and(InventoryModal::is_busy)
        {
            self.notify(
                "Wait for the current product change to finish before closing.",
                NoticeKind::Warning,
                cx,
            );
            return false;
        }
        let warning = match &self.inventory.modal {
            Some(InventoryModal::Create(form))
                if form.unconfirmed.is_some() || form.conflict.is_some() =>
            {
                Some(
                    "The last create attempt needs review. Inventory is refreshing — check the list before creating the product again.",
                )
            }
            Some(InventoryModal::Edit {
                conflict: Some(_), ..
            }) => Some(
                "The product edit conflict was closed without saving. Inventory is refreshing — review the latest values before editing again.",
            ),
            _ => None,
        };
        self.inventory.modal_seq = self.inventory.modal_seq.wrapping_add(1);
        self.inventory.modal = None;
        self._modal_subs.clear();
        if let Some(warning) = warning {
            self.load_inventory(cx, true);
            self.notify(warning, NoticeKind::Warning, cx);
        }
        cx.notify();
        true
    }

    /// Closes the modal only when it is still the one that started the request.
    pub fn inv_modal_force_close(&mut self, modal_seq: u64, cx: &mut Context<Self>) -> bool {
        if self.inventory.modal_seq != modal_seq {
            return false;
        }
        self.inventory.modal_seq = self.inventory.modal_seq.wrapping_add(1);
        self.inventory.modal = None;
        self._modal_subs.clear();
        cx.notify();
        true
    }

    /// Routes a failed mutation back into the matching modal, or returns false
    /// when the modal vanished so the caller can surface the error globally.
    fn inv_modal_set_error(
        &mut self,
        modal_seq: u64,
        message: String,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.inventory.modal_seq != modal_seq {
            return false;
        }
        match self.inventory.modal.as_mut() {
            Some(InventoryModal::Create(form)) | Some(InventoryModal::Edit { form, .. }) => {
                form.saving = false;
                form.error = Some(message);
            }
            Some(InventoryModal::Delete { busy, error, .. }) => {
                *busy = false;
                *error = Some(message);
            }
            Some(InventoryModal::BulkDelete { busy, error, .. }) => {
                *busy = false;
                *error = Some(message);
            }
            None => return false,
        }
        cx.notify();
        true
    }

    /// Routes a failed product form save back into the matching modal with
    /// idempotency state, or returns false when the modal vanished.
    fn inv_form_set_error(
        &mut self,
        modal_seq: u64,
        error: CoreError,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.inventory.modal_seq != modal_seq {
            return false;
        }
        let is_create = matches!(self.inventory.modal, Some(InventoryModal::Create(_)));
        let replacement_token = if is_create {
            self.product_create_token.resolve_error(&error)
        } else {
            None
        };
        let rejected = error.is_rejected();
        let message = error.message;
        match self.inventory.modal.as_mut() {
            Some(InventoryModal::Create(form)) => {
                if let Some(token) = replacement_token {
                    form.create_token = token;
                }
                form.saving = false;
                if rejected && !message.contains("already used with different") {
                    form.error = Some(message);
                    form.unconfirmed = None;
                    form.conflict = None;
                } else if rejected {
                    form.error = None;
                    form.unconfirmed = None;
                    form.conflict = Some(message);
                } else {
                    form.error = None;
                    form.conflict = None;
                    form.unconfirmed = Some(message);
                }
            }
            Some(InventoryModal::Edit { form, .. }) => {
                form.saving = false;
                form.error = Some(message);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    // ---------- modal interactions ----------

    pub fn inv_modal_set_category(&mut self, category: &str, cx: &mut Context<Self>) {
        match self.inventory.modal.as_mut() {
            Some(InventoryModal::Create(form)) => {
                if form.saving || form.unconfirmed.is_some() || form.conflict.is_some() {
                    return;
                }
                form.category = category.to_string();
                form.error = None;
                cx.notify();
            }
            Some(InventoryModal::Edit {
                form,
                category_warning,
                ..
            }) => {
                if form.saving || form.unconfirmed.is_some() || form.conflict.is_some() {
                    return;
                }
                form.category = category.to_string();
                *category_warning = None;
                form.error = None;
                cx.notify();
            }
            _ => {}
        }
    }

    pub fn inv_modal_set_supplier(&mut self, supplier: &str, cx: &mut Context<Self>) {
        if let Some(InventoryModal::Create(form)) | Some(InventoryModal::Edit { form, .. }) =
            self.inventory.modal.as_mut()
        {
            if form.saving || form.unconfirmed.is_some() || form.conflict.is_some() {
                return;
            }
            form.supplier = supplier.to_string();
            cx.notify();
        }
    }

    pub fn inv_save_product(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            self.inventory.modal.as_ref(),
            Some(InventoryModal::Edit {
                conflict: Some(_),
                ..
            })
        ) {
            self.notify(
                "Choose Load latest values or Keep my entries before saving.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        let Some(modal) = self.inventory.modal.as_ref() else {
            return;
        };
        if modal.is_busy() {
            return;
        }
        let (
            mode,
            expected_amount,
            name,
            price_raw,
            helper_raw,
            supply_raw,
            amount_raw,
            picture,
            category,
            supplier,
            category_confirmed,
        ) = match modal {
            InventoryModal::Create(form) => (
                ProductSaveMode::Create {
                    token: form.create_token.clone(),
                },
                None,
                form.name.read(cx).value().trim().to_string(),
                form.price.read(cx).value(),
                form.helper.read(cx).value(),
                form.supply.read(cx).value(),
                form.amount.read(cx).value(),
                form.picture.read(cx).value().trim().to_string(),
                form.category.clone(),
                form.supplier.clone(),
                false,
            ),
            InventoryModal::Edit {
                id,
                updated_at,
                expected_amount,
                original_category,
                form,
                category_warning,
                ..
            } => (
                ProductSaveMode::Edit {
                    id: id.clone(),
                    updated_at: *updated_at,
                    original_category: original_category.clone(),
                    category: form.category.clone(),
                    category_confirmed: category_warning.is_some(),
                },
                Some(*expected_amount),
                form.name.read(cx).value().trim().to_string(),
                form.price.read(cx).value(),
                form.helper.read(cx).value(),
                form.supply.read(cx).value(),
                form.amount.read(cx).value(),
                form.picture.read(cx).value().trim().to_string(),
                form.category.clone(),
                form.supplier.clone(),
                category_warning.is_some(),
            ),
            _ => return,
        };

        let set_error = |this: &mut Self, message: String, cx: &mut Context<Self>| {
            if let Some(InventoryModal::Create(form)) | Some(InventoryModal::Edit { form, .. }) =
                this.inventory.modal.as_mut()
            {
                form.saving = false;
                form.error = Some(message);
                cx.notify();
            }
        };

        let is_edit = matches!(mode, ProductSaveMode::Edit { .. });
        // Client-side validation matching the server's rules.
        if name.is_empty() {
            return set_error(self, "Enter a product name.".to_string(), cx);
        }
        if name.chars().count() > 200 {
            return set_error(
                self,
                "Product name must be at most 200 characters.".to_string(),
                cx,
            );
        }
        if !matches!(category.as_str(), "onigiri" | "food" | "snacks" | "other") {
            return set_error(self, "Choose a valid category.".to_string(), cx);
        }
        if !matches!(supplier.as_str(), "HDJ" | "Otaku") {
            return set_error(self, "Choose a valid supplier.".to_string(), cx);
        }
        let Ok(amount) = amount_raw.trim().parse::<i64>() else {
            return set_error(
                self,
                "Stock quantity must be a whole number (0 or more).".to_string(),
                cx,
            );
        };
        if !(0..=1_000_000).contains(&amount) {
            return set_error(
                self,
                "Stock quantity must be between 0 and 1,000,000.".to_string(),
                cx,
            );
        }
        if !picture.is_empty() && !picture.starts_with("https://") {
            return set_error(
                self,
                "Image URL must start with https:// or stay empty.".to_string(),
                cx,
            );
        }
        if category == "onigiri"
            && let Some(reason) = self.inventory.pricing.onigiri_save_block_reason()
        {
            return set_error(
                self,
                format!(
                    "{reason} Refresh inventory and try again before saving an Onigiri product."
                ),
                cx,
            );
        }
        let shared_onigiri = category == "onigiri" && self.inventory.pricing.pricing().is_some();
        let mut price_cents = 0i64;
        let mut helper_cents: Option<i64> = None;
        if !shared_onigiri {
            match parse_money_cents(&price_raw) {
                Ok(cents) => price_cents = cents,
                Err(message) => return set_error(self, message, cx),
            }
            if category == "onigiri" && price_cents < 1 {
                return set_error(
                    self,
                    "Onigiri regular price must be above 0,00 €.".to_string(),
                    cx,
                );
            }
            match parse_optional_money_cents(&helper_raw) {
                Ok(helper) => {
                    if let Some(helper) = helper
                        && helper > price_cents
                    {
                        return set_error(
                            self,
                            "Helper price cannot be higher than the regular price.".to_string(),
                            cx,
                        );
                    }
                    helper_cents = helper;
                }
                Err(message) => return set_error(self, message, cx),
            }
        }
        let supply_cents = match parse_optional_money_cents(&supply_raw) {
            Ok(value) => value,
            Err(message) => return set_error(self, message, cx),
        };

        let mut args = json!({
            "productname": name,
            "category": category,
            "supplier": supplier,
            "amount": amount,
            "picture": picture,
        });
        if !shared_onigiri {
            args["price"] = json!(price_cents as f64 / 100.0);
        } else if !is_edit {
            args["price"] = json!(0.0);
        }
        if let ProductSaveMode::Create { token } = &mode {
            args["createToken"] = json!(token);
        }
        if let ProductSaveMode::Edit { id, updated_at, .. } = &mode {
            args["id"] = json!(id);
            args["expectedUpdatedAt"] = json!(*updated_at);
            if let Some(expected_amount) = expected_amount {
                args["expectedAmount"] = json!(expected_amount);
            }
            if category_confirmed {
                args["confirmCategoryChange"] = json!(true);
            }
        }
        if !shared_onigiri {
            if let Some(cents) = helper_cents {
                args["helperPrice"] = json!(cents as f64 / 100.0);
            } else if is_edit {
                args["helperPrice"] = json!(null);
            }
        }
        if let Some(cents) = supply_cents {
            args["supplyCost"] = json!(cents as f64 / 100.0);
        } else if is_edit {
            args["supplyCost"] = json!(null);
        }

        if let Some(expected_amount) = expected_amount
            && let Some(pending) = stock_change_confirmation(&name, expected_amount, amount, &args)
        {
            if let Some(InventoryModal::Edit {
                form,
                pending_stock,
                ..
            }) = self.inventory.modal.as_mut()
            {
                if form.saving || pending_stock.is_some() {
                    return;
                }
                form.error = None;
                *pending_stock = Some(pending);
            }
            cx.notify();
            return;
        }

        let modal_seq = self.inventory.modal_seq;
        self.inv_send_product_save(modal_seq, mode, args, name, is_edit, cx);
    }

    fn inv_send_product_save(
        &mut self,
        modal_seq: u64,
        mode: ProductSaveMode,
        args: Value,
        product_name: String,
        is_edit: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(InventoryModal::Create(form)) | Some(InventoryModal::Edit { form, .. }) =
            self.inventory.modal.as_mut()
        {
            if form.saving || form.conflict.is_some() {
                return;
            }
            form.saving = true;
            form.error = None;
        }
        cx.notify();

        let client = self.client.clone();
        self.spawn_session_task(
            cx,
            move || -> CoreResult<ProductSaveOutcome> {
                match &mode {
                    ProductSaveMode::Edit {
                        id,
                        updated_at,
                        original_category,
                        category,
                        category_confirmed,
                    } => {
                        if category != original_category && !category_confirmed {
                            let usage = client.fetch_preorder_usage(id)?;
                            if usage.used {
                                return Ok(ProductSaveOutcome::NeedsCategoryConfirmation(usage));
                            }
                        }
                        match client.mutate::<Value>("products:update", args) {
                            Ok(_) => Ok(ProductSaveOutcome::Saved { duplicate: false }),
                            Err(error) if error.is_rejected() => {
                                match client.query::<Option<Product>>(
                                    "products:getById",
                                    json!({ "id": id }),
                                ) {
                                    Ok(None) => Ok(ProductSaveOutcome::Missing),
                                    Ok(Some(product))
                                        if product.updated_at.round() as i64 != *updated_at =>
                                    {
                                        Ok(ProductSaveOutcome::Conflict(product))
                                    }
                                    Ok(Some(_)) => Err(error),
                                    Err(refresh_error) if refresh_error.is_auth() => {
                                        Err(refresh_error)
                                    }
                                    Err(_) => Err(error),
                                }
                            }
                            Err(error) => Err(error),
                        }
                    }
                    ProductSaveMode::Create { .. } => {
                        let result =
                            client.mutate::<CreateProductResult>("products:create", args)?;
                        Ok(ProductSaveOutcome::Saved {
                            duplicate: result.duplicate,
                        })
                    }
                }
            },
            move |this, result, cx| match result {
                Ok(ProductSaveOutcome::Saved { duplicate }) => {
                    if !is_edit {
                        this.product_create_token.clear();
                    }
                    this.inv_modal_force_close(modal_seq, cx);
                    let verb = if is_edit { "updated" } else { "created" };
                    let duplicate_note = if duplicate && !is_edit {
                        " (already saved — no duplicate created)"
                    } else {
                        ""
                    };
                    this.notify(
                        format!("Product “{product_name}” {verb}{duplicate_note}."),
                        NoticeKind::Success,
                        cx,
                    );
                    this.load_inventory(cx, true);
                }
                Ok(ProductSaveOutcome::Missing) => {
                    if this.inventory.modal_seq == modal_seq
                        && let Some(InventoryModal::Edit {
                            form,
                            conflict,
                            category_warning,
                            pending_stock,
                            ..
                        }) = this.inventory.modal.as_mut()
                    {
                        form.saving = false;
                        form.error = Some(
                            "That product no longer exists. Close the dialog and refresh the list."
                                .to_string(),
                        );
                        *conflict = None;
                        *category_warning = None;
                        *pending_stock = None;
                    }
                    this.load_inventory(cx, true);
                }
                Ok(ProductSaveOutcome::Conflict(latest)) => {
                    if this.inventory.modal_seq == modal_seq
                        && let Some(InventoryModal::Edit {
                            form,
                            conflict,
                            category_warning,
                            pending_stock,
                            ..
                        }) = this.inventory.modal.as_mut()
                    {
                        form.saving = false;
                        form.error = None;
                        *conflict = Some(Box::new(latest));
                        *category_warning = None;
                        *pending_stock = None;
                    }
                    this.load_inventory(cx, true);
                }
                Ok(ProductSaveOutcome::NeedsCategoryConfirmation(usage)) => {
                    if this.inventory.modal_seq == modal_seq
                        && let Some(InventoryModal::Edit {
                            form,
                            category_warning,
                            ..
                        }) = this.inventory.modal.as_mut()
                    {
                        form.saving = false;
                        form.error = None;
                        *category_warning = Some(Box::new(usage));
                    }
                    cx.notify();
                }
                Err(error) => {
                    if error.is_auth() {
                        this.on_auth_expired(cx);
                    } else {
                        let message = error.message.clone();
                        if !this.inv_form_set_error(modal_seq, error, cx) {
                            this.notify(
                                format!("Could not save product “{product_name}”: {message}"),
                                NoticeKind::Error,
                                cx,
                            );
                        }
                    }
                }
            },
        );
    }

    pub fn inv_confirm_stock_change(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            self.inventory.modal.as_ref(),
            Some(InventoryModal::Edit {
                conflict: Some(_),
                ..
            })
        ) {
            return;
        }
        let Some(modal) = self.inventory.modal.as_ref() else {
            return;
        };
        if modal.is_busy() {
            return;
        }
        let (mode, pending, category_confirmed) = match modal {
            InventoryModal::Edit {
                id,
                updated_at,
                original_category,
                form,
                category_warning,
                pending_stock: Some(pending),
                ..
            } => (
                ProductSaveMode::Edit {
                    id: id.clone(),
                    updated_at: *updated_at,
                    original_category: original_category.clone(),
                    category: form.category.clone(),
                    category_confirmed: category_warning.is_some(),
                },
                pending.clone(),
                category_warning.is_some(),
            ),
            _ => return,
        };
        let mut args = pending.args;
        if category_confirmed {
            args["confirmCategoryChange"] = json!(true);
        }
        let modal_seq = self.inventory.modal_seq;
        self.inv_send_product_save(modal_seq, mode, args, pending.product_name, true, cx);
    }

    pub fn inv_cancel_stock_change(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(InventoryModal::Edit {
            form,
            pending_stock,
            ..
        }) = self.inventory.modal.as_mut()
        {
            if form.saving {
                return;
            }
            *pending_stock = None;
            form.error = None;
            cx.notify();
        }
    }

    pub fn inv_edit_load_latest(
        &mut self,
        _: &gpui_kit::ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(latest) = self.inventory.modal.as_ref().and_then(|modal| match modal {
            InventoryModal::Edit {
                conflict: Some(latest),
                ..
            } => Some(latest.as_ref().clone()),
            _ => None,
        }) else {
            return;
        };
        if let Some(InventoryModal::Edit {
            updated_at,
            expected_amount,
            original_category,
            form,
            conflict,
            category_warning,
            pending_stock,
            ..
        }) = self.inventory.modal.as_mut()
        {
            resolve_edit_conflict(
                updated_at,
                expected_amount,
                conflict,
                pending_stock,
                &latest,
            );
            *original_category = latest.category.clone();
            *category_warning = None;
            form.saving = false;
            form.error = None;
            form.category = latest.category.clone();
            form.supplier = latest.supplier.clone();
            let values = [
                (&form.name, latest.productname.clone()),
                (&form.price, money_input(latest.price)),
                (
                    &form.helper,
                    latest.helper_price.map(money_input).unwrap_or_default(),
                ),
                (
                    &form.supply,
                    latest.supply_cost.map(money_input).unwrap_or_default(),
                ),
                (&form.amount, latest.amount.to_string()),
                (&form.picture, latest.picture.clone().unwrap_or_default()),
            ];
            for (input, value) in values {
                input.update(cx, |input, cx| input.set_value(value, window, cx));
            }
        }
        cx.notify();
    }

    pub fn inv_edit_keep_entries(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(latest) = self.inventory.modal.as_ref().and_then(|modal| match modal {
            InventoryModal::Edit {
                conflict: Some(latest),
                ..
            } => Some(latest.as_ref().clone()),
            _ => None,
        }) else {
            return;
        };
        if let Some(InventoryModal::Edit {
            updated_at,
            expected_amount,
            original_category,
            form,
            conflict,
            category_warning,
            pending_stock,
            ..
        }) = self.inventory.modal.as_mut()
        {
            resolve_edit_conflict(
                updated_at,
                expected_amount,
                conflict,
                pending_stock,
                &latest,
            );
            *original_category = latest.category.clone();
            *category_warning = None;
            form.saving = false;
            form.error = None;
        }
        self.notify(
            format!(
                "Kept your entries against the latest saved row (current saved stock: {}). Review them — a different stock quantity will ask for confirmation before saving.",
                latest.amount
            ),
            NoticeKind::Warning,
            cx,
        );
    }

    pub fn inv_confirm_delete(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(modal) = self.inventory.modal.as_ref() else {
            return;
        };
        let (id, name) = match modal {
            InventoryModal::Delete {
                id,
                name,
                busy,
                error,
                ..
            } => {
                if *busy {
                    return;
                }
                let _ = error;
                (id.clone(), name.clone())
            }
            _ => return,
        };
        let modal_seq = self.inventory.modal_seq;
        if let Some(InventoryModal::Delete { busy, error, .. }) = self.inventory.modal.as_mut() {
            *busy = true;
            *error = None;
        }
        cx.notify();
        let client = self.client.clone();
        self.spawn_session_task(
            cx,
            move || client.mutate::<Value>("products:remove", json!({ "id": id })),
            move |this, result, cx| match result {
                Ok(_) => {
                    this.inv_modal_force_close(modal_seq, cx);
                    this.notify(
                        format!("Product “{name}” deleted."),
                        NoticeKind::Success,
                        cx,
                    );
                    this.load_inventory(cx, true);
                }
                Err(error) => {
                    if error.is_auth() {
                        this.on_auth_expired(cx);
                    } else {
                        let message = error.message;
                        if !this.inv_modal_set_error(modal_seq, message.clone(), cx) {
                            this.notify(
                                format!("Could not delete product “{name}”: {message}"),
                                NoticeKind::Error,
                                cx,
                            );
                        }
                    }
                }
            },
        );
    }

    pub fn inv_confirm_bulk_delete(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(InventoryModal::BulkDelete { ids, busy, .. }) = self.inventory.modal.as_ref()
        else {
            return;
        };
        if *busy {
            return;
        }
        let ids = ids.clone();
        let count = ids.len();
        let modal_seq = self.inventory.modal_seq;
        if let Some(InventoryModal::BulkDelete { busy, error, .. }) = self.inventory.modal.as_mut()
        {
            *busy = true;
            *error = None;
        }
        cx.notify();
        let client = self.client.clone();
        self.spawn_session_task(
            cx,
            move || client.mutate::<Value>("products:removeMany", json!({ "ids": ids })),
            move |this, result, cx| match result {
                Ok(_) => {
                    this.inventory.selected.clear();
                    this.inv_modal_force_close(modal_seq, cx);
                    this.notify(
                        format!(
                            "Deleted {count} selected {}.",
                            if count == 1 { "product" } else { "products" }
                        ),
                        NoticeKind::Success,
                        cx,
                    );
                    this.load_inventory(cx, true);
                }
                Err(error) => {
                    if error.is_auth() {
                        this.on_auth_expired(cx);
                    } else {
                        let message = error.message;
                        if !this.inv_modal_set_error(modal_seq, message.clone(), cx) {
                            this.notify(
                                format!("Could not delete selected products: {message}"),
                                NoticeKind::Error,
                                cx,
                            );
                        }
                    }
                }
            },
        );
    }

    // ---------- pricing ----------

    fn inv_product_change_blocked(&mut self, cx: &mut Context<Self>) -> bool {
        if self.inventory.pricing_refreshing_impact {
            self.notify(
                "Wait for the pricing impact check to finish before changing products.",
                NoticeKind::Warning,
                cx,
            );
            return true;
        }
        false
    }

    fn inv_pricing_save_blocked(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(reason) = self.inventory.pricing.onigiri_save_block_reason() {
            self.inventory.pricing_error_inline =
                Some(format!("{reason} Refresh inventory and try again."));
            cx.notify();
            return true;
        }
        false
    }

    pub fn inv_toggle_pricing(
        &mut self,
        _: &gpui_kit::ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.inventory.pricing_saving || self.inventory.pricing_refreshing_impact {
            return;
        }
        if self.inventory.pricing_confirm.is_some() {
            return;
        }
        let opening = !self.inventory.pricing_open;
        if opening && !self.inventory.pricing.is_confirmed() {
            return;
        }
        self.inventory.pricing_open = opening;
        if opening {
            self.inventory.pricing_error_inline = None;
            let (regular, helper) = match &self.inventory.pricing {
                OnigiriPricingState::Loaded(pricing) => (
                    money_input(pricing.price),
                    pricing.helper_price.map(money_input).unwrap_or_default(),
                ),
                _ => (String::new(), String::new()),
            };
            self.inventory
                .pricing_regular
                .update(cx, |input, cx| input.set_value(regular, window, cx));
            self.inventory
                .pricing_helper
                .update(cx, |input, cx| input.set_value(helper, window, cx));
            self.inventory
                .pricing_regular
                .update(cx, |state, cx| state.focus(window, cx));
        }
        cx.notify();
    }

    pub fn inv_cancel_pricing_confirm(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.inventory.pricing_saving {
            return;
        }
        self.inventory.pricing_confirm = None;
        cx.notify();
    }

    pub fn inv_confirm_pricing(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.inventory.pricing_saving {
            return;
        }
        let Some((regular_cents, helper_cents)) = self
            .inventory
            .pricing_confirm
            .as_ref()
            .map(|confirm| (confirm.regular_cents, confirm.helper_cents))
        else {
            return;
        };
        self.inv_commit_pricing(regular_cents, helper_cents, cx);
    }

    fn inv_commit_pricing(
        &mut self,
        regular_cents: i64,
        helper_cents: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        if self.inventory.pricing_saving || self.inv_pricing_save_blocked(cx) {
            return;
        }
        self.inventory.pricing_error_inline = None;
        self.inventory.pricing_saving = true;
        cx.notify();
        let client = self.client.clone();
        self.spawn_session_task(
            cx,
            move || {
                client.mutate::<Value>(
                    "products:updateOnigiriPricing",
                    json!({
                        "price": regular_cents as f64 / 100.0,
                        "helperPrice": helper_cents.map(|c| c as f64 / 100.0),
                    }),
                )
            },
            |this, result, cx| {
                this.inventory.pricing_saving = false;
                match result {
                    Ok(_) => {
                        this.inventory.pricing_open = false;
                        this.inventory.pricing_confirm = None;
                        this.inventory.pricing_error_inline = None;
                        this.inventory.pricing_seq = this.inventory.pricing_seq.wrapping_add(1);
                        this.notify(
                            "Shared Onigiri prices saved — every Onigiri product now uses these prices.",
                            NoticeKind::Success,
                            cx,
                        );
                        this.load_inventory(cx, true);
                    }
                    Err(error) => {
                        if error.is_auth() {
                            this.on_auth_expired(cx);
                        } else {
                            this.inventory.pricing_error_inline = Some(error.message);
                        }
                    }
                }
            },
        );
    }

    pub fn inv_save_pricing(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.inventory.pricing_saving || self.inventory.pricing_refreshing_impact {
            return;
        }
        if self.inventory.pricing_confirm.is_some() {
            return;
        }
        if self.inv_pricing_save_blocked(cx) {
            return;
        }
        let regular_raw = self.inventory.pricing_regular.read(cx).value();
        let helper_raw = self.inventory.pricing_helper.read(cx).value();
        let (regular_cents, helper_cents) =
            match parse_onigiri_pricing_inputs(&regular_raw, &helper_raw) {
                Ok(prices) => prices,
                Err(message) => {
                    self.inventory.pricing_error_inline = Some(message);
                    cx.notify();
                    return;
                }
            };
        self.inventory.pricing_error_inline = None;
        self.inventory.pricing_refreshing_impact = true;
        self.inventory.pricing_seq = self.inventory.pricing_seq.wrapping_add(1);
        let seq = self.inventory.pricing_seq;
        cx.notify();
        let client = self.client.clone();
        self.spawn_session_task(
            cx,
            move || client.fetch_pricing_impact(now_ms()),
            move |this, result, cx| {
                if this.inventory.pricing_seq != seq {
                    return;
                }
                this.inventory.pricing_refreshing_impact = false;
                match result {
                    Ok(impact) => {
                        this.inventory.impact = OnigiriImpactState::Loaded(impact);
                    }
                    Err(error) => {
                        if error.is_auth() {
                            this.on_auth_expired(cx);
                            return;
                        }
                        this.inventory.impact = OnigiriImpactState::Failed(error.message);
                    }
                }
                if this.inv_pricing_save_blocked(cx) {
                    return;
                }
                if this.inventory.impact.needs_confirmation() {
                    this.inventory.pricing_confirm = Some(PricingConfirmState {
                        regular_cents,
                        helper_cents,
                        impact: this.inventory.impact.clone(),
                    });
                    cx.notify();
                } else {
                    this.inv_commit_pricing(regular_cents, helper_cents, cx);
                }
            },
        );
    }

    // ---------- filters, selection, export ----------

    pub fn inv_set_supplier(&mut self, value: &str, cx: &mut Context<Self>) {
        self.inventory.supplier_filter = value.to_string();
        cx.notify();
    }
    pub fn inv_set_category(&mut self, value: &str, cx: &mut Context<Self>) {
        self.inventory.category_filter = value.to_string();
        cx.notify();
    }
    pub fn inv_set_stock(&mut self, value: &str, cx: &mut Context<Self>) {
        self.inventory.stock_filter = value.to_string();
        cx.notify();
    }
    pub fn inv_cycle_sort(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.inventory.sort = self.inventory.sort.next();
        cx.notify();
    }
    pub fn inv_clear_filters(
        &mut self,
        _: &gpui_kit::ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.inventory.supplier_filter = "all".to_string();
        self.inventory.category_filter = "all".to_string();
        self.inventory.stock_filter = "all".to_string();
        self.inventory
            .search
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }
    pub fn inv_toggle_selected(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(pos) = self.inventory.selected.iter().position(|item| item == id) {
            self.inventory.selected.remove(pos);
        } else {
            self.inventory.selected.push(id.to_string());
        }
        cx.notify();
    }
    pub fn inv_toggle_select_all(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let filtered: Vec<String> =
            filtered_products(&self.inventory, &self.inventory.search.read(cx).value())
                .iter()
                .map(|p| p.id.clone())
                .collect();
        if filtered
            .iter()
            .all(|id| self.inventory.selected.contains(id))
        {
            for id in filtered {
                self.inventory.selected.retain(|item| item != &id);
            }
        } else {
            for id in filtered {
                if !self.inventory.selected.contains(&id) {
                    self.inventory.selected.push(id);
                }
            }
        }
        cx.notify();
    }
    pub fn inv_clear_selection(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.inventory.selected.clear();
        cx.notify();
    }

    pub fn inv_export(&mut self, scope: &'static str, cx: &mut Context<Self>) {
        let busy = match scope {
            "all" => self.inventory.exporting_all,
            "filtered" => self.inventory.exporting_filtered,
            "selected" => self.inventory.exporting_selected,
            _ => return,
        };
        if busy {
            return;
        }
        if self.inventory.loading {
            self.notify(
                "Inventory is still loading. Try exporting again once it finishes.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        if self.inventory.error.is_some() {
            self.notify(
                if self.inventory.loaded_once {
                    "Inventory could not be refreshed. Retry before exporting."
                } else {
                    "Inventory could not be loaded. Retry before exporting."
                },
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        if !self.inventory.loaded_once {
            self.notify(
                "Inventory has not loaded yet. Refresh before exporting.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        let search = self.inventory.search.read(cx).value();
        if scope == "filtered" && !self.inventory.has_active_filters(&search) {
            self.notify(
                "Apply a search or filter before exporting filtered CSV.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        let products: Vec<Product> = match scope {
            "all" => self.inventory.products.clone(),
            "filtered" => filtered_products(&self.inventory, &search),
            "selected" => self
                .inventory
                .products
                .iter()
                .filter(|p| self.inventory.selected.contains(&p.id))
                .cloned()
                .collect(),
            _ => Vec::new(),
        };
        if products.is_empty() {
            self.notify(
                if scope == "selected" {
                    "Select at least one product to export."
                } else {
                    "No products match this export."
                },
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        match scope {
            "all" => self.inventory.exporting_all = true,
            "filtered" => self.inventory.exporting_filtered = true,
            "selected" => self.inventory.exporting_selected = true,
            _ => {}
        }
        cx.notify();
        let csv = stock_csv(&products);
        let filename = format!("stock-{}.csv", today_input());
        self.spawn_session_task(
            cx,
            move || write_csv(&filename, &csv),
            move |this, result, cx| {
                match scope {
                    "all" => this.inventory.exporting_all = false,
                    "filtered" => this.inventory.exporting_filtered = false,
                    "selected" => this.inventory.exporting_selected = false,
                    _ => {}
                }
                match result {
                    Ok(path) => this.notify(
                        format!("Stock CSV saved to {}", path.display()),
                        NoticeKind::Success,
                        cx,
                    ),
                    Err(error) => this.notify(error.message, NoticeKind::Error, cx),
                }
            },
        );
    }
}

fn filtered_products(state: &InventoryState, search: &str) -> Vec<Product> {
    let query = search.trim().to_lowercase();
    let mut filtered: Vec<Product> = state
        .products
        .iter()
        .filter(|p| {
            let matches_query = query.is_empty()
                || p.productname.to_lowercase().contains(&query)
                || category_label(&p.category).to_lowercase().contains(&query)
                || p.supplier.to_lowercase().contains(&query);
            let matches_supplier =
                state.supplier_filter == "all" || p.supplier == state.supplier_filter;
            let matches_category =
                state.category_filter == "all" || p.category == state.category_filter;
            let matches_stock = match state.stock_filter.as_str() {
                "in" => p.amount > 0,
                "out" => p.amount == 0,
                _ => true,
            };
            matches_query && matches_supplier && matches_category && matches_stock
        })
        .cloned()
        .collect();
    match state.sort {
        InventorySort::NameAsc => filtered.sort_by_key(|p| p.productname.to_lowercase()),
        InventorySort::PriceAsc => filtered.sort_by(|a, b| {
            a.price
                .partial_cmp(&b.price)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    a.productname
                        .to_lowercase()
                        .cmp(&b.productname.to_lowercase())
                })
        }),
        InventorySort::PriceDesc => filtered.sort_by(|a, b| {
            b.price
                .partial_cmp(&a.price)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    a.productname
                        .to_lowercase()
                        .cmp(&b.productname.to_lowercase())
                })
        }),
        InventorySort::StockAsc => filtered.sort_by(|a, b| {
            a.amount
                .cmp(&b.amount)
                .then_with(|| a.productname.cmp(&b.productname))
        }),
        InventorySort::StockDesc => filtered.sort_by(|a, b| {
            b.amount
                .cmp(&a.amount)
                .then_with(|| a.productname.cmp(&b.productname))
        }),
    }
    filtered
}

pub fn stock_csv(products: &[Product]) -> String {
    let has_picture = products.iter().any(|p| {
        p.picture
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false)
    });
    let has_helper = products.iter().any(|p| p.helper_price.is_some());
    let has_supply = products.iter().any(|p| p.supply_cost.is_some());

    let mut headers = vec![
        "productname".to_string(),
        "price".to_string(),
        "category".to_string(),
        "supplier".to_string(),
        "amount".to_string(),
    ];
    if has_picture {
        headers.push("picture".to_string());
    }
    if has_helper {
        headers.push("helperPrice".to_string());
    }
    if has_supply {
        headers.push("supplyCost".to_string());
    }
    headers.push("_id".to_string());

    let mut lines = vec![csv_row(&headers)];
    for p in products {
        let mut cells = vec![
            p.productname.clone(),
            eur(cents_from_amount(p.price)),
            p.category.clone(),
            p.supplier.clone(),
            p.amount.to_string(),
        ];
        if has_picture {
            cells.push(p.picture.clone().unwrap_or_default());
        }
        if has_helper {
            cells.push(eur_opt(p.helper_price.map(cents_from_amount)));
        }
        if has_supply {
            cells.push(eur_opt(p.supply_cost.map(cents_from_amount)));
        }
        cells.push(p.id.clone());
        lines.push(csv_row(&cells));
    }
    lines.join("\r\n")
}

fn stock_class(amount: i64) -> (&'static str, Rgba, Rgba) {
    if amount <= 0 {
        ("OUT OF STOCK", red(), on_primary())
    } else if amount <= 3 {
        (
            if amount == 1 {
                "1 LEFT · LOW"
            } else {
                "LOW STOCK"
            },
            yellow_soft(),
            ink(),
        )
    } else {
        ("IN STOCK", green_soft(), ink())
    }
}

fn stock_label(amount: i64) -> String {
    if amount <= 0 {
        "Out of stock".to_string()
    } else if amount == 1 {
        "1 left · low".to_string()
    } else {
        format!("{amount} in stock")
    }
}

fn category_chip(label: &str, _active: bool) -> gpui_kit::component::tag::Tag {
    let (bg, fg) = match label {
        "Onigiri" => (blue_soft(), ink()),
        "Food" => (yellow_soft(), ink()),
        "Snacks" => (green_soft(), ink()),
        _ => (paper_3(), ink_2()),
    };
    badge(label.to_string(), bg, fg)
}

pub fn render_inventory(this: &mut AppRoot, cx: &mut Context<AppRoot>) -> AnyElement {
    let search_value = this.inventory.search.read(cx).value();
    let filtered = filtered_products(&this.inventory, &search_value);
    let total_count = this.inventory.products.len();
    let filtered_count = filtered.len();
    let loading = this.inventory.loading;
    let loaded = this.inventory.loaded_once;
    let error = this.inventory.error.clone();
    let view = load_view(loaded, error.is_some());
    let has_filters = this.inventory.has_active_filters(&search_value);
    let selected_count = this.inventory.selected.len();
    let exporting_all = this.inventory.exporting_all;
    let exporting_filtered = this.inventory.exporting_filtered;
    let exporting_selected = this.inventory.exporting_selected;
    let exports_ready = loaded && !loading && error.is_none();
    let can_export_all = exports_ready && total_count > 0 && !exporting_all;
    let can_export_filtered =
        exports_ready && has_filters && filtered_count > 0 && !exporting_filtered;
    let can_export_selected = exports_ready && selected_count > 0 && !exporting_selected;

    let pricing_state = this.inventory.pricing.clone();
    let pricing_summary = match &pricing_state {
        OnigiriPricingState::Loading => "Loading shared Onigiri prices…".to_string(),
        OnigiriPricingState::NotConfigured => {
            "Not configured yet — the first Onigiri product or a save sets the shared price."
                .to_string()
        }
        OnigiriPricingState::Loaded(pricing) => match pricing.helper_price {
            Some(helper) => format!(
                "Regular {} · helpers pay {}",
                eur(cents_from_amount(pricing.price)),
                eur(cents_from_amount(helper))
            ),
            None => format!(
                "Regular {} · helpers pay the regular price",
                eur(cents_from_amount(pricing.price))
            ),
        },
        OnigiriPricingState::Failed(_) => {
            "Shared Onigiri prices could not be loaded. Refresh inventory before saving Onigiri items."
                .to_string()
        }
    };
    let pricing_failure = match &pricing_state {
        OnigiriPricingState::Failed(error) => Some(format!(
            "{error} Refresh inventory and try again before saving Onigiri items."
        )),
        _ => None,
    };
    let pricing_editable = pricing_state.is_confirmed();
    let impact_state = this.inventory.impact.clone();
    let pricing_open = this.inventory.pricing_open;
    let pricing_saving = this.inventory.pricing_saving;
    let pricing_refreshing_impact = this.inventory.pricing_refreshing_impact;
    let pricing_busy = pricing_saving || pricing_refreshing_impact;
    let pricing_error_inline = this.inventory.pricing_error_inline.clone();
    let supplier_filter = this.inventory.supplier_filter.clone();
    let category_filter = this.inventory.category_filter.clone();
    let stock_filter = this.inventory.stock_filter.clone();
    let sort_label = this.inventory.sort.label();

    let mut page = div()
        .id("inventory-scroll")
        .size_full()
        .overflow_y_scrollbar()
        .flex()
        .flex_col()
        .gap(px(16.))
        .p(px(28.));

    // Header
    let mut header_actions = div().flex().flex_row().gap(px(8.)).child(
        button(
            "inv-export-all",
            if exporting_all {
                "Generating CSV…"
            } else {
                "Export all CSV"
            },
            BtnKind::Default,
            BtnSize::Sm,
        )
        .disabled(!can_export_all)
        .when(!can_export_all, |d| d.opacity(0.45))
        .on_click(cx.listener(|this, _, _, cx| this.inv_export("all", cx))),
    );
    let mut filtered_btn = button(
        "inv-export-filtered",
        if exporting_filtered {
            "Generating CSV…"
        } else {
            "Export filtered CSV"
        },
        BtnKind::Default,
        BtnSize::Sm,
    )
    .disabled(!can_export_filtered)
    .on_click(cx.listener(|this, _, _, cx| this.inv_export("filtered", cx)));
    if !can_export_filtered {
        filtered_btn = filtered_btn.opacity(0.45);
    }
    header_actions = header_actions.child(filtered_btn).child(
        primary_button("inv-add-product", "+ Add product", BtnSize::Md, cx)
            .on_click(cx.listener(AppRoot::inv_open_create)),
    );
    page = page.child(
        div()
            .flex()
            .flex_row()
            .items_end()
            .justify_between()
            .gap(px(16.))
            .child(page_heading(
                "STOCK ROOM · INVENTORY",
                "Inventory",
                "Count it, price it, find it. Every change saves straight to the shared Convex ledger and appears on the POS.",
            ))
            .child(header_actions),
    );

    if let Some(error) = &error {
        let (title, detail) = if loaded {
            (
                "Inventory could not be refreshed",
                format!("Showing the last loaded inventory. {error}"),
            )
        } else {
            ("Inventory could not be loaded", error.clone())
        };
        page = page.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(banner("error", title, Some(&detail)))
                .child(
                    div().flex().flex_row().child(
                        button(
                            "inv-retry",
                            if loading { "Retrying…" } else { "Try again" },
                            BtnKind::Default,
                            BtnSize::Md,
                        )
                        .when(loading, |d| d.opacity(0.55))
                        .on_click(cx.listener(|this, _, _, cx| this.load_inventory(cx, false))),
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
                        .child("Loading inventory from Convex…"),
                ),
            );
        }
        return with_inventory_modal(page, this, cx);
    }

    // Shared Onigiri prices ticket
    let mut pricing_ticket = ticket().p(px(14.)).gap(px(10.)).child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(bold_text("Shared Onigiri prices", 17., ink()))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(ink_2())
                            .child(pricing_summary),
                    ),
            )
            .child(
                yellow_button(
                    "inv-pricing-toggle",
                    if pricing_open {
                        "Close prices"
                    } else {
                        "Edit prices"
                    },
                    BtnSize::Sm,
                    cx,
                )
                .disabled((!pricing_editable && !pricing_open) || pricing_busy)
                .when((!pricing_editable && !pricing_open) || pricing_busy, |d| {
                    d.opacity(0.45)
                })
                .on_click(cx.listener(AppRoot::inv_toggle_pricing)),
            ),
    );
    if let Some(error) = &pricing_failure {
        pricing_ticket = pricing_ticket.child(banner(
            "error",
            "Shared Onigiri prices could not be loaded",
            Some(error),
        ));
    }
    if let Some(error) = &pricing_error_inline {
        pricing_ticket =
            pricing_ticket.child(banner("error", "Could not save shared prices", Some(error)));
    }
    if pricing_open {
        if pricing_refreshing_impact || matches!(impact_state, OnigiriImpactState::Loading) {
            pricing_ticket = pricing_ticket.child(
                div()
                    .px(px(10.))
                    .py(px(8.))
                    .bg(paper_2())
                    .border_1()
                    .border_color(border())
                    .rounded(rd(8.))
                    .text_size(px(12.))
                    .text_color(muted())
                    .child("Calculating how many products and forms this would reprice…"),
            );
        } else {
            match &impact_state {
                OnigiriImpactState::Loaded(impact) => {
                    pricing_ticket = pricing_ticket.child(
                        div()
                            .px(px(10.))
                            .py(px(8.))
                            .bg(blue_soft())
                            .border_1()
                            .border_color(border())
                            .rounded(rd(8.))
                            .text_size(px(12.))
                            .text_color(ink())
                            .child(format!(
                                "{} Onigiri prices are shared by every Onigiri product.",
                                format_impact_counts(impact)
                            )),
                    );
                }
                OnigiriImpactState::Failed(error) => {
                    pricing_ticket = pricing_ticket.child(banner(
                        "error",
                        "Pricing impact unavailable",
                        Some(&format_impact_unavailable_statement(Some(error))),
                    ));
                }
                OnigiriImpactState::Loading => {}
            }
        }
        pricing_ticket = pricing_ticket
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(12.))
                    .child(
                        field(
                            "Regular price (€)",
                            input_view(&this.inventory.pricing_regular)
                                .disabled(!pricing_editable || pricing_busy),
                        )
                        .flex_1(),
                    )
                    .child(
                        field(
                            "Helper price (€) — optional",
                            input_view(&this.inventory.pricing_helper)
                                .disabled(!pricing_editable || pricing_busy),
                        )
                        .flex_1(),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        primary_button(
                            "inv-pricing-save",
                            if pricing_saving {
                                "Saving prices…"
                            } else if pricing_refreshing_impact {
                                "Checking impact…"
                            } else {
                                "Save Onigiri prices"
                            },
                            BtnSize::Md,
                            cx,
                        )
                        .disabled(pricing_busy || !pricing_editable)
                        .when(pricing_busy || !pricing_editable, |d| d.opacity(0.5))
                        .on_click(cx.listener(AppRoot::inv_save_pricing)),
                    )
                    .child(div().text_size(px(12.)).text_color(muted()).child(
                        "Reprices every Onigiri product at POS and in active preorder forms.",
                    )),
            );
    }
    page = page.child(pricing_ticket);

    // Products ticket
    let mut products_ticket = ticket().p(px(16.)).gap(px(12.)).child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(bold_text("Products", 21., ink()))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(muted())
                            .child("Stock, prices, helper prices, and supply costs."),
                    ),
            )
            .child(badge(
                format!("{filtered_count} SHOWN / {total_count} TOTAL"),
                ink(),
                paper_2(),
            )),
    );

    // Toolbar
    products_ticket = products_ticket
        .child(
            div()
                .flex()
                .flex_row()
                .items_end()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .w(px(250.))
                        .child(label("Search"))
                        .child(input_view(&this.inventory.search)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .child(label("Supplier"))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap(px(5.))
                                .child(filter_chip(
                                    "inv-sup-all".to_string(),
                                    "All",
                                    supplier_filter == "all",
                                    cx.listener(|this, _, _, cx| this.inv_set_supplier("all", cx)),
                                ))
                                .child(filter_chip(
                                    "inv-sup-hdj".to_string(),
                                    "HDJ",
                                    supplier_filter == "HDJ",
                                    cx.listener(|this, _, _, cx| this.inv_set_supplier("HDJ", cx)),
                                ))
                                .child(filter_chip(
                                    "inv-sup-otaku".to_string(),
                                    "Otaku",
                                    supplier_filter == "Otaku",
                                    cx.listener(|this, _, _, cx| this.inv_set_supplier("Otaku", cx)),
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .child(label("Category"))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap(px(5.))
                                .child(filter_chip(
                                    "inv-cat-all".to_string(),
                                    "All",
                                    category_filter == "all",
                                    cx.listener(|this, _, _, cx| this.inv_set_category("all", cx)),
                                ))
                                .child(filter_chip(
                                    "inv-cat-onigiri".to_string(),
                                    "Onigiri",
                                    category_filter == "onigiri",
                                    cx.listener(|this, _, _, cx| this.inv_set_category("onigiri", cx)),
                                ))
                                .child(filter_chip(
                                    "inv-cat-food".to_string(),
                                    "Food",
                                    category_filter == "food",
                                    cx.listener(|this, _, _, cx| this.inv_set_category("food", cx)),
                                ))
                                .child(filter_chip(
                                    "inv-cat-snacks".to_string(),
                                    "Snacks",
                                    category_filter == "snacks",
                                    cx.listener(|this, _, _, cx| this.inv_set_category("snacks", cx)),
                                ))
                                .child(filter_chip(
                                    "inv-cat-other".to_string(),
                                    "Other",
                                    category_filter == "other",
                                    cx.listener(|this, _, _, cx| this.inv_set_category("other", cx)),
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .child(label("Stock"))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap(px(5.))
                                .child(filter_chip(
                                    "inv-stock-all".to_string(),
                                    "All",
                                    stock_filter == "all",
                                    cx.listener(|this, _, _, cx| this.inv_set_stock("all", cx)),
                                ))
                                .child(filter_chip(
                                    "inv-stock-in".to_string(),
                                    "In stock",
                                    stock_filter == "in",
                                    cx.listener(|this, _, _, cx| this.inv_set_stock("in", cx)),
                                ))
                                .child(filter_chip(
                                    "inv-stock-out".to_string(),
                                    "Out",
                                    stock_filter == "out",
                                    cx.listener(|this, _, _, cx| this.inv_set_stock("out", cx)),
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .child(label("Sort"))
                        .child(
                            button(
                                "inv-sort",
                                format!("{} ↻", sort_label),
                                BtnKind::Default,
                                BtnSize::Sm,
                            )
                            .on_click(cx.listener(AppRoot::inv_cycle_sort)),
                        ),
                )
                .when(has_filters, |d| {
                    d.child(
                        button("inv-clear-filters", "Reset filters", BtnKind::Ghost, BtnSize::Sm)
                            .on_click(cx.listener(AppRoot::inv_clear_filters)),
                    )
                }),
        )
        .when(has_filters, |d| {
            d.child(
                div()
                    .text_size(px(12.))
                    .text_color(muted())
                    .child("“Export filtered CSV” exports the products matching the current search and filters."),
            )
        });

    // Selected bar
    if selected_count > 0 {
        let bar = div()
            .id("inv-selected-bar")
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .px(px(12.))
            .py(px(8.))
            .bg(blue_soft())
            .border_1()
            .border_color(border())
            .rounded(rd(9.))
            .child(
                div()
                    .font_family(sans())
                    .font_weight(BOLD)
                    .text_size(px(13.))
                    .text_color(ink())
                    .child(format!("{selected_count} selected on this list")),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(6.))
                    .child(
                        button(
                            "inv-export-selected",
                            if exporting_selected {
                                "Generating CSV…"
                            } else {
                                "Export selected CSV"
                            },
                            BtnKind::Default,
                            BtnSize::Sm,
                        )
                        .disabled(!can_export_selected)
                        .when(!can_export_selected, |d| d.opacity(0.45))
                        .on_click(cx.listener(|this, _, _, cx| this.inv_export("selected", cx))),
                    )
                    .child(
                        danger_button("inv-bulk-delete", "Delete selected", BtnSize::Sm, cx)
                            .on_click(cx.listener(AppRoot::inv_open_bulk_delete)),
                    )
                    .child(
                        button("inv-clear-selection", "Clear", BtnKind::Ghost, BtnSize::Sm)
                            .on_click(cx.listener(AppRoot::inv_clear_selection)),
                    ),
            );
        products_ticket = products_ticket.child(bar);
    }

    // Table
    if total_count == 0 {
        products_ticket = products_ticket.child(empty_state(
            "◌",
            "No products yet",
            "Create a product to start tracking stock and prices.",
        ));
    } else if filtered_count == 0 {
        products_ticket = products_ticket.child(empty_state(
            "⌕",
            "No products match these filters",
            "Clear the search or choose a different category, stock, or supplier filter.",
        ));
    } else {
        let all_selected = filtered
            .iter()
            .all(|p| this.inventory.selected.contains(&p.id));
        let mut table = div()
            .flex()
            .flex_col()
            .w_full()
            .border_1()
            .border_color(border())
            .rounded(rd(10.))
            .overflow_hidden()
            .bg(paper_2());

        // Header row
        table = table.child(
            div()
                .flex()
                .flex_row()
                .w_full()
                .items_center()
                .bg(ink())
                .text_color(paper_2())
                .font_family(mono())
                .text_size(px(10.))
                .child(
                    Checkbox::new("inv-select-all")
                        .checked(all_selected)
                        .indeterminate(
                            !all_selected
                                && filtered
                                    .iter()
                                    .any(|p| this.inventory.selected.contains(&p.id)),
                        )
                        .accessibility_label("Select all shown products")
                        .cursor_pointer()
                        .flex_none()
                        .w(px(38.))
                        .px(px(10.))
                        .py(px(8.))
                        .items_center()
                        .justify_center()
                        .on_click(cx.listener(|this, _checked, window, cx| {
                            this.inv_toggle_select_all(&gpui_kit::ClickEvent::default(), window, cx)
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(180.))
                        .px(px(6.))
                        .py(px(8.))
                        .child("PRODUCT"),
                )
                .child(div().w(px(82.)).px(px(6.)).py(px(8.)).child("CATEGORY"))
                .child(div().w(px(84.)).px(px(6.)).py(px(8.)).child("PRICE"))
                .child(div().w(px(76.)).px(px(6.)).py(px(8.)).child("HELPER"))
                .child(div().w(px(78.)).px(px(6.)).py(px(8.)).child("SUPPLY"))
                .child(div().w(px(68.)).px(px(6.)).py(px(8.)).child("SUPPLIER"))
                .child(div().w(px(108.)).px(px(6.)).py(px(8.)).child("STOCK"))
                .child(div().w(px(112.)).px(px(6.)).py(px(8.)).child("ACTIONS")),
        );

        for (index, product) in filtered.iter().enumerate() {
            let is_selected = this.inventory.selected.contains(&product.id);
            let (stock_bg, stock_fg) = {
                let (_, bg, fg) = stock_class(product.amount);
                (bg, fg)
            };
            let row_bg = if is_selected {
                blue_soft().opacity(0.55)
            } else if index % 2 == 0 {
                paper_2()
            } else {
                row_alt()
            };
            let product_for_edit = product.clone();
            let product_for_delete = product.clone();
            let id = product.id.clone();
            let table_row = div()
                .flex()
                .flex_row()
                .w_full()
                .items_center()
                .bg(row_bg)
                .border_t_1()
                .border_color(ink().opacity(0.14))
                .text_size(px(13.))
                .text_color(ink())
                .child(
                    Checkbox::new(format!("inv-select-{}", product.id))
                        .checked(is_selected)
                        .accessibility_label(format!("Select {}", product.productname))
                        .cursor_pointer()
                        .flex_none()
                        .w(px(38.))
                        .px(px(10.))
                        .py(px(9.))
                        .items_center()
                        .justify_center()
                        .on_click(cx.listener(move |this, _checked, _, cx| {
                            this.inv_toggle_selected(&id, cx)
                        })),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(180.))
                        .px(px(6.))
                        .py(px(7.))
                        .gap(px(1.))
                        .child(
                            div()
                                .font_family(sans())
                                .font_weight(SEMIBOLD)
                                .text_size(px(13.))
                                .child(product.productname.clone()),
                        )
                        .child(
                            div()
                                .font_family(mono())
                                .text_size(px(9.))
                                .text_color(ink_2())
                                .child(product.id.clone()),
                        ),
                )
                .child(
                    div()
                        .w(px(82.))
                        .px(px(6.))
                        .py(px(9.))
                        .child(category_chip(category_label(&product.category), true)),
                )
                .child(
                    div()
                        .w(px(84.))
                        .px(px(6.))
                        .py(px(9.))
                        .font_family(sans())
                        .font_weight(BOLD)
                        .child(eur(product.price_cents())),
                )
                .child(
                    div()
                        .w(px(76.))
                        .px(px(6.))
                        .py(px(9.))
                        .text_size(px(12.))
                        .child(eur_opt(product.helper_cents())),
                )
                .child(
                    div()
                        .w(px(78.))
                        .px(px(6.))
                        .py(px(9.))
                        .text_size(px(12.))
                        .child(eur_opt(product.supply_cents())),
                )
                .child(
                    div()
                        .w(px(68.))
                        .px(px(6.))
                        .py(px(9.))
                        .child(product.supplier.clone()),
                )
                .child(div().w(px(108.)).px(px(6.)).py(px(9.)).child(badge(
                    stock_label(product.amount),
                    stock_bg,
                    stock_fg,
                )))
                .child(
                    div()
                        .w(px(112.))
                        .px(px(6.))
                        .py(px(7.))
                        .flex()
                        .flex_row()
                        .gap(px(4.))
                        .child(
                            button(
                                format!("inv-edit-{}", product.id),
                                "Edit",
                                BtnKind::Ghost,
                                BtnSize::Sm,
                            )
                            .on_click(cx.listener(
                                move |this, ev, window, cx| {
                                    this.inv_edit_selected(&product_for_edit, ev, window, cx)
                                },
                            )),
                        )
                        .child(
                            button(
                                format!("inv-del-{}", product.id),
                                "Delete",
                                BtnKind::Ghost,
                                BtnSize::Sm,
                            )
                            .text_color(red_2())
                            .on_click(cx.listener(
                                move |this, ev, window, cx| {
                                    this.inv_delete_from_product(
                                        &product_for_delete,
                                        ev,
                                        window,
                                        cx,
                                    )
                                },
                            )),
                        ),
                );
            table = table.child(table_row);
        }
        products_ticket = products_ticket.child(table);
        products_ticket = products_ticket.child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .child(div().text_size(px(12.)).text_color(muted()).child(format!(
                    "Showing {} of {} product{}{}",
                    filtered_count,
                    total_count,
                    if total_count == 1 { "" } else { "s" },
                    if has_filters { " matching filters" } else { "" }
                )))
                .child(
                    div()
                        .font_family(mono())
                        .text_size(px(11.))
                        .text_color(muted())
                        .child("Live refresh every 5 s"),
                ),
        );
    }
    page = page.child(products_ticket);

    with_inventory_modal(page, this, cx)
}

fn with_inventory_modal(
    page: impl IntoElement,
    this: &mut AppRoot,
    cx: &mut Context<AppRoot>,
) -> AnyElement {
    let mut root = div().relative().size_full().child(page);
    if let Some(modal_card) = render_inventory_modal(this, cx) {
        root = root.child(modal_overlay(modal_card));
    } else if let Some(confirm_card) = render_pricing_confirm(this, cx) {
        root = root.child(modal_overlay(confirm_card));
    }
    root.into_any_element()
}

struct ProductModalEditState {
    expected_amount: i64,
    conflict: Option<Product>,
    category_warning: Option<PreorderFormUsage>,
    pending_stock: Option<PendingStockChange>,
}

fn render_pricing_confirm(this: &mut AppRoot, cx: &mut Context<AppRoot>) -> Option<AnyElement> {
    let confirm = this.inventory.pricing_confirm.clone()?;
    let saving = this.inventory.pricing_saving;
    let error = this.inventory.pricing_error_inline.clone();
    let description = format_confirmation_description(
        confirm.regular_cents,
        confirm.helper_cents,
        &confirm.impact,
    );
    let helper_summary = match confirm.helper_cents {
        Some(cents) => eur(cents),
        None => "Helpers pay the regular price".to_string(),
    };
    let mut card = ticket()
        .w(px(640.))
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
                        .child(bold_text("Reprice shared Onigiri prices?", 24., ink()))
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(ink_2())
                                .child(description),
                        ),
                )
                .child(
                    button("inv-pricing-confirm-x", "×", BtnKind::Ghost, BtnSize::Sm)
                        .disabled(saving)
                        .when(saving, |d| d.opacity(0.45))
                        .on_click(cx.listener(AppRoot::inv_cancel_pricing_confirm)),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .px(px(12.))
                .py(px(10.))
                .bg(paper_2())
                .border_1()
                .border_color(border())
                .rounded(rd(8.))
                .child(label("PLANNED SHARED PRICES"))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(ink())
                        .child(format!("Regular price: {}", eur(confirm.regular_cents))),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(ink())
                        .child(format!("Helper price: {helper_summary}")),
                ),
        );
    if let OnigiriImpactState::Failed(error_detail) = &confirm.impact {
        card = card.child(banner(
            "warning",
            "Pricing impact unavailable",
            Some(&format!(
                "{error_detail} The affected product and active preorder-form counts could not be loaded; this confirmation is required because saving reprices live preorder forms."
            )),
        ));
    }
    if let Some(error) = error {
        card = card.child(banner(
            "error",
            "Could not save shared prices",
            Some(&error),
        ));
    }
    card = card
        .child(
            div()
                .text_size(px(13.))
                .text_color(muted())
                .child("Nothing changes until you save and reprice."),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap(px(8.))
                .child(
                    button(
                        "inv-pricing-confirm-cancel",
                        "Cancel",
                        BtnKind::Ghost,
                        BtnSize::Md,
                    )
                    .disabled(saving)
                    .when(saving, |d| d.opacity(0.45))
                    .on_click(cx.listener(AppRoot::inv_cancel_pricing_confirm)),
                )
                .child(
                    primary_button(
                        "inv-pricing-confirm-save",
                        if saving {
                            "Saving prices…"
                        } else {
                            "Save and reprice"
                        },
                        BtnSize::Md,
                        cx,
                    )
                    .disabled(saving)
                    .when(saving, |d| d.opacity(0.55))
                    .on_click(cx.listener(AppRoot::inv_confirm_pricing)),
                ),
        );
    Some(card.into_any_element())
}

fn render_product_modal(
    this: &mut AppRoot,
    cx: &mut Context<AppRoot>,
    form: ProductFormInputs,
    edit: Option<ProductModalEditState>,
) -> AnyElement {
    let pricing_state = this.inventory.pricing.clone();
    let editing = edit.is_some();
    let expected_amount = edit.as_ref().map(|edit| edit.expected_amount);
    let edit_conflict = edit.as_ref().and_then(|edit| edit.conflict.clone());
    let category_warning = edit.as_ref().and_then(|edit| edit.category_warning.clone());
    let pending_stock = edit.as_ref().and_then(|edit| edit.pending_stock.clone());
    let has_category_warning = category_warning.is_some();
    let is_onigiri = form.category == "onigiri";
    let shared = is_onigiri && pricing_state.pricing().is_some();
    let pricing_blocked = is_onigiri && pricing_state.onigiri_save_block_reason().is_some();
    let pricing_notice = match &pricing_state {
        OnigiriPricingState::Loading => Some(banner(
            "warning",
            "Loading shared Onigiri prices",
            Some("Saving an Onigiri product is disabled until shared pricing finishes loading."),
        )),
        OnigiriPricingState::Failed(error) => Some(banner(
            "error",
            "Shared Onigiri prices could not be loaded",
            Some(&format!(
                "{error} Refresh inventory and try again before saving an Onigiri product."
            )),
        )),
        OnigiriPricingState::Loaded(_) | OnigiriPricingState::NotConfigured => None,
    };
    let saving = form.saving;
    let error = form.error.clone();
    let unconfirmed = form.unconfirmed.clone();
    let create_conflict = form.conflict.clone();
    let has_edit_conflict = edit_conflict.is_some();
    let confirming_stock = pending_stock.is_some();
    let gate = ProductSaveGate {
        saving,
        unconfirmed: unconfirmed.is_some(),
        create_conflict: create_conflict.is_some(),
        edit_conflict: has_edit_conflict,
        pricing_blocked,
    };
    let input_locked = gate.fields_locked();
    let save_disabled = gate.save_disabled();
    let mut card = ticket()
        .w(px(660.))
        .max_h_full()
        .h_auto()
        .overflow_y_scrollbar()
        .p(px(24.))
        .gap(px(14.));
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
                    .child(bold_text(
                        if confirming_stock && has_category_warning {
                            "Confirm stock and category changes"
                        } else if confirming_stock {
                            "Confirm stock change"
                        } else if editing {
                            "Edit product"
                        } else {
                            "Add product"
                        },
                        24.,
                        ink(),
                    ))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(ink_2())
                            .child(if confirming_stock && has_category_warning {
                                "Review the stock and category changes before saving."
                            } else if confirming_stock {
                                "Review the product and stock quantity before saving."
                            } else if editing {
                                "Update product details and stock quantity. If a sale or another operator changes this product while the dialog is open, saving is rejected and you can review the latest values before reapplying."
                            } else {
                                "Create a new product in the shared inventory."
                            }),
                    ),
            )
            .child(
                button("inv-modal-close", "×", BtnKind::Ghost, BtnSize::Sm)
                    .when(saving, |d| d.opacity(0.45))
                    .on_click(cx.listener(AppRoot::inv_close_modal)),
            ),
    );
    if let Some(pending) = pending_stock {
        card = card.child(banner(
            "warning",
            "Review the stock change",
            Some("Saving replaces the recorded stock quantity for this product."),
        ));
        card = card.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .px(px(12.))
                .py(px(10.))
                .bg(yellow_soft())
                .border_1()
                .border_color(border())
                .rounded(rd(8.))
                .child(label("STOCK CHANGE"))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(ink())
                        .child(format!("Product: {}", pending.product_name)),
                )
                .child(div().text_size(px(13.)).text_color(ink()).child(format!(
                    "Stock: {} → {} units",
                    pending.current_amount, pending.new_amount
                ))),
        );
        if let Some(usage) = category_warning.as_ref() {
            let form_list = usage.form_list();
            card = card.child(banner(
                "warning",
                "Category change affects preorder forms",
                Some(&format!(
                    "This product is on preorder forms{form_list}. Existing forms keep it in its current section while pricing follows the new category. Press Confirm stock and category changes to save."
                )),
            ));
        }
        if let Some(error) = error.as_deref() {
            card = card.child(banner(
                "error",
                "Could not save product changes",
                Some(error),
            ));
        }
        card = card.child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap(px(8.))
                .child(
                    button(
                        "inv-stock-cancel",
                        "Back to edit",
                        BtnKind::Default,
                        BtnSize::Md,
                    )
                    .disabled(saving)
                    .when(saving, |d| d.opacity(0.45))
                    .on_click(cx.listener(AppRoot::inv_cancel_stock_change)),
                )
                .child(
                    primary_button(
                        "inv-stock-confirm",
                        if saving {
                            "Saving…"
                        } else if has_category_warning {
                            "Confirm stock and category changes"
                        } else {
                            "Confirm stock change"
                        },
                        BtnSize::Md,
                        cx,
                    )
                    .disabled(saving)
                    .when(saving, |d| d.opacity(0.55))
                    .on_click(cx.listener(AppRoot::inv_confirm_stock_change)),
                ),
        );
        return card.into_any_element();
    }
    if let Some(latest) = edit_conflict {
        card = card.child(banner(
            "warning",
            "This product changed while you were editing",
            Some("Nothing was saved. Review the latest saved values. Load latest values to replace your entries, or Keep my entries to save your form values (including stock) again."),
        ));
        let mut details = vec![
            format!("Name: {}", latest.productname),
            format!(
                "Category: {} · Supplier: {}",
                category_label(&latest.category),
                latest.supplier
            ),
            format!("Stock: {}", stock_label(latest.amount)),
            format!("Regular price: {}", eur(latest.price_cents())),
            format!("Helper price: {}", eur_opt(latest.helper_cents())),
            format!("Supply cost: {}", eur_opt(latest.supply_cents())),
        ];
        if let Some(picture) = latest
            .picture
            .as_deref()
            .filter(|picture| !picture.trim().is_empty())
        {
            details.push(format!("Image URL: {picture}"));
        }
        let mut details_box = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(12.))
            .py(px(10.))
            .bg(yellow_soft())
            .border_1()
            .border_color(border())
            .rounded(rd(8.))
            .child(label("LATEST SAVED VALUES"));
        for detail in details {
            details_box =
                details_box.child(div().text_size(px(12.)).text_color(ink()).child(detail));
        }
        card = card.child(details_box).child(
            div()
                .flex()
                .flex_row()
                .gap(px(8.))
                .child(
                    primary_button(
                        "inv-conflict-load-latest",
                        "Load latest values",
                        BtnSize::Md,
                        cx,
                    )
                    .on_click(cx.listener(AppRoot::inv_edit_load_latest)),
                )
                .child(
                    button(
                        "inv-conflict-keep-entries",
                        "Keep my entries",
                        BtnKind::Default,
                        BtnSize::Md,
                    )
                    .on_click(cx.listener(AppRoot::inv_edit_keep_entries)),
                ),
        );
    }
    if let Some(error) = error {
        card = card.child(banner(
            "error",
            "Could not save product changes",
            Some(&error),
        ));
    }
    if let Some(usage) = category_warning {
        let form_list = usage.form_list();
        card = card.child(banner(
            "warning",
            "Category change affects preorder forms",
            Some(&format!(
                "This product is on preorder forms{form_list}. Existing forms keep it in its current section while pricing follows the new category. Press Confirm category change to save."
            )),
        ));
    }
    if let Some(detail) = unconfirmed {
        card = card.child(banner(
            "warning",
            "Save unconfirmed — the product may or may not have been created",
            Some(&format!(
                "{}Retry save with the same details: if it was already created, it will not be duplicated. Close to refresh Inventory and check before changing details.",
                sentence_prefix(&detail)
            )),
        ));
    }
    if let Some(detail) = create_conflict {
        card = card.child(banner(
            "warning",
            "This create attempt was already saved with different details",
            Some(&detail),
        ));
    }
    card = card.child(field_input_locked("Product name", &form.name, input_locked));
    card = card.child(
        div()
            .flex()
            .flex_row()
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(label("Category"))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(5.))
                            .child(
                                filter_chip(
                                    "modal-cat-other".to_string(),
                                    "Other",
                                    form.category == "other",
                                    cx.listener(|this, _, _, cx| {
                                        this.inv_modal_set_category("other", cx)
                                    }),
                                )
                                .disabled(input_locked),
                            )
                            .child(
                                filter_chip(
                                    "modal-cat-onigiri".to_string(),
                                    "Onigiri",
                                    form.category == "onigiri",
                                    cx.listener(|this, _, _, cx| {
                                        this.inv_modal_set_category("onigiri", cx)
                                    }),
                                )
                                .disabled(input_locked),
                            )
                            .child(
                                filter_chip(
                                    "modal-cat-food".to_string(),
                                    "Food",
                                    form.category == "food",
                                    cx.listener(|this, _, _, cx| {
                                        this.inv_modal_set_category("food", cx)
                                    }),
                                )
                                .disabled(input_locked),
                            )
                            .child(
                                filter_chip(
                                    "modal-cat-snacks".to_string(),
                                    "Snacks",
                                    form.category == "snacks",
                                    cx.listener(|this, _, _, cx| {
                                        this.inv_modal_set_category("snacks", cx)
                                    }),
                                )
                                .disabled(input_locked),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(label("Supplier"))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(5.))
                            .child(
                                filter_chip(
                                    "modal-sup-otaku".to_string(),
                                    "Otaku",
                                    form.supplier == "Otaku",
                                    cx.listener(|this, _, _, cx| {
                                        this.inv_modal_set_supplier("Otaku", cx)
                                    }),
                                )
                                .disabled(input_locked),
                            )
                            .child(
                                filter_chip(
                                    "modal-sup-hdj".to_string(),
                                    "HDJ",
                                    form.supplier == "HDJ",
                                    cx.listener(|this, _, _, cx| {
                                        this.inv_modal_set_supplier("HDJ", cx)
                                    }),
                                )
                                .disabled(input_locked),
                            ),
                    ),
            ),
    );
    if shared {
        card = card.child(banner(
            "info",
            "Onigiri prices are shared",
            Some("This product uses the shared regular and helper prices. Change them in the Shared Onigiri prices card."),
        ));
    } else if is_onigiri && let Some(notice) = pricing_notice {
        card = card.child(notice);
    } else {
        card = card.child(
            div()
                .flex()
                .flex_row()
                .gap(px(10.))
                .child(field_input_locked("Regular price (€)", &form.price, input_locked).flex_1())
                .child(
                    field_input_locked("Helper price (€) — optional", &form.helper, input_locked)
                        .flex_1(),
                ),
        );
    }
    let stock_hint = if has_edit_conflict {
        None
    } else {
        expected_amount.map(|amount| {
            format!(
                "Current saved stock: {amount}. Saving a different quantity asks for confirmation."
            )
        })
    };
    card = card.child(
        div()
            .flex()
            .flex_row()
            .gap(px(10.))
            .child(
                field_input_locked(
                    "Supply cost per item (€) — optional",
                    &form.supply,
                    input_locked,
                )
                .flex_1(),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .flex_1()
                    .child(field_input_locked(
                        "Stock quantity",
                        &form.amount,
                        input_locked,
                    ))
                    .when_some(stock_hint, |column, hint| {
                        column.child(div().text_size(px(12.)).text_color(muted()).child(hint))
                    }),
            ),
    );
    card = card.child(field_input_locked(
        "Image URL — optional, https://",
        &form.picture,
        input_locked,
    ));
    card = card
        .child(
            div()
                .text_size(px(12.))
                .text_color(muted())
                .child("Prices use comma or period with up to two decimals. Stock must be a non-negative whole number."),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap(px(8.))
                .child(
                    button(
                        "inv-modal-cancel",
                        if input_locked { "Close" } else { "Cancel" },
                        BtnKind::Ghost,
                        BtnSize::Md,
                    )
                    .when(saving, |d| d.opacity(0.45))
                    .on_click(cx.listener(AppRoot::inv_close_modal)),
                )
                .child(
                    primary_button(
                        "inv-modal-save",
                        if has_category_warning && !gate.fields_locked() {
                            "Confirm category change"
                        } else {
                            gate.save_label(editing)
                        },
                        BtnSize::Md,
                        cx,
                    )
                    .disabled(save_disabled)
                    .when(save_disabled, |d| d.opacity(0.55))
                    .on_click(cx.listener(AppRoot::inv_save_product)),
                ),
        );
    card.into_any_element()
}

fn render_inventory_modal(this: &mut AppRoot, cx: &mut Context<AppRoot>) -> Option<AnyElement> {
    let modal = this.inventory.modal.as_ref()?;
    match modal {
        InventoryModal::Create(form) => {
            let form = form.clone();
            Some(render_product_modal(this, cx, form, None))
        }
        InventoryModal::Edit {
            form,
            conflict,
            expected_amount,
            category_warning,
            pending_stock,
            ..
        } => {
            let form = form.clone();
            let edit = ProductModalEditState {
                expected_amount: *expected_amount,
                conflict: conflict.as_deref().cloned(),
                category_warning: category_warning.as_deref().cloned(),
                pending_stock: pending_stock.clone(),
            };
            Some(render_product_modal(this, cx, form, Some(edit)))
        }
        InventoryModal::Delete {
            name,
            amount,
            busy,
            error,
            ..
        } => {
            let name = name.clone();
            let amount = *amount;
            let busy = *busy;
            let error = error.clone();
            let mut card = ticket()
                .w(px(520.))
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
                                .child(bold_text("Delete product", 24., ink()))
                                .child(div().text_size(px(14.)).text_color(ink_2()).child(format!(
                                    "This permanently deletes “{name}” and its {amount} {} of stock.",
                                    if amount == 1 { "unit" } else { "units" }
                                ))),
                        )
                        .child(
                            button("del-modal-x", "×", BtnKind::Ghost, BtnSize::Sm)
                                .when(busy, |d| d.opacity(0.45))
                                .on_click(cx.listener(AppRoot::inv_close_modal)),
                        ),
                );
            if let Some(error) = error {
                card = card.child(banner("error", "Could not delete product", Some(&error)));
            }
            card = card
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(muted())
                        .child("Products with sale history or on a preorder form cannot be deleted — the server refuses and nothing is removed."),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            button("del-modal-cancel", "Cancel", BtnKind::Ghost, BtnSize::Md)
                                .when(busy, |d| d.opacity(0.45))
                                .on_click(cx.listener(AppRoot::inv_close_modal)),
                        )
                        .child(
                            danger_button(
                                "del-modal-confirm",
                                if busy { "Deleting…" } else { "Delete product" },
                                BtnSize::Md,
                                cx,
                            )
                            .disabled(busy)
                            .when(busy, |d| d.opacity(0.55))
                            .on_click(cx.listener(AppRoot::inv_confirm_delete)),
                        ),
                );
            Some(card.into_any_element())
        }
        InventoryModal::BulkDelete {
            items, busy, error, ..
        } => {
            let items = items.clone();
            let busy = *busy;
            let error = error.clone();
            let count = items.len();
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
                                .child(bold_text("Delete selected products", 24., ink()))
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .text_color(ink_2())
                                        .child(format!(
                                            "This permanently deletes {count} selected {} and the stock listed below.",
                                            if count == 1 { "product" } else { "products" }
                                        )),
                                ),
                        )
                        .child(
                            button("bulk-modal-x", "×", BtnKind::Ghost, BtnSize::Sm)
                                .when(busy, |d| d.opacity(0.45))
                                .on_click(cx.listener(AppRoot::inv_close_modal)),
                        ),
                );
            let mut list = div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .px(px(12.))
                .py(px(8.))
                .bg(paper())
                .border_1()
                .border_color(border())
                .rounded(rd(8.));
            for (name, amount) in &items {
                list = list.child(div().text_size(px(13.)).text_color(ink()).child(format!(
                    "{name} — {amount} {} in stock",
                    if *amount == 1 { "unit" } else { "units" }
                )));
            }
            card = card.child(list);
            if let Some(error) = error {
                card = card.child(banner("error", "Could not delete products", Some(&error)));
            }
            card = card
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(muted())
                        .child("If any selected product has sale history or is used on a preorder form, the server refuses the whole request and nothing is deleted."),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            button("bulk-modal-cancel", "Cancel", BtnKind::Ghost, BtnSize::Md)
                                .when(busy, |d| d.opacity(0.45))
                                .on_click(cx.listener(AppRoot::inv_close_modal)),
                        )
                        .child(
                            danger_button(
                                "bulk-modal-confirm",
                                if busy { "Deleting…" } else { "Delete selected" },
                                BtnSize::Md,
                                cx,
                            )
                            .disabled(busy)
                            .when(busy, |d| d.opacity(0.55))
                            .on_click(cx.listener(AppRoot::inv_confirm_bulk_delete)),
                        ),
                );
            Some(card.into_any_element())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn product(amount: i64, updated_at: f64) -> Product {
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
            updated_at,
        }
    }

    fn gate(
        saving: bool,
        unconfirmed: bool,
        create_conflict: bool,
        edit_conflict: bool,
        pricing_blocked: bool,
    ) -> ProductSaveGate {
        ProductSaveGate {
            saving,
            unconfirmed,
            create_conflict,
            edit_conflict,
            pricing_blocked,
        }
    }

    #[test]
    fn conflict_resolution_adopts_latest_updated_at_and_expected_amount() {
        let latest = product(7, 1_234.6);
        let mut updated_at = 1_000;
        let mut expected_amount = 5;
        let mut conflict = Some(Box::new(product(5, 1_000.0)));
        let mut pending_stock = Some(PendingStockChange {
            product_name: "Onigiri".to_string(),
            current_amount: 5,
            new_amount: 4,
            args: json!({}),
        });

        resolve_edit_conflict(
            &mut updated_at,
            &mut expected_amount,
            &mut conflict,
            &mut pending_stock,
            &latest,
        );

        assert_eq!(updated_at, 1_235);
        assert_eq!(expected_amount, 7);
        assert!(conflict.is_none());
        assert!(pending_stock.is_none());

        // A stock change after conflict resolution still confirms against the
        // latest saved quantity; matching the latest needs no prompt.
        let resolved_change = stock_change_confirmation("Onigiri", expected_amount, 4, &json!({}))
            .expect("conflict-resolved stock change still confirms");
        assert_eq!(resolved_change.current_amount, 7);
        assert_eq!(resolved_change.new_amount, 4);
        assert!(
            stock_change_confirmation("Onigiri", expected_amount, latest.amount, &json!({}))
                .is_none()
        );
    }

    #[test]
    fn stock_changes_carry_product_quantities_and_payload_into_confirmation() {
        let args = json!({"id": "p1", "amount": 4, "expectedAmount": 5});
        let pending = stock_change_confirmation("Onigiri", 5, 4, &args)
            .expect("changing stock needs confirmation");
        assert_eq!(pending.product_name, "Onigiri");
        assert_eq!(pending.current_amount, 5);
        assert_eq!(pending.new_amount, 4);
        assert_eq!(pending.args, args);
        assert!(stock_change_confirmation("Onigiri", 5, 5, &args).is_none());
    }

    #[test]
    fn unconfirmed_create_keeps_fields_locked_but_allows_retry() {
        let state = gate(false, true, false, false, false);
        assert!(state.fields_locked());
        assert!(!state.save_disabled());
        assert_eq!(state.save_label(false), "Retry save");
    }

    #[test]
    fn create_conflict_and_pricing_block_disable_save() {
        let conflict = gate(false, false, true, false, false);
        assert!(conflict.fields_locked());
        assert!(conflict.save_disabled());
        assert_eq!(conflict.save_label(false), "Close and check inventory");

        let blocked = gate(false, true, false, false, true);
        assert!(blocked.save_disabled());

        let saving = gate(true, true, false, false, false);
        assert!(saving.fields_locked());
        assert!(saving.save_disabled());
        assert_eq!(saving.save_label(false), "Retrying…");

        let saving_edit = gate(true, false, false, false, false);
        assert!(saving_edit.fields_locked());
        assert!(saving_edit.save_disabled());
        assert_eq!(saving_edit.save_label(true), "Saving…");
    }
}
