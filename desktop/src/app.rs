use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, FontWeight, Image, ImageFormat, IntoElement, Render, Subscription, Window,
    div, img, px,
};

use crate::core::config::Config;
use crate::core::convex::ConvexClient;
use crate::core::models::AuthUser;
use crate::core::pricing::{OnigiriImpactState, OnigiriPricingState};
use crate::core::{CoreResult, CreateToken};
use crate::pages::dashboard::DashboardState;
use crate::pages::forms::FormsState;
use crate::pages::inventory::{InventoryModal, InventoryState};
use crate::pages::pos::PosState;
use crate::pages::sales::SalesState;
use crate::ui::theme::*;
use crate::ui::widgets::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Dashboard,
    Inventory,
    Pos,
    Sales,
    Forms,
}

/// Embedded app logo so installed builds never depend on the build directory.
fn app_logo() -> Arc<Image> {
    static LOGO: OnceLock<Arc<Image>> = OnceLock::new();
    LOGO.get_or_init(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../assets/logo-192.png").to_vec(),
        ))
    })
    .clone()
}

impl Page {
    pub fn number(self) -> &'static str {
        match self {
            Page::Dashboard => "01",
            Page::Inventory => "02",
            Page::Pos => "03",
            Page::Sales => "04",
            Page::Forms => "05",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AuthState {
    Checking,
    SignedOut,
    SignedIn,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LoginBusy {
    Dev,
    Google,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    Success,
    Warning,
    Error,
}

impl NoticeKind {
    pub fn class(self) -> &'static str {
        match self {
            NoticeKind::Success => "success",
            NoticeKind::Warning => "warning",
            NoticeKind::Error => "error",
        }
    }
}

pub struct AppRoot {
    pub config: Config,
    pub client: Arc<ConvexClient>,
    pub auth: AuthState,
    pub session_epoch: u64,
    pub user: Option<AuthUser>,
    pub login_busy: Option<LoginBusy>,
    pub login_cancel: Option<Arc<AtomicBool>>,
    pub login_error: Option<String>,
    pub page: Page,
    pub pending_notifications: Vec<(NoticeKind, String)>,
    pub clear_notifications_pending: bool,
    pub dashboard: DashboardState,
    pub inventory: InventoryState,
    pub pos: PosState,
    pub sales: SalesState,
    pub forms: FormsState,
    pub _page_subs: Vec<Subscription>,
    pub _modal_subs: Vec<Subscription>,
    pub _appearance_sub: Subscription,
    pub theme_picker_open: bool,
    pub product_create_token: CreateToken,
    pub form_create_token: CreateToken,
}

impl AppRoot {
    pub fn new(config: Config, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let client = Arc::new(ConvexClient::new(config.clone()).expect("HTTP client"));
        let has_saved_session =
            crate::core::session_store::load_cookie(&config.session_file()).is_some();
        let inventory = InventoryState::new(cx, window);
        let sales = SalesState::new(cx, window);
        let page_subs = vec![
            crate::ui::input::subscribe_input(cx, &inventory.search),
            crate::ui::input::subscribe_input(cx, &inventory.pricing_regular),
            crate::ui::input::subscribe_input(cx, &inventory.pricing_helper),
            crate::ui::input::subscribe_input(cx, &sales.day_input),
        ];
        let appearance_sub = cx.observe_window_appearance(window, |_this, window, cx| {
            crate::ui::theme::sync_system_appearance_for(cx, window.appearance());
            cx.notify();
        });
        let mut root = Self {
            config,
            client,
            auth: if has_saved_session {
                AuthState::Checking
            } else {
                AuthState::SignedOut
            },
            session_epoch: 0,
            user: None,
            login_busy: None,
            login_cancel: None,
            login_error: None,
            page: Page::Dashboard,
            pending_notifications: Vec::new(),
            clear_notifications_pending: false,
            dashboard: DashboardState::default(),
            inventory,
            pos: PosState::new(),
            sales,
            forms: FormsState::default(),
            _page_subs: page_subs,
            _modal_subs: Vec::new(),
            _appearance_sub: appearance_sub,
            theme_picker_open: false,
            product_create_token: CreateToken::default(),
            form_create_token: CreateToken::default(),
        };
        if has_saved_session {
            root.restore_saved_session(cx);
        }
        root.start_poll_loop(cx);
        root
    }

    // ---------- task helpers ----------

    pub fn spawn_task<T: Send + 'static>(
        cx: &mut Context<Self>,
        work: impl FnOnce() -> CoreResult<T> + Send + 'static,
        then: impl FnOnce(&mut Self, CoreResult<T>, &mut Context<Self>) + 'static,
    ) {
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { work() }).await;
            let _ = this.update(cx, |this, cx| {
                then(this, result, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs an async page task only while it still belongs to the signed-in
    /// session that started it. Responses that arrive after sign-out, auth
    /// expiry, or a new sign-in are discarded instead of touching fresh state.
    pub fn spawn_session_task<T: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> CoreResult<T> + Send + 'static,
        then: impl FnOnce(&mut Self, CoreResult<T>, &mut Context<Self>) + 'static,
    ) {
        let epoch = self.session_epoch;
        Self::spawn_task(cx, work, move |this, result, cx| {
            if this.auth != AuthState::SignedIn || this.session_epoch != epoch {
                return;
            }
            then(this, result, cx);
        });
    }

    /// True while any mutation callback is still in flight. Sign-out and page
    /// navigation wait so a late response cannot close or replace another
    /// modal or report into a different screen.
    pub fn has_in_flight_mutation(&self) -> bool {
        self.pos.checking_out
            || self.inventory.pricing_saving
            || self
                .inventory
                .modal
                .as_ref()
                .is_some_and(InventoryModal::is_busy)
            || self.sales.reverting
            || self.forms.builder.as_ref().is_some_and(|b| b.saving)
            || self.forms.pending_remove.as_ref().is_some_and(|p| p.busy)
            || self
                .forms
                .pending_supply_cost
                .as_ref()
                .is_some_and(|p| p.saving)
            || self.forms.action_busy_form.is_some()
    }

    /// True while a dialog holds an unconfirmed create or an unresolved edit
    /// conflict. Closing it must surface the warning and refresh the list.
    pub fn has_unresolved_dialog_state(&self) -> bool {
        self.inventory
            .modal
            .as_ref()
            .is_some_and(InventoryModal::has_unresolved_state)
            || self.forms.builder.as_ref().is_some_and(|b| b.locked())
    }

    fn reset_session_state(&mut self) {
        let sales_seq = self.sales.request_seq.wrapping_add(1);
        let review_seq = self.forms.review_seq.wrapping_add(1);
        self.dashboard = DashboardState::default();
        self.inventory.products.clear();
        self.inventory.pricing = OnigiriPricingState::Loading;
        self.inventory.impact = OnigiriImpactState::Loading;
        self.inventory.loading = false;
        self.inventory.loaded_once = false;
        self.inventory.error = None;
        self.inventory.pricing_open = false;
        self.inventory.pricing_saving = false;
        self.inventory.pricing_refreshing_impact = false;
        self.inventory.pricing_confirm = None;
        self.inventory.pricing_seq = self.inventory.pricing_seq.wrapping_add(1);
        self.inventory.pricing_error_inline = None;
        self.inventory.selected.clear();
        self.inventory.exporting_all = false;
        self.inventory.exporting_filtered = false;
        self.inventory.exporting_selected = false;
        self.inventory.modal = None;
        self.inventory.modal_seq = self.inventory.modal_seq.wrapping_add(1);
        self.pos.reset_for_session();
        self.sales.sales.clear();
        self.sales.loaded_once = false;
        self.sales.loading = false;
        self.sales.error = None;
        self.sales.exporting = false;
        self.sales.pending_revert = None;
        self.sales.reverting = false;
        self.sales.revert_error = None;
        self.sales.request_seq = sales_seq;
        self.forms = FormsState::default();
        self.forms.review_seq = review_seq;
        self._modal_subs.clear();
        self.theme_picker_open = false;
    }

    pub fn on_auth_expired(&mut self, cx: &mut Context<Self>) {
        // Already signed out (for example a second in-flight request failed
        // after logout): do not overwrite the screen with a bogus session error.
        if self.auth != AuthState::SignedIn {
            return;
        }
        self.session_epoch = self.session_epoch.wrapping_add(1);
        self.auth = AuthState::SignedOut;
        self.user = None;
        self.login_busy = None;
        self.login_cancel = None;
        self.login_error = Some("Your session ended. Sign in again.".to_string());
        self.pending_notifications.clear();
        self.clear_notifications_pending = true;
        self.reset_session_state();
        cx.notify();
    }

    pub fn notify(&mut self, message: impl Into<String>, kind: NoticeKind, cx: &mut Context<Self>) {
        self.pending_notifications.push((kind, message.into()));
        cx.notify();
    }

    // ---------- session ----------

    fn restore_saved_session(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        Self::spawn_task(
            cx,
            move || client.restore_session(),
            |this, result, cx| match result {
                Ok(Some(user)) => this.enter_signed_in(user, cx),
                Ok(None) => {
                    this.auth = AuthState::SignedOut;
                    this.user = None;
                    this.login_busy = None;
                    this.login_cancel = None;
                }
                Err(error) => {
                    this.auth = AuthState::SignedOut;
                    this.user = None;
                    this.login_busy = None;
                    this.login_cancel = None;
                    this.login_error = Some(error.message);
                }
            },
        );
    }

    pub fn enter_signed_in(&mut self, user: AuthUser, cx: &mut Context<Self>) {
        self.session_epoch = self.session_epoch.wrapping_add(1);
        self.user = Some(user);
        self.auth = AuthState::SignedIn;
        self.login_busy = None;
        self.login_cancel = None;
        self.login_error = None;
        self.reset_session_state();
        self.page = Page::Dashboard;
        self.reset_session_state();
        self.load_dashboard(cx, false);
    }

    pub fn login_dev(&mut self, _: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.login_busy.is_some() {
            return;
        }
        self.login_busy = Some(LoginBusy::Dev);
        self.login_cancel = None;
        self.login_error = None;
        cx.notify();
        let client = self.client.clone();
        Self::spawn_task(
            cx,
            move || client.dev_sign_in(),
            |this, result, cx| {
                this.login_busy = None;
                this.login_cancel = None;
                match result {
                    Ok(user) => this.enter_signed_in(user, cx),
                    Err(error) => {
                        this.login_error = Some(error.message);
                        this.auth = AuthState::SignedOut;
                    }
                }
            },
        );
    }

    pub fn login_google(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.login_busy.is_some() {
            return;
        }
        self.login_busy = Some(LoginBusy::Google);
        let cancel = Arc::new(AtomicBool::new(false));
        self.login_cancel = Some(cancel.clone());
        self.login_error = None;
        cx.notify();
        let client = self.client.clone();
        Self::spawn_task(
            cx,
            move || client.google_native_login(&cancel),
            |this, result, cx| {
                this.login_busy = None;
                this.login_cancel = None;
                match result {
                    Ok(user) => this.enter_signed_in(user, cx),
                    Err(error) => {
                        this.auth = AuthState::SignedOut;
                        if error.message == "Google sign-in cancelled." {
                            this.login_error = None;
                            this.notify("Google sign-in cancelled.", NoticeKind::Warning, cx);
                        } else {
                            this.login_error = Some(error.message);
                        }
                    }
                }
            },
        );
    }

    pub fn cancel_login(
        &mut self,
        _: &gpui_kit::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(cancel) = &self.login_cancel {
            cancel.store(true, Ordering::Relaxed);
            cx.notify();
        }
    }

    pub fn logout(&mut self, _: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.pos.checking_out {
            self.notify(
                "Wait for the checkout request to finish before signing out.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        if self.has_in_flight_mutation() {
            self.notify(
                "Wait for the current change to finish before signing out.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        if self.has_unresolved_dialog_state() {
            self.notify(
                "Close the open dialog and review the unconfirmed or conflicting save before signing out.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        let cookie = self.client.take_session_and_clear_local();
        let client = self.client.clone();
        Self::spawn_task(
            cx,
            move || {
                client.remote_sign_out(cookie.as_deref());
                Ok(())
            },
            |_, _, _| {},
        );
        self.session_epoch = self.session_epoch.wrapping_add(1);
        self.auth = AuthState::SignedOut;
        self.user = None;
        self.login_busy = None;
        self.login_cancel = None;
        self.login_error = None;
        self.reset_session_state();
        cx.notify();
    }

    // ---------- navigation & polling ----------

    pub fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.auth != AuthState::SignedIn {
            return;
        }
        if self.has_in_flight_mutation() {
            self.notify(
                "Wait for the current change to finish before switching pages.",
                NoticeKind::Warning,
                cx,
            );
            return;
        }
        // Close open dialogs through their normal close paths so an
        // unconfirmed create or unresolved conflict still refreshes the list
        // and shows its warning instead of being silently discarded.
        if self.inventory.modal.is_some() && !self.inv_try_close_modal(cx) {
            return;
        }
        if self.forms.builder.is_some() && !self.forms_try_close_builder(cx) {
            return;
        }
        self.inventory.pricing_confirm = None;
        self.inventory.pricing_refreshing_impact = false;
        self.inventory.pricing_seq = self.inventory.pricing_seq.wrapping_add(1);
        self.pos.confirm_quote = None;
        self.pos.pending_restore = None;
        self.sales.pending_revert = None;
        self.forms.pending_remove = None;
        self.forms.pending_supply_cost = None;
        self._modal_subs.clear();
        self.page = page;
        cx.notify();
        match page {
            Page::Dashboard => self.load_dashboard(cx, false),
            Page::Inventory => self.load_inventory(cx, false),
            Page::Pos => self.load_pos(cx, false),
            Page::Sales => self.load_sales(cx, false),
            Page::Forms => {
                self.load_forms(cx, false);
                if self.forms.selected_form_id.is_some() {
                    self.load_review(cx, false);
                }
            }
        }
    }

    fn start_poll_loop(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(5)).await;
                let alive = this.update(cx, |this, cx| {
                    if this.auth == AuthState::SignedIn && this.login_busy.is_none() {
                        match this.page {
                            Page::Dashboard => this.load_dashboard(cx, true),
                            Page::Inventory => {
                                if this.inventory.modal.is_none()
                                    && this.inventory.pricing_confirm.is_none()
                                    && !this.inventory.pricing_refreshing_impact
                                {
                                    this.load_inventory(cx, true);
                                }
                            }
                            Page::Pos => {
                                if this.pos.confirm_quote.is_none()
                                    && this.pos.pending_restore.is_none()
                                {
                                    this.load_pos(cx, true);
                                }
                            }
                            Page::Sales => {
                                if this.sales.pending_revert.is_none() {
                                    this.load_sales(cx, true);
                                }
                            }
                            Page::Forms => {
                                if this.forms.builder.is_none()
                                    && this.forms.pending_remove.is_none()
                                    && this.forms.pending_supply_cost.is_none()
                                {
                                    this.load_forms(cx, true);
                                }
                            }
                        }
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    // ---------- rendering ----------

    fn render_login(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let busy_dev = self.login_busy == Some(LoginBusy::Dev);
        let busy_google = self.login_busy == Some(LoginBusy::Google);
        let any_busy = self.login_busy.is_some();

        let mut card = ticket().w(px(470.)).p(px(28.)).gap(px(14.)).child(
            div()
                .font_family(mono())
                .text_size(px(12.))
                .text_color(red())
                .child("OPERATOR ACCESS"),
        );
        card = card
            .child(bold_text("Clock in.", 34., ink()))
            .child(
                div()
                    .text_size(px(15.))
                    .text_color(ink_2())
                    .child("Sign in to the same shared ledger used by the other clients. Changes save straight to Convex."),
            );

        if let Some(error) = &self.login_error {
            card = card.child(banner("error", "Sign-in problem", Some(error)));
        }

        let mut google_btn = button(
            "login-google",
            "Continue with Google",
            BtnKind::Ink,
            BtnSize::Lg,
        )
        .w_full()
        .on_click(cx.listener(Self::login_google));
        if any_busy {
            google_btn = google_btn.opacity(0.55);
        }
        card = card.child(google_btn);

        if self.config.dev_login_available() {
            let label = if busy_dev {
                "Signing in as dev operator…".to_string()
            } else {
                format!(
                    "Continue as dev operator ({})",
                    self.config.dev_email().unwrap_or("dev")
                )
            };
            let mut dev_btn = yellow_button("login-dev", label, BtnSize::Lg, cx)
                .w_full()
                .on_click(cx.listener(Self::login_dev));
            if any_busy {
                dev_btn = dev_btn.opacity(0.55);
            }
            card = card.child(dev_btn);
        }

        if busy_google {
            card = card
                .child(banner(
                    "info",
                    "Waiting for your browser…",
                    Some("Finish signing in with Google in the browser window that just opened. This app is listening for the one-time sign-in callback."),
                ))
                .child(
                    button(
                        "login-cancel-google",
                        "Cancel Google sign-in",
                        BtnKind::Ghost,
                        BtnSize::Md,
                    )
                    .w_full()
                    .on_click(cx.listener(Self::cancel_login)),
                );
        }

        card = card
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(muted())
                    .child(format!(
                        "Ledger: {}  ·  Callback: {}",
                        self.config.convex_host(),
                        self.config.google_callback_host()
                    )),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(muted())
                    .child("Google opens your system browser. It needs the Google Cloud OAuth client to authorize the deployment's callback URL and the Convex auth deployment to trust this loopback origin. Dev login is local only."),
            );

        div()
            .size_full()
            .flex()
            .flex_row()
            .gap(px(28.))
            .items_center()
            .justify_center()
            .p(px(32.))
            // Left poster
            .child(
                div()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .w(px(520.))
                    .h(px(560.))
                    .p(px(32.))
                    .bg(red())
                    .border_1()
                    .border_color(border())
                    .rounded(rd(18.))
                    .overflow_hidden()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(14.))
                            .child(
                                div()
                                    .font_family(mono())
                                    .text_size(px(12.))
                                    .text_color(on_primary())
                                    .child("ANITORIA TRIER · EVENT OPS"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(bold_text("OTAKU", 66., on_primary()))
                                    .child(bold_text("DASHBOARD", 60., yellow_soft())),
                            )
                            .child(
                                div()
                                    .max_w(px(330.))
                                    .text_size(px(16.))
                                    .text_color(on_primary())
                                    .child("Stock, counter sales, and preorder prep for event day — one native app on the shared ledger."),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(14.))
                            .child(
                                img(app_logo())
                                    .size(px(110.))
                                    .rounded(rd(20.))
                                    .border_1()
                                    .border_color(border()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .gap(px(8.))
                                    .child(badge("SELL", yellow(), on_warning()))
                                    .child(badge("COUNT", ink(), paper_2()))
                                    .child(badge("PACK", paper_2(), ink()))
                                    .child(badge("REPEAT", blue(), on_info())),
                            ),
                    ),
            )
            .child(card)
            .into_any_element()
    }

    fn render_top_strip(&self) -> AnyElement {
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(26.))
            .px(px(18.))
            .bg(ink())
            .font_family(mono())
            .text_size(px(10.))
            .text_color(paper_2())
            .child("OTAKU DASHBOARD   ·   EVENT OPERATIONS LEDGER   ·   ANITORIA TRIER")
            .child(format!(
                "NATIVE DESKTOP   ·   {}",
                self.config.convex_host().to_uppercase()
            ))
            .into_any_element()
    }

    fn render_header(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let pages = [
            (Page::Dashboard, "Overview"),
            (Page::Pos, "Point of Sale"),
            (Page::Inventory, "Inventory"),
            (Page::Sales, "Sales"),
            (Page::Forms, "Preorders"),
        ];
        let mut nav = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.))
            .ml(px(14.));
        for (page, label) in pages {
            let active = self.page == page;
            let item = div()
                .id(format!("nav-{}", page.number()))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.))
                .h(px(36.))
                .px(px(12.))
                .rounded(rd(999.))
                .border_1()
                .border_color(if active {
                    ink()
                } else {
                    paper_2().opacity(0.0)
                })
                .bg(if active {
                    ink()
                } else {
                    paper_2().opacity(0.0)
                })
                .text_color(if active { paper_2() } else { ink() })
                .font_family(sans())
                .font_weight(BOLD)
                .text_size(px(13.))
                .cursor_pointer()
                .hover(move |style| {
                    if active {
                        style
                    } else {
                        style.bg(yellow_soft())
                    }
                })
                .child(
                    div()
                        .font_family(mono())
                        .text_size(px(10.))
                        .opacity(0.7)
                        .child(page.number()),
                )
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.navigate(page, cx)));
            nav = nav.child(item);
        }

        let user = self.user.clone();
        let initials = user
            .as_ref()
            .map(|u| crate::core::format::initials(&u.display_name()))
            .unwrap_or_else(|| "OP".to_string());
        let name = user
            .as_ref()
            .map(|u| u.display_name())
            .unwrap_or_else(|| "Operator".to_string());

        div()
            .flex()
            .flex_col()
            .w_full()
            .flex_none()
            .child(self.render_top_strip())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .h(px(68.))
                    .px(px(20.))
                    .bg(paper_2())
                    .border_b_1()
                    .border_color(border())
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                img(app_logo())
                                    .size(px(42.))
                                    .rounded(rd(999.))
                                    .border_1()
                                    .border_color(border()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .font_family(sans())
                                            .font_weight(FontWeight::BOLD)
                                            .text_size(px(18.))
                                            .text_color(ink())
                                            .child("OTAKU DASHBOARD"),
                                    )
                                    .child(
                                        div()
                                            .font_family(mono())
                                            .text_size(px(9.))
                                            .text_color(red())
                                            .child("EVENT OPERATIONS LEDGER"),
                                    ),
                            ),
                    )
                    .child(nav)
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.))
                                    .h(px(34.))
                                    .px(px(10.))
                                    .bg(paper())
                                    .border_1()
                                    .border_color(border())
                                    .rounded(rd(999.))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .size(px(24.))
                                            .rounded(rd(999.))
                                            .bg(yellow())
                                            .border_1()
                                            .border_color(border())
                                            .font_family(mono())
                                            .text_size(px(10.))
                                            .text_color(on_warning())
                                            .child(initials),
                                    )
                                    .child(
                                        div()
                                            .font_family(sans())
                                            .font_weight(BOLD)
                                            .text_size(px(13.))
                                            .text_color(ink())
                                            .child(name),
                                    ),
                            )
                            .child(
                                button("theme-picker", "Theme", BtnKind::Ghost, BtnSize::Sm)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.theme_picker_open = true;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                button("logout", "Sign out", BtnKind::Ghost, BtnSize::Sm)
                                    .on_click(cx.listener(Self::logout)),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_theme_picker(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let active_theme = current_theme();
        let active_mode = current_mode();

        let mut card = ticket()
            .w(px(560.))
            .max_h_full()
            .h_auto()
            .overflow_y_scrollbar()
            .p(px(22.))
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(bold_text("Theme", 24., ink()))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(ink_2())
                            .child("Applies to this desktop app. Light and dark follow your system unless you choose otherwise."),
                    ),
            );

        let mut grid = div().flex().flex_row().flex_wrap().gap(px(10.));
        for theme in ThemeId::ALL {
            let selected = theme == active_theme;
            let mut swatches = div().flex().flex_row().gap(px(4.));
            for color in theme.swatches() {
                swatches = swatches.child(
                    div()
                        .size(px(14.))
                        .rounded(rd(999.))
                        .bg(gpui_kit::rgb(color))
                        .border_1()
                        .border_color(border()),
                );
            }
            let card_body = div()
                .id(format!("theme-{}", theme.key()))
                .flex()
                .flex_col()
                .gap(px(6.))
                .w(px(248.))
                .p(px(12.))
                .rounded(rd(10.))
                .bg(paper())
                .border_1()
                .border_color(if selected { red_2() } else { border_muted() })
                .cursor_pointer()
                .hover(move |style| style.bg(paper_3()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    crate::ui::theme::set_theme(cx, theme);
                    this.theme_picker_open = true;
                    cx.notify();
                }))
                .child(swatches)
                .child(
                    div()
                        .font_family(sans())
                        .font_weight(BOLD)
                        .text_size(px(14.))
                        .text_color(ink())
                        .child(theme.label()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(ink_2())
                        .child(theme.description()),
                )
                .when(selected, |d| {
                    d.child(
                        div()
                            .font_family(mono())
                            .text_size(px(9.5))
                            .text_color(red_2())
                            .child("ACTIVE"),
                    )
                });
            grid = grid.child(card_body);
        }
        card = card.child(grid);

        let mut modes = div().flex().flex_row().gap(px(8.));
        for mode in ModePreference::ALL {
            let selected = mode == active_mode;
            modes = modes.child(
                button(
                    format!("theme-mode-{}", mode.key()),
                    mode.label(),
                    if selected {
                        BtnKind::Ink
                    } else {
                        BtnKind::Default
                    },
                    BtnSize::Sm,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    crate::ui::theme::set_mode_preference(cx, mode);
                    this.theme_picker_open = true;
                    cx.notify();
                })),
            );
        }
        card = card
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(label("Appearance"))
                    .child(modes),
            )
            .child(div().flex().justify_end().child(
                button("theme-done", "Done", BtnKind::Default, BtnSize::Sm).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.theme_picker_open = false;
                        cx.notify();
                    },
                )),
            ));

        modal_overlay(card).into_any_element()
    }
}

impl Render for AppRoot {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .font_family(sans())
            .text_color(ink())
            .bg(paper())
            .overflow_hidden();

        match self.auth {
            AuthState::Checking => {
                root = root.child(
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(mono())
                        .text_size(px(14.))
                        .text_color(ink_2())
                        .child("Checking your saved session…"),
                );
            }
            AuthState::SignedOut => {
                root = root.child(self.render_login(cx));
            }
            AuthState::SignedIn => {
                root = root.child(self.render_header(cx));
                let page = match self.page {
                    Page::Dashboard => crate::pages::dashboard::render_dashboard(self, cx),
                    Page::Inventory => crate::pages::inventory::render_inventory(self, cx),
                    Page::Pos => crate::pages::pos::render_pos(self, cx),
                    Page::Sales => crate::pages::sales::render_sales(self, cx),
                    Page::Forms => crate::pages::forms::render_forms(self, cx),
                };
                root = root.child(div().flex_1().min_h(px(0.)).w_full().child(page));
            }
        }

        if self.clear_notifications_pending {
            self.clear_notifications_pending = false;
            cx.defer_in(window, |_, window, cx| {
                window.clear_notifications(cx);
            });
        }

        if !self.pending_notifications.is_empty() {
            let pending = std::mem::take(&mut self.pending_notifications);
            cx.defer_in(window, move |_, window, cx| {
                for (kind, message) in pending {
                    let notification = match kind {
                        NoticeKind::Success => Notification::success(message),
                        NoticeKind::Warning => Notification::warning(message),
                        NoticeKind::Error => Notification::error(message),
                    };
                    window.push_notification(notification, cx);
                }
            });
        }

        if self.theme_picker_open && matches!(self.auth, AuthState::SignedIn) {
            root = root.child(self.render_theme_picker(cx));
        }

        root
    }
}
