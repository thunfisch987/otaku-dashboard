use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::blocking::{Client, Response};
use reqwest::header::{ACCEPT, CONTENT_TYPE, COOKIE, ORIGIN, SET_COOKIE};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use url::Url;
use uuid::Uuid;

use crate::core::cart::{PricedQuote, merge_cart, price_cart};
use crate::core::config::Config;
use crate::core::format::{clean_convex_error, eur};
use crate::core::models::{
    AuthUser, CheckoutLine, CheckoutResult, CreateFormResult, OnigiriImpact, OnigiriPricing,
    Paginated, PreorderForm, PreorderFormUsage, PrepTotal, Product, Sale, Submission,
    TokenResponse,
};
use crate::core::session_store;
use crate::core::{CoreError, CoreResult};

const PRODUCT_PAGE_CAP: usize = 50;
const PRODUCT_WALK_ATTEMPTS: usize = 3;
const SALES_PAGE_CAP: usize = 50;
const FORMS_PAGE_CAP: usize = 100;
const SUBMISSIONS_PAGE_CAP: usize = 100;

#[derive(Default)]
struct SessionState {
    cookie: Option<String>,
    jwt: Option<String>,
    user: Option<AuthUser>,
}

struct Inner {
    config: Config,
    http: Client,
    session: Mutex<SessionState>,
}

#[derive(Clone)]
pub struct ConvexClient {
    inner: Arc<Inner>,
}

/// Walks every product page once, keeping the first document for each `_id`.
/// A duplicate means a concurrent rename/category edit shifted an index cursor
/// between page requests.
fn walk_products_once(
    fetch_page: &mut impl FnMut(Option<&str>) -> CoreResult<Paginated<Product>>,
) -> CoreResult<(Vec<Product>, HashSet<String>, usize, bool)> {
    let mut products = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut cursor: Option<String> = None;
    let mut pages = 0usize;
    let mut duplicate = false;
    let mut complete = false;
    for _ in 0..PRODUCT_PAGE_CAP {
        let page = fetch_page(cursor.as_deref())?;
        pages += 1;
        for product in page.page {
            if seen.insert(product.id.clone()) {
                products.push(product);
            } else {
                duplicate = true;
            }
        }
        if page.is_done {
            complete = true;
            break;
        }
        match page.continue_cursor {
            Some(next) if !next.is_empty() => cursor = Some(next),
            _ => break,
        }
    }
    if !complete {
        return Err(CoreError::unconfirmed(
            "Inventory loading stopped before every product page was read; refusing to use partial stock data.",
        ));
    }
    Ok((products, seen, pages, duplicate))
}

/// Collects a complete, deduplicated product list. A single query response is
/// one consistent Convex snapshot, but a walk over multiple pages can skip an
/// item if its index key changes mid-walk (a skip produces no duplicate to
/// detect), so a multi-page walk is accepted only when a following clean walk
/// returns the same ID set.
fn collect_products(
    mut fetch_page: impl FnMut(Option<&str>) -> CoreResult<Paginated<Product>>,
) -> CoreResult<Vec<Product>> {
    let mut previous_ids: Option<HashSet<String>> = None;
    for _ in 0..PRODUCT_WALK_ATTEMPTS {
        let (products, ids, pages, duplicate) = walk_products_once(&mut fetch_page)?;
        if pages <= 1 {
            return Ok(products);
        }
        if !duplicate && previous_ids.as_ref() == Some(&ids) {
            return Ok(products);
        }
        previous_ids = Some(ids);
    }
    Err(CoreError::unconfirmed(
        "Products changed while loading; refusing to use an inconsistent stock list. Try again.",
    ))
}

impl ConvexClient {
    pub fn new(config: Config) -> Result<Self, String> {
        let http = Client::builder()
            .timeout(Duration::from_secs(25))
            .connect_timeout(Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("otaku-dashboard-native/0.2")
            .build()
            .map_err(|e| format!("Could not build HTTP client: {e}"))?;
        Ok(Self {
            inner: Arc::new(Inner {
                config,
                http,
                session: Mutex::new(SessionState::default()),
            }),
        })
    }

    fn lock_session(&self) -> std::sync::MutexGuard<'_, SessionState> {
        self.inner
            .session
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn clear_local(&self) {
        {
            let mut state = self.lock_session();
            state.cookie = None;
            state.jwt = None;
            state.user = None;
        }
        session_store::clear_cookie(&self.inner.config.session_file());
    }

    // ---------- Better Auth ----------

    fn auth_request(
        &self,
        method: reqwest::Method,
        path_and_query: &str,
        body: Option<&Value>,
        cookie: Option<&str>,
    ) -> CoreResult<Response> {
        let url = format!(
            "{}/api/auth/{}",
            self.inner.config.convex_site_url, path_and_query
        );
        let mut request = self
            .inner
            .http
            .request(method, url)
            .header(ORIGIN, &self.inner.config.auth_origin)
            .header(ACCEPT, "application/json");
        if let Some(cookie) = cookie {
            request = request.header(COOKIE, cookie);
        }
        if let Some(body) = body {
            request = request.header(CONTENT_TYPE, "application/json").json(body);
        }
        request.send().map_err(|e| {
            CoreError::unconfirmed(format!(
                "Could not reach the auth server: {}",
                friendly_reqwest(&e)
            ))
        })
    }

    fn auth_error(status: reqwest::StatusCode, body: &str) -> String {
        if let Ok(parsed) = serde_json::from_str::<Value>(body) {
            if let Some(message) = parsed.get("message").and_then(|v| v.as_str()) {
                return message.to_string();
            }
            if let Some(message) = parsed.get("error").and_then(|v| {
                v.get("message")
                    .and_then(|m| m.as_str())
                    .or_else(|| v.as_str())
            }) {
                return message.to_string();
            }
        }
        let trimmed = body.trim();
        if trimmed.is_empty() {
            format!("Auth request failed ({status})")
        } else {
            trimmed.chars().take(240).collect()
        }
    }

    fn extract_cookies(response: &Response) -> String {
        let mut cookies: BTreeMap<String, String> = BTreeMap::new();
        for value in response.headers().get_all(SET_COOKIE).iter() {
            let Ok(text) = value.to_str() else { continue };
            let mut parts = text.split(';');
            let Some(pair) = parts.next() else { continue };
            let Some((name, value)) = pair.split_once('=') else {
                continue;
            };
            let name = name.trim();
            let value = value.trim();
            let attrs: Vec<String> = parts.map(|a| a.trim().to_ascii_lowercase()).collect();
            let expired = attrs
                .iter()
                .any(|attr| attr == "max-age=0" || attr.starts_with("max-age=-"));
            if expired || value.is_empty() {
                cookies.remove(name);
            } else {
                cookies.insert(name.to_string(), value.to_string());
            }
        }
        cookies
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ")
    }

    fn exchange_token(&self, cookie: &str) -> CoreResult<String> {
        let response = self
            .inner
            .http
            .get(format!(
                "{}/api/auth/convex/token",
                self.inner.config.convex_site_url
            ))
            .header(COOKIE, cookie)
            .header(ORIGIN, &self.inner.config.auth_origin)
            .header(ACCEPT, "application/json")
            .send()
            .map_err(|e| {
                CoreError::unconfirmed(format!(
                    "Could not reach the auth server: {}",
                    friendly_reqwest(&e)
                ))
            })?;
        let status = response.status();
        let text = response.text().unwrap_or_default();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(CoreError::auth("Your session has ended. Sign in again."));
        }
        if !status.is_success() {
            return Err(CoreError::unconfirmed(format!(
                "Convex token exchange failed ({status})."
            )));
        }
        let parsed: TokenResponse = serde_json::from_str(&text).map_err(|_| {
            CoreError::unconfirmed("Auth server returned an unexpected token response.")
        })?;
        if parsed.token.is_empty() {
            return Err(CoreError::auth("Your session has ended. Sign in again."));
        }
        Ok(parsed.token)
    }

    fn ensure_token(&self) -> CoreResult<String> {
        {
            let state = self.lock_session();
            if let Some(jwt) = &state.jwt {
                return Ok(jwt.clone());
            }
        }
        let cookie = self
            .lock_session()
            .cookie
            .clone()
            .ok_or_else(|| CoreError::auth("Sign in to continue."))?;
        match self.exchange_token(&cookie) {
            Ok(jwt) => {
                self.lock_session().jwt = Some(jwt.clone());
                Ok(jwt)
            }
            Err(error) if error.is_auth() => {
                self.clear_local();
                Err(CoreError::auth("Your session has ended. Sign in again."))
            }
            Err(error) => Err(error),
        }
    }

    fn refresh_token(&self) {
        self.lock_session().jwt = None;
    }

    fn complete_login(&self, cookie: String) -> CoreResult<AuthUser> {
        let jwt = self.exchange_token(&cookie)?;
        {
            let mut state = self.lock_session();
            state.cookie = Some(cookie.clone());
            state.jwt = Some(jwt);
            state.user = None;
        }
        let user: AuthUser = match self.query("auth:getCurrentUser", json!({})) {
            Ok(user) => user,
            Err(error) => {
                self.remote_sign_out(Some(&cookie));
                self.clear_local();
                return Err(error);
            }
        };
        if user.banned == Some(true) {
            self.remote_sign_out(Some(&cookie));
            self.clear_local();
            return Err(CoreError::rejected(
                "This account is waiting for operator approval.",
            ));
        }
        if let Err(error) = session_store::save_cookie(&self.inner.config.session_file(), &cookie) {
            eprintln!("Warning: signed in, but the session could not be saved: {error}");
        }
        self.lock_session().user = Some(user.clone());
        Ok(user)
    }

    /// Restores a saved session cookie from the per-user config directory.
    pub fn restore_session(&self) -> CoreResult<Option<AuthUser>> {
        let Some(cookie) = session_store::load_cookie(&self.inner.config.session_file()) else {
            self.lock_session().cookie = None;
            return Ok(None);
        };
        self.lock_session().cookie = Some(cookie.clone());
        match self.exchange_token(&cookie) {
            Ok(jwt) => {
                self.lock_session().jwt = Some(jwt);
            }
            Err(error) if error.is_auth() => {
                self.clear_local();
                return Ok(None);
            }
            Err(error) => {
                self.lock_session().jwt = None;
                return Err(error);
            }
        }
        let user: AuthUser = match self.query("auth:getCurrentUser", json!({})) {
            Ok(user) => user,
            Err(error) if error.is_auth() => {
                self.clear_local();
                return Ok(None);
            }
            Err(error) => {
                self.lock_session().jwt = None;
                return Err(error);
            }
        };
        if user.banned == Some(true) {
            self.remote_sign_out(Some(&cookie));
            self.clear_local();
            return Ok(None);
        }
        self.lock_session().user = Some(user.clone());
        Ok(Some(user))
    }

    /// Signs in with the seeded dev operator credentials from the environment.
    /// Refuses before sending credentials unless the dev-login gate is open.
    pub fn dev_sign_in(&self) -> CoreResult<AuthUser> {
        if !self.inner.config.dev_login_available() {
            return Err(CoreError::rejected(
                "Dev operator login is not available: it requires ENABLE_DEV_TOOLS, dev credentials, and a non-production origin.",
            ));
        }
        let (Some(email), Some(password)) = (
            self.inner.config.dev_auth_email.clone(),
            self.inner.config.dev_auth_password.clone(),
        ) else {
            return Err(CoreError::rejected("Dev operator login is not configured."));
        };
        let body = json!({ "email": email, "password": password });
        let response =
            self.auth_request(reqwest::Method::POST, "sign-in/email", Some(&body), None)?;
        let status = response.status();
        let cookies = Self::extract_cookies(&response);
        let text = response.text().unwrap_or_default();
        if !status.is_success() {
            return Err(CoreError::rejected(format!(
                "Dev sign-in failed: {}",
                Self::auth_error(status, &text)
            )));
        }
        if cookies.is_empty() {
            return Err(CoreError::rejected(
                "Dev sign-in returned no session cookie.",
            ));
        }
        self.complete_login(cookies)
    }

    fn google_start_url(&self, callback_url: &str, error_callback_url: &str) -> CoreResult<String> {
        let body = json!({
            "provider": "google",
            "callbackURL": callback_url,
            "errorCallbackURL": error_callback_url,
        });
        let response =
            self.auth_request(reqwest::Method::POST, "sign-in/social", Some(&body), None)?;
        let status = response.status();
        let text = response.text().unwrap_or_default();
        if !status.is_success() {
            return Err(CoreError::rejected(format!(
                "Google sign-in could not start: {}",
                Self::auth_error(status, &text)
            )));
        }
        let parsed: Value = serde_json::from_str(&text).map_err(|_| {
            CoreError::unconfirmed("Auth server returned an unexpected sign-in response.")
        })?;
        let Some(url) = parsed.get("url").and_then(|v| v.as_str()) else {
            return Err(CoreError::unconfirmed(
                "Auth server did not return a Google sign-in URL.",
            ));
        };
        validate_google_sign_in_url(url)
    }

    fn verify_ott_login(&self, ott: &str) -> CoreResult<AuthUser> {
        let body = json!({ "token": ott });
        let response = self.auth_request(
            reqwest::Method::POST,
            "cross-domain/one-time-token/verify",
            Some(&body),
            None,
        )?;
        let status = response.status();
        let cookies = Self::extract_cookies(&response);
        let text = response.text().unwrap_or_default();
        if !status.is_success() {
            return Err(CoreError::rejected(format!(
                "Google sign-in could not be completed: {}",
                Self::auth_error(status, &text)
            )));
        }
        if cookies.is_empty() {
            return Err(CoreError::unconfirmed(
                "Google sign-in returned no session cookie.",
            ));
        }
        self.complete_login(cookies)
    }

    /// System-browser Google sign-in: opens Google in the default browser and
    /// listens on the configured loopback callback origin for the one-time token.
    /// A random `state` query parameter on the callback URL is verified before
    /// accepting the token or error, preventing unrelated local requests from
    /// completing a sign-in.
    pub fn google_native_login(&self, cancel: &AtomicBool) -> CoreResult<AuthUser> {
        self.google_native_login_with(cancel, open_in_browser)
    }

    fn google_native_login_with(
        &self,
        cancel: &AtomicBool,
        open_browser: impl FnOnce(&str) -> std::io::Result<()>,
    ) -> CoreResult<AuthUser> {
        let callback_url =
            Url::parse(&self.inner.config.native_auth_callback_url).map_err(|e| {
                CoreError::rejected(format!("Native auth callback URL is invalid: {e}"))
            })?;
        let host = match callback_url.host_str() {
            Some(host) => host
                .trim_start_matches('[')
                .trim_end_matches(']')
                .to_ascii_lowercase(),
            None => return Err(CoreError::rejected("Native auth callback URL has no host.")),
        };
        if callback_bind_hosts(&host).is_empty() {
            return Err(CoreError::rejected(
                "Native auth callback URL must use a loopback host (localhost, 127.0.0.1, or [::1]).",
            ));
        }
        if callback_url.scheme() != "http" {
            return Err(CoreError::rejected(
                "Native auth callback URL must use http on a loopback host.",
            ));
        }
        let port = callback_url.port_or_known_default().unwrap_or(80);
        let (listeners, bound_port) =
            bind_callback_listeners(&host, port).map_err(CoreError::rejected)?;
        let mut callback_url = callback_url;
        if bound_port != port {
            callback_url.set_port(Some(bound_port)).map_err(|_| {
                CoreError::rejected("Native auth callback URL has an invalid port.")
            })?;
        }

        let state = Uuid::new_v4().simple().to_string();
        let mut callback_with_state = callback_url.clone();
        callback_with_state
            .query_pairs_mut()
            .append_pair("state", &state);
        let mut error_callback_with_state = callback_url.clone();
        error_callback_with_state
            .query_pairs_mut()
            .append_pair("state", &state);
        let start_url = self.google_start_url(
            callback_with_state.as_str(),
            error_callback_with_state.as_str(),
        )?;
        open_browser(&start_url).map_err(|e| {
            CoreError::unconfirmed(format!("Could not open the system browser ({e})."))
        })?;

        let deadline = Instant::now() + Duration::from_secs(240);
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(CoreError::rejected("Google sign-in cancelled."));
            }
            if Instant::now() >= deadline {
                return Err(CoreError::rejected(
                    "Timed out waiting for Google sign-in in the browser. Try again.",
                ));
            }
            for listener in &listeners {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut buffer = [0u8; 8192];
                        let read = stream.read(&mut buffer).unwrap_or(0);
                        let request = String::from_utf8_lossy(&buffer[..read]);
                        match inspect_callback_request(&request, callback_url.path(), &state) {
                            CallbackRequest::NotFound => {
                                let _ = write_browser_response(&mut stream, 404, "Not found.");
                            }
                            CallbackRequest::BadRequest(message) => {
                                let _ = write_browser_response(&mut stream, 400, message);
                            }
                            CallbackRequest::ProviderError(error) => {
                                let _ = write_browser_response(
                                    &mut stream,
                                    400,
                                    "Sign-in failed. You can close this tab and return to Otaku Dashboard.",
                                );
                                return Err(CoreError::rejected(format!(
                                    "Google sign-in failed: {error}"
                                )));
                            }
                            CallbackRequest::Complete(ott) => {
                                return match self.verify_ott_login(&ott) {
                                    Ok(user) => {
                                        let _ = write_browser_response(
                                            &mut stream,
                                            200,
                                            "Signed in. You can close this tab and return to Otaku Dashboard.",
                                        );
                                        Ok(user)
                                    }
                                    Err(error) => {
                                        let _ = write_browser_response(
                                            &mut stream,
                                            400,
                                            "Sign-in could not be completed. Return to Otaku Dashboard for details.",
                                        );
                                        Err(error)
                                    }
                                };
                            }
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(error) => {
                        return Err(CoreError::unconfirmed(format!(
                            "Local sign-in listener failed: {error}"
                        )));
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    /// Clears the in-memory session and saved cookie immediately, returning the
    /// previous cookie so the caller can send the remote sign-out in the
    /// background.
    pub fn take_session_and_clear_local(&self) -> Option<String> {
        let cookie = self.lock_session().cookie.clone();
        self.clear_local();
        cookie
    }

    /// Best-effort remote sign-out for the given session cookie. Blocking;
    /// intended to run on the background executor.
    pub fn remote_sign_out(&self, cookie: Option<&str>) {
        if let Some(cookie) = cookie {
            let _ = self.auth_request(
                reqwest::Method::POST,
                "sign-out",
                Some(&json!({})),
                Some(cookie),
            );
        }
    }

    // ---------- Convex HTTP API ----------

    pub fn query<T: DeserializeOwned>(&self, path: &str, args: Value) -> CoreResult<T> {
        self.execute("query", path, args)
    }

    pub fn mutate<T: DeserializeOwned>(&self, path: &str, args: Value) -> CoreResult<T> {
        self.execute("mutation", path, args)
    }

    fn execute<T: DeserializeOwned>(&self, kind: &str, path: &str, args: Value) -> CoreResult<T> {
        let mut refreshed = false;
        loop {
            let token = self.ensure_token()?;
            let url = format!("{}/api/{}", self.inner.config.convex_url, kind);
            let response = self
                .inner
                .http
                .post(url)
                .bearer_auth(&token)
                .json(&json!({ "path": path, "args": args, "format": "json" }))
                .send();
            let response = match response {
                Ok(response) => response,
                Err(error) => {
                    return Err(CoreError::unconfirmed(format!(
                        "Could not reach Convex: {}",
                        friendly_reqwest(&error)
                    )));
                }
            };
            let status = response.status();
            let text = response.text().unwrap_or_default();
            let envelope: Value = match serde_json::from_str(&text) {
                Ok(value) => value,
                Err(_) => {
                    return Err(CoreError::unconfirmed(format!(
                        "Convex returned an unexpected response ({status})."
                    )));
                }
            };
            match envelope.get("status").and_then(|v| v.as_str()) {
                Some("success") => {
                    let value = envelope.get("value").cloned().unwrap_or(Value::Null);
                    return serde_json::from_value(value).map_err(|e| {
                        CoreError::unconfirmed(format!("Could not read the server response: {e}"))
                    });
                }
                Some("error") => {
                    let raw = envelope
                        .get("errorMessage")
                        .and_then(|v| v.as_str())
                        .unwrap_or("The server rejected the request.");
                    let message = clean_convex_error(raw);
                    if message.to_ascii_lowercase().contains("not authenticated") {
                        if !refreshed {
                            refreshed = true;
                            self.refresh_token();
                            if self.lock_session().cookie.is_some() {
                                continue;
                            }
                        }
                        self.clear_local();
                        return Err(CoreError::auth("Your session has ended. Sign in again."));
                    }
                    return Err(CoreError::rejected(message));
                }
                _ => {
                    if status == reqwest::StatusCode::UNAUTHORIZED && !refreshed {
                        refreshed = true;
                        self.refresh_token();
                        if self.lock_session().cookie.is_some() {
                            continue;
                        }
                    }
                    if status == reqwest::StatusCode::UNAUTHORIZED {
                        self.clear_local();
                        return Err(CoreError::auth("Your session has ended. Sign in again."));
                    }
                    return Err(CoreError::unconfirmed(format!(
                        "Convex request failed ({status})."
                    )));
                }
            }
        }
    }

    // ---------- Typed fetchers ----------

    pub fn fetch_onigiri_pricing(&self) -> CoreResult<Option<OnigiriPricing>> {
        self.query("products:getOnigiriPricing", json!({}))
    }

    pub fn fetch_pricing_impact(&self, now: i64) -> CoreResult<OnigiriImpact> {
        self.query("products:getOnigiriPricingImpact", json!({ "now": now }))
    }

    pub fn fetch_preorder_usage(&self, product_id: &str) -> CoreResult<PreorderFormUsage> {
        self.query(
            "products:getPreorderFormUsage",
            json!({ "productId": product_id }),
        )
    }

    pub fn fetch_products_by_ids(&self, ids: &[String]) -> CoreResult<Vec<Product>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        if ids.len() > 200 {
            return Err(CoreError::rejected("Too many products requested at once."));
        }
        self.query("products:byIds", json!({ "ids": ids }))
    }

    /// Loads every product page or returns an error; partial inventory is never
    /// presented as the complete stock list.
    pub fn fetch_all_products(&self, for_pos: bool) -> CoreResult<Vec<Product>> {
        let path = if for_pos {
            "products:listForPos"
        } else {
            "products:list"
        };
        collect_products(|cursor| {
            self.query(
                path,
                json!({ "paginationOpts": { "numItems": 200, "cursor": cursor } }),
            )
        })
    }

    pub fn fetch_sales_for_range(&self, start: i64, end: i64) -> CoreResult<Vec<Sale>> {
        let mut sales: Vec<Sale> = Vec::new();
        let mut cursor: Option<String> = None;
        let mut complete = false;
        for _ in 0..SALES_PAGE_CAP {
            let page: Paginated<Sale> = self.query(
                "transactions:listSalesForDay",
                json!({
                    "dayStart": start,
                    "dayEnd": end,
                    "paginationOpts": { "numItems": 100, "cursor": cursor }
                }),
            )?;
            sales.extend(page.page);
            if page.is_done {
                complete = true;
                break;
            }
            match page.continue_cursor {
                Some(next) if !next.is_empty() => cursor = Some(next),
                _ => break,
            }
        }
        if !complete {
            return Err(CoreError::unconfirmed(
                "Sales loading stopped before every record was read; refusing to show partial totals.",
            ));
        }
        Ok(sales)
    }

    pub fn fetch_forms(&self) -> CoreResult<Vec<PreorderForm>> {
        let mut forms: Vec<PreorderForm> = Vec::new();
        let mut cursor: Option<String> = None;
        let mut complete = false;
        for _ in 0..FORMS_PAGE_CAP {
            let page: Paginated<PreorderForm> = self.query(
                "preorders:listForms",
                json!({ "paginationOpts": { "numItems": 20, "cursor": cursor } }),
            )?;
            forms.extend(page.page);
            if page.is_done {
                complete = true;
                break;
            }
            match page.continue_cursor {
                Some(next) if !next.is_empty() => cursor = Some(next),
                _ => break,
            }
        }
        if !complete {
            return Err(CoreError::unconfirmed(
                "Preorder forms loading stopped before every page was read.",
            ));
        }
        Ok(forms)
    }

    pub fn fetch_submissions(&self, form_id: &str) -> CoreResult<Vec<Submission>> {
        let mut submissions: Vec<Submission> = Vec::new();
        let mut cursor: Option<String> = None;
        let mut complete = false;
        for _ in 0..SUBMISSIONS_PAGE_CAP {
            let page: Paginated<Submission> = self.query(
                "preorders:listSubmissions",
                json!({
                    "formId": form_id,
                    "paginationOpts": { "numItems": 25, "cursor": cursor }
                }),
            )?;
            submissions.extend(page.page);
            if page.is_done {
                complete = true;
                break;
            }
            match page.continue_cursor {
                Some(next) if !next.is_empty() => cursor = Some(next),
                _ => break,
            }
        }
        if !complete {
            return Err(CoreError::unconfirmed(
                "Submitted orders loading stopped before every page was read; refusing to show partial preparation data.",
            ));
        }
        Ok(submissions)
    }

    pub fn fetch_prep_totals(&self, form_id: &str) -> CoreResult<Vec<PrepTotal>> {
        self.query("preorders:preparationTotals", json!({ "formId": form_id }))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_form(
        &self,
        create_token: &str,
        name: &str,
        event_date_ms: i64,
        close_at_ms: Option<i64>,
        include_food: bool,
        include_snacks: bool,
        is_active: bool,
        items: &[CreateFormItem],
    ) -> CoreResult<CreateFormResult> {
        let create_token = create_token.trim();
        if create_token.is_empty() {
            return Err(CoreError::rejected(
                "Create request identifier is required.",
            ));
        }
        self.mutate(
            "preorders:createForm",
            json!({
                "createToken": create_token,
                "name": name,
                "eventDate": event_date_ms,
                "closeAt": close_at_ms,
                "includeFood": include_food,
                "includeSnacks": include_snacks,
                "isActive": is_active,
                "items": items.iter().map(|i| json!({ "productId": i.product_id, "section": i.section })).collect::<Vec<_>>(),
            }),
        )
    }

    // ---------- Cart pricing & checkout ----------

    pub fn quote_cart(&self, is_helper: bool, items: &[CheckoutLine]) -> CoreResult<PricedQuote> {
        let merged = merge_cart(items)?;
        let ids: Vec<String> = merged.iter().map(|(id, _)| id.clone()).collect();
        let products = self.fetch_products_by_ids(&ids)?;
        price_cart(&products, &merged, is_helper)
    }

    /// Commits a sale at the confirmed total. The cart is re-priced from fresh
    /// products before the mutation, and `expectedTotal` is also sent so Convex
    /// rejects a concurrent price change atomically before writing anything.
    pub fn checkout_sale(
        &self,
        checkout_id: &str,
        is_helper: bool,
        items: &[CheckoutLine],
        expected_total_cents: Option<i64>,
    ) -> CoreResult<CheckoutResult> {
        let checkout_id = checkout_id.trim();
        if checkout_id.is_empty() || checkout_id.len() > 120 {
            return Err(CoreError::precondition("Checkout identifier is required."));
        }
        let expected_total_cents = match expected_total_cents {
            Some(total) if total >= 0 => total,
            Some(_) => {
                return Err(CoreError::rejected("Expected total must be non-negative."));
            }
            None => return Err(CoreError::rejected("Expected total is required.")),
        };
        let merged = merge_cart(items).map_err(CoreError::into_precondition)?;
        let ids: Vec<String> = merged.iter().map(|(id, _)| id.clone()).collect();
        let products = self
            .fetch_products_by_ids(&ids)
            .map_err(CoreError::into_precondition)?;
        let quote =
            price_cart(&products, &merged, is_helper).map_err(CoreError::into_precondition)?;
        if quote.total_cents != expected_total_cents {
            return Err(CoreError::precondition(format!(
                "Prices changed while you were confirming (confirmed {} but the current total is {}). Nothing was recorded — review the updated cart and confirm again.",
                eur(expected_total_cents),
                eur(quote.total_cents)
            )));
        }
        let payload_items: Vec<Value> = merged
            .iter()
            .map(|(id, quantity)| json!({ "productId": id, "quantity": quantity }))
            .collect();
        self.mutate(
            "transactions:checkout",
            json!({
                "checkoutId": checkout_id,
                "isHelper": is_helper,
                "expectedTotal": expected_total_cents as f64 / 100.0,
                "items": payload_items,
            }),
        )
    }
}

#[derive(Debug, Clone)]
pub struct CreateFormItem {
    pub product_id: String,
    pub section: String,
}

enum CallbackRequest {
    Complete(String),
    ProviderError(String),
    BadRequest(&'static str),
    NotFound,
}

fn callback_bind_hosts(host: &str) -> Vec<&'static str> {
    match host {
        // `localhost` resolves to ::1 first on many Linux/macOS systems, so
        // listen on both loopback families when the URL uses that name.
        "localhost" => vec!["127.0.0.1", "::1"],
        "127.0.0.1" => vec!["127.0.0.1"],
        "::1" => vec!["::1"],
        _ => Vec::new(),
    }
}

fn bind_callback_listeners(host: &str, port: u16) -> Result<(Vec<TcpListener>, u16), String> {
    let bind_hosts = callback_bind_hosts(host);
    if bind_hosts.is_empty() {
        return Err(
            "Native auth callback URL must use a loopback host (localhost, 127.0.0.1, or [::1])."
                .to_string(),
        );
    }
    let mut listeners = Vec::with_capacity(bind_hosts.len());
    let mut bound_port = port;
    for (index, bind_host) in bind_hosts.iter().enumerate() {
        match TcpListener::bind((*bind_host, bound_port)) {
            Ok(listener) => {
                listener.set_nonblocking(true).map_err(|e| {
                    format!(
                        "Could not configure sign-in listener on {} ({e}).",
                        format_bind_endpoint(bind_host, bound_port)
                    )
                })?;
                if bound_port == 0 {
                    bound_port = listener
                        .local_addr()
                        .map_err(|e| {
                            format!(
                                "Could not read the sign-in listener address on {} ({e}).",
                                format_bind_endpoint(bind_host, bound_port)
                            )
                        })?
                        .port();
                }
                listeners.push(listener);
            }
            // A system without IPv6 can still serve `localhost` over IPv4.
            // A port conflict on either family is a real failure, though: the
            // browser might reach whichever process owns that address.
            Err(error)
                if index > 0
                    && !matches!(
                        error.kind(),
                        std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied
                    ) => {}
            Err(error) => {
                return Err(format!(
                    "Could not listen for the Google sign-in callback on {} ({error}). Is another app using that port? Set NATIVE_AUTH_CALLBACK_URL to a free trusted loopback port.",
                    format_bind_endpoint(bind_host, bound_port)
                ));
            }
        }
    }
    Ok((listeners, bound_port))
}

fn format_bind_endpoint(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

fn inspect_callback_request(
    request: &str,
    callback_path: &str,
    expected_state: &str,
) -> CallbackRequest {
    let first_line = request.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    if method != "GET" || !target.starts_with('/') {
        return CallbackRequest::BadRequest("Bad request.");
    }
    let Ok(parsed) = Url::parse(&format!("http://localhost{target}")) else {
        return CallbackRequest::BadRequest("Bad request.");
    };
    if parsed.path() != callback_path {
        return CallbackRequest::NotFound;
    }
    let params: HashMap<String, String> =
        url::form_urlencoded::parse(parsed.query().unwrap_or("").as_bytes())
            .into_owned()
            .collect();
    if params.get("state").map(String::as_str) != Some(expected_state) {
        return CallbackRequest::BadRequest(
            "Invalid sign-in request. Return to Otaku Dashboard and try again.",
        );
    }
    if let Some(error) = params.get("error") {
        return CallbackRequest::ProviderError(error.clone());
    }
    match params.get("ott").filter(|v| !v.is_empty()) {
        Some(ott) => CallbackRequest::Complete(ott.clone()),
        None => CallbackRequest::BadRequest(
            "Missing sign-in token. Return to Otaku Dashboard and try again.",
        ),
    }
}

fn friendly_reqwest(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "request timed out".to_string()
    } else if error.is_connect() {
        "connection failed".to_string()
    } else {
        error.to_string()
    }
}

fn write_browser_response(
    stream: &mut TcpStream,
    status: u16,
    message: &str,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        _ => "Not Found",
    };
    let body = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Otaku Dashboard</title></head><body style=\"font-family:sans-serif;padding:2rem\"><h1>Otaku Dashboard</h1><p>{message}</p></body></html>"
    );
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    stream.flush()
}

fn validate_google_sign_in_url(url: &str) -> CoreResult<String> {
    let parsed = Url::parse(url)
        .map_err(|_| CoreError::rejected("Auth server returned an invalid Google sign-in URL."))?;
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("accounts.google.com")
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err(CoreError::rejected(
            "Auth server returned an invalid Google sign-in URL.",
        ));
    }
    Ok(parsed.to_string())
}

fn open_in_browser(url: &str) -> std::io::Result<()> {
    open::that_detached(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::Config;
    use std::io;
    use std::io::{Read, Write};
    use std::thread::{self, JoinHandle};

    #[test]
    fn callback_routing_verifies_state_and_extracts_ott() {
        let request =
            "GET /native/callback?state=abc123&ott=one-time HTTP/1.1\r\nHost: localhost\r\n\r\n";
        match inspect_callback_request(request, "/native/callback", "abc123") {
            CallbackRequest::Complete(ott) => assert_eq!(ott, "one-time"),
            _ => panic!("valid callback should complete"),
        }

        let wrong_state = "GET /native/callback?state=other&ott=one-time HTTP/1.1\r\n\r\n";
        assert!(matches!(
            inspect_callback_request(wrong_state, "/native/callback", "abc123"),
            CallbackRequest::BadRequest(_)
        ));

        let provider_error =
            "GET /native/callback?state=abc123&error=access_denied HTTP/1.1\r\n\r\n";
        match inspect_callback_request(provider_error, "/native/callback", "abc123") {
            CallbackRequest::ProviderError(error) => assert_eq!(error, "access_denied"),
            _ => panic!("provider error should be reported"),
        }

        let missing_token = "GET /native/callback?state=abc123 HTTP/1.1\r\n\r\n";
        assert!(matches!(
            inspect_callback_request(missing_token, "/native/callback", "abc123"),
            CallbackRequest::BadRequest(_)
        ));

        let wrong_path = "GET /other?state=abc123&ott=one-time HTTP/1.1\r\n\r\n";
        assert!(matches!(
            inspect_callback_request(wrong_path, "/native/callback", "abc123"),
            CallbackRequest::NotFound
        ));

        let post = "POST /native/callback?state=abc123&ott=one-time HTTP/1.1\r\n\r\n";
        assert!(matches!(
            inspect_callback_request(post, "/native/callback", "abc123"),
            CallbackRequest::BadRequest(_)
        ));
    }

    #[test]
    fn google_sign_in_url_requires_https_google_host() {
        let valid = "https://accounts.google.com/o/oauth2/v2/auth?client_id=abc&scope=openid%20email&redirect_uri=http%3A%2F%2F127.0.0.1%3A3000%2Fnative%2Fcallback%3Fstate%3Dabc&response_type=code&state=xyz";
        let accepted = validate_google_sign_in_url(valid).expect("valid Google URL");
        assert_eq!(accepted, valid);
        assert!(
            accepted.contains("&scope=openid%20email&"),
            "query separators must stay intact: {accepted}"
        );

        for rejected in [
            "http://accounts.google.com/o/oauth2/v2/auth?test=1",
            "https://evil.example/o/oauth2/v2/auth?test=1",
            "https://accounts.google.com.evil.example/o/oauth2/v2/auth",
            "https://accounts.google.com@evil.example/o/oauth2/v2/auth",
            "https://user:pass@accounts.google.com/o/oauth2/v2/auth",
            "https://accounts.google.com:8443/o/oauth2/v2/auth",
            "https://localhost:3000/native/callback",
            "javascript:alert(1)",
            "not a url",
        ] {
            assert!(
                validate_google_sign_in_url(rejected).is_err(),
                "should reject {rejected:?}"
            );
        }

        assert_eq!(
            validate_google_sign_in_url("https://accounts.google.com:443/o/oauth2/v2/auth")
                .expect("default HTTPS port"),
            "https://accounts.google.com/o/oauth2/v2/auth"
        );
    }

    #[test]
    fn callback_listeners_bind_loopback_and_reject_busy_ports() {
        use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

        let (listeners, port) =
            bind_callback_listeners("localhost", 0).expect("bind localhost listeners");
        let addrs: Vec<_> = listeners
            .iter()
            .map(|listener| listener.local_addr().expect("listener addr"))
            .collect();
        assert!(
            addrs
                .iter()
                .any(|addr| addr.ip() == IpAddr::V4(Ipv4Addr::LOCALHOST) && addr.port() == port),
            "expected IPv4 loopback listener on port {port}: {addrs:?}"
        );
        let ipv6_supported = TcpListener::bind(("::1", 0)).is_ok();
        if ipv6_supported {
            assert!(
                addrs.iter().any(|addr| {
                    addr.ip() == IpAddr::V6(Ipv6Addr::LOCALHOST) && addr.port() == port
                }),
                "expected IPv6 loopback listener on port {port}: {addrs:?}"
            );
        } else {
            assert_eq!(addrs.len(), 1);
        }
        drop(listeners);

        let busy_v4 = TcpListener::bind("127.0.0.1:0").expect("busy v4 listener");
        let busy_v4_port = busy_v4.local_addr().expect("busy v4 addr").port();
        let error = match bind_callback_listeners("localhost", busy_v4_port) {
            Ok(_) => panic!("busy IPv4 port should fail"),
            Err(error) => error,
        };
        assert!(
            error.contains(&format!("127.0.0.1:{busy_v4_port}")),
            "{error}"
        );
        drop(busy_v4);

        if ipv6_supported {
            let busy_v6 = TcpListener::bind(("::1", 0)).expect("busy v6 listener");
            let busy_v6_port = busy_v6.local_addr().expect("busy v6 addr").port();
            // Only assert the bracketed IPv6 error when the IPv4 port is free,
            // so the IPv4 bind succeeds and the IPv6 conflict is what fails.
            if let Ok(probe_v4) = TcpListener::bind(("127.0.0.1", busy_v6_port)) {
                drop(probe_v4);
                let error = match bind_callback_listeners("localhost", busy_v6_port) {
                    Ok(_) => panic!("busy IPv6 port should fail"),
                    Err(error) => error,
                };
                assert!(error.contains(&format!("[::1]:{busy_v6_port}")), "{error}");
            }
            drop(busy_v6);
        }
    }

    #[test]
    fn checkout_sale_sends_confirmed_total_to_convex_mutation() {
        let mock = TcpListener::bind("127.0.0.1:0").expect("mock listener");
        mock.set_nonblocking(true).expect("mock nonblocking");
        let mock_url = format!("http://{}", mock.local_addr().expect("mock addr"));
        let captured_checkout: Arc<Mutex<Option<Value>>> = Arc::new(Mutex::new(None));
        let captured_for_server = captured_checkout.clone();

        let server = thread::spawn(move || -> Result<(), String> {
            let deadline = Instant::now() + Duration::from_secs(10);
            for index in 0..5 {
                let stream = loop {
                    if Instant::now() >= deadline {
                        return Err(format!("mock timed out after {index} requests"));
                    }
                    match mock.accept() {
                        Ok((stream, _)) => break stream,
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => return Err(format!("mock accept failed: {error}")),
                    }
                };
                let mut stream = stream;
                let request = read_test_request(&mut stream)?;
                match index {
                    0 => {
                        if request.method != "POST" || request.path != "/api/auth/sign-in/email" {
                            return Err(format!("unexpected sign-in request: {request:?}"));
                        }
                        write_test_response(
                            &mut stream,
                            200,
                            &[(
                                "Set-Cookie",
                                "better-auth.session_token=test-session; Path=/; HttpOnly; SameSite=Lax",
                            )],
                            "{}",
                        )?;
                    }
                    1 => {
                        if request.method != "GET" || request.path != "/api/auth/convex/token" {
                            return Err(format!("unexpected token request: {request:?}"));
                        }
                        write_test_response(&mut stream, 200, &[], r#"{"token":"test-jwt"}"#)?;
                    }
                    2 => {
                        if request.method != "POST" || request.path != "/api/query" {
                            return Err(format!("unexpected user request: {request:?}"));
                        }
                        let body: Value = serde_json::from_str(&request.body)
                            .map_err(|e| format!("bad user body: {e}"))?;
                        if body.get("path").and_then(Value::as_str) != Some("auth:getCurrentUser") {
                            return Err("unexpected user path".to_string());
                        }
                        write_test_response(
                            &mut stream,
                            200,
                            &[],
                            r#"{"status":"success","value":{"name":"Operator","email":"op@example.test","banned":false}}"#,
                        )?;
                    }
                    3 => {
                        if request.method != "POST" || request.path != "/api/query" {
                            return Err(format!("unexpected product request: {request:?}"));
                        }
                        let body: Value = serde_json::from_str(&request.body)
                            .map_err(|e| format!("bad product body: {e}"))?;
                        if body.get("path").and_then(Value::as_str) != Some("products:byIds") {
                            return Err("unexpected product path".to_string());
                        }
                        write_test_response(
                            &mut stream,
                            200,
                            &[],
                            r#"{"status":"success","value":[{"_id":"p1","productname":"Yakisoba","price":2.5,"category":"food","supplier":"Otaku","amount":5,"updatedAt":0}]}"#,
                        )?;
                    }
                    4 => {
                        if request.method != "POST" || request.path != "/api/mutation" {
                            return Err(format!("unexpected checkout request: {request:?}"));
                        }
                        let body: Value = serde_json::from_str(&request.body)
                            .map_err(|e| format!("bad checkout body: {e}"))?;
                        *captured_for_server.lock().expect("capture lock") = Some(body);
                        write_test_response(
                            &mut stream,
                            200,
                            &[],
                            r#"{"status":"error","errorMessage":"Prices changed while you were confirming checkout"}"#,
                        )?;
                    }
                    _ => unreachable!(),
                }
            }
            Ok(())
        });

        let config_dir = TempDirGuard::new();
        let config = Config {
            convex_url: mock_url.clone(),
            convex_site_url: mock_url.clone(),
            auth_origin: "http://localhost:3001".to_string(),
            native_auth_callback_url: "http://127.0.0.1:0/native/callback".to_string(),
            preorder_public_url: mock_url,
            dev_tools_enabled: true,
            dev_auth_email: Some("op@example.test".to_string()),
            dev_auth_password: Some("secret".to_string()),
            config_dir: config_dir.path().to_path_buf(),
        };
        let client = ConvexClient::new(config).expect("client");
        client.dev_sign_in().expect("dev sign-in");
        let items = [CheckoutLine {
            product_id: "p1".to_string(),
            quantity: 2,
        }];
        let error = client
            .checkout_sale("checkout-1", false, &items, Some(500))
            .expect_err("server rejection");
        assert!(error.is_rejected(), "{error:?}");
        assert!(
            error
                .message
                .contains("Prices changed while you were confirming checkout"),
            "{}",
            error.message
        );
        server
            .join()
            .expect("mock thread panicked")
            .expect("mock server failed");
        let body = captured_checkout
            .lock()
            .expect("capture lock")
            .take()
            .expect("checkout body missing");
        assert_eq!(body["path"], "transactions:checkout");
        assert_eq!(body["args"]["checkoutId"], "checkout-1");
        assert_eq!(body["args"]["isHelper"], false);
        assert_eq!(body["args"]["expectedTotal"], json!(5.0));
        assert_eq!(
            body["args"]["items"],
            json!([{ "productId": "p1", "quantity": 2 }])
        );
    }

    #[test]
    fn google_native_login_completes_valid_ott_flow() {
        let mock = TcpListener::bind("127.0.0.1:0").expect("mock listener");
        mock.set_nonblocking(true).expect("mock nonblocking");
        let mock_url = format!("http://{}", mock.local_addr().expect("mock addr"));
        let captured_callback: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let captured_for_server = captured_callback.clone();

        let server = thread::spawn(move || -> Result<(), String> {
            let deadline = Instant::now() + Duration::from_secs(10);
            for index in 0..4 {
                let stream = loop {
                    if Instant::now() >= deadline {
                        return Err(format!("mock timed out after {index} requests"));
                    }
                    match mock.accept() {
                        Ok((stream, _)) => break stream,
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => return Err(format!("mock accept failed: {error}")),
                    }
                };
                let mut stream = stream;
                let request = read_test_request(&mut stream)?;
                match index {
                    0 => {
                        if request.method != "POST" || request.path != "/api/auth/sign-in/social" {
                            return Err(format!("unexpected sign-in request: {request:?}"));
                        }
                        if request.headers.get("origin").map(String::as_str)
                            != Some("http://localhost:3001")
                        {
                            return Err("sign-in request used the wrong Origin header".to_string());
                        }
                        let body: Value = serde_json::from_str(&request.body)
                            .map_err(|e| format!("bad sign-in body: {e}"))?;
                        let callback = body
                            .get("callbackURL")
                            .and_then(Value::as_str)
                            .ok_or("missing callbackURL")?
                            .to_string();
                        let error_callback = body
                            .get("errorCallbackURL")
                            .and_then(Value::as_str)
                            .ok_or("missing errorCallbackURL")?;
                        let callback_port = Url::parse(&callback)
                            .ok()
                            .and_then(|url| url.port())
                            .unwrap_or(0);
                        if callback != error_callback
                            || !callback.contains("http://127.0.0.1:")
                            || !callback.contains("/native/callback?state=")
                            || callback_port == 0
                        {
                            return Err(format!("unexpected callbackURL: {callback}"));
                        }
                        *captured_for_server.lock().expect("capture lock") = Some(callback);
                        write_test_response(
                            &mut stream,
                            200,
                            &[],
                            r#"{"url":"https://accounts.google.com/o/oauth2/v2/auth?test=1"}"#,
                        )?;
                    }
                    1 => {
                        if request.method != "POST"
                            || request.path != "/api/auth/cross-domain/one-time-token/verify"
                        {
                            return Err(format!("unexpected verify request: {request:?}"));
                        }
                        let body: Value = serde_json::from_str(&request.body)
                            .map_err(|e| format!("bad verify body: {e}"))?;
                        if body.get("token").and_then(Value::as_str) != Some("test-ott") {
                            return Err("verify request did not carry the OTT".to_string());
                        }
                        write_test_response(
                            &mut stream,
                            200,
                            &[(
                                "Set-Cookie",
                                "better-auth.session_token=test-session; Path=/; HttpOnly; SameSite=Lax",
                            )],
                            "{}",
                        )?;
                    }
                    2 => {
                        if request.method != "GET" || request.path != "/api/auth/convex/token" {
                            return Err(format!("unexpected token request: {request:?}"));
                        }
                        if request.headers.get("cookie").map(String::as_str)
                            != Some("better-auth.session_token=test-session")
                        {
                            return Err(
                                "token request did not carry the session cookie".to_string()
                            );
                        }
                        write_test_response(&mut stream, 200, &[], r#"{"token":"test-jwt"}"#)?;
                    }
                    3 => {
                        if request.method != "POST" || request.path != "/api/query" {
                            return Err(format!("unexpected query request: {request:?}"));
                        }
                        if request.headers.get("authorization").map(String::as_str)
                            != Some("Bearer test-jwt")
                        {
                            return Err("query request did not carry the JWT".to_string());
                        }
                        let body: Value = serde_json::from_str(&request.body)
                            .map_err(|e| format!("bad query body: {e}"))?;
                        if body.get("path").and_then(Value::as_str) != Some("auth:getCurrentUser") {
                            return Err("unexpected query path".to_string());
                        }
                        write_test_response(
                            &mut stream,
                            200,
                            &[],
                            r#"{"status":"success","value":{"name":"Google Tester","email":"tester@example.test","banned":false}}"#,
                        )?;
                    }
                    _ => unreachable!(),
                }
            }
            Ok(())
        });

        let config_dir = TempDirGuard::new();
        let config = Config {
            convex_url: mock_url.clone(),
            convex_site_url: mock_url.clone(),
            auth_origin: "http://localhost:3001".to_string(),
            native_auth_callback_url: "http://127.0.0.1:0/native/callback".to_string(),
            preorder_public_url: mock_url,
            dev_tools_enabled: false,
            dev_auth_email: None,
            dev_auth_password: None,
            config_dir: config_dir.path().to_path_buf(),
        };

        let callback_result: Arc<Mutex<Option<(String, String)>>> = Arc::new(Mutex::new(None));
        let callback_thread: Arc<Mutex<Option<JoinHandle<()>>>> = Arc::new(Mutex::new(None));
        let captured_for_opener = captured_callback.clone();
        let callback_result_for_opener = callback_result.clone();
        let callback_thread_for_opener = callback_thread.clone();
        let opener = move |start_url: &str| -> io::Result<()> {
            if !start_url.starts_with("https://accounts.google.com/") {
                return Err(io::Error::other("unexpected Google start URL"));
            }
            let callback = captured_for_opener
                .lock()
                .expect("capture lock")
                .clone()
                .ok_or_else(|| io::Error::other("callback URL was not captured"))?;
            let handle = thread::spawn(move || {
                let parsed = Url::parse(&callback).expect("callback URL");
                let port = parsed.port().expect("callback port");
                let path_only = parsed.path();
                let state_query = parsed.query().unwrap_or("");
                let wrong =
                    send_callback_request(port, &format!("{path_only}?state=wrong&ott=test-ott"))
                        .expect("wrong-state callback");
                let valid =
                    send_callback_request(port, &format!("{path_only}?{state_query}&ott=test-ott"))
                        .expect("valid callback");
                *callback_result_for_opener.lock().expect("result lock") = Some((wrong, valid));
            });
            *callback_thread_for_opener.lock().expect("thread lock") = Some(handle);
            Ok(())
        };

        let client = ConvexClient::new(config.clone()).expect("client");
        let cancel = AtomicBool::new(false);
        let user = client
            .google_native_login_with(&cancel, opener)
            .expect("Google native login");
        assert_eq!(user.display_name(), "Google Tester");
        server
            .join()
            .expect("mock thread panicked")
            .expect("mock server failed");
        callback_thread
            .lock()
            .expect("thread lock")
            .take()
            .expect("callback thread missing")
            .join()
            .expect("callback thread panicked");
        let (wrong, valid) = callback_result
            .lock()
            .expect("result lock")
            .take()
            .expect("callback result missing");
        assert!(wrong.contains("400 Bad Request"), "{wrong}");
        assert!(wrong.contains("Invalid sign-in request"), "{wrong}");
        assert!(valid.contains("200 OK"), "{valid}");
        assert!(valid.contains("Signed in"), "{valid}");
        assert_eq!(
            crate::core::session_store::load_cookie(&config.session_file()).as_deref(),
            Some("better-auth.session_token=test-session")
        );
    }

    #[test]
    fn dev_sign_in_refuses_when_gate_is_closed() {
        let dir = TempDirGuard::new();
        let cases = [
            (
                "dev tools disabled",
                false,
                Some("dev@example.test"),
                Some("secret"),
                "http://localhost:3001",
            ),
            (
                "missing email",
                true,
                None,
                Some("secret"),
                "http://localhost:3001",
            ),
            (
                "missing password",
                true,
                Some("dev@example.test"),
                None,
                "http://localhost:3001",
            ),
            (
                "production origin",
                true,
                Some("dev@example.test"),
                Some("secret"),
                "https://www.lilbitgay.de",
            ),
        ];
        for (label, dev_tools_enabled, email, password, auth_origin) in cases {
            let config = Config {
                convex_url: "http://127.0.0.1:1".to_string(),
                convex_site_url: "http://127.0.0.1:1".to_string(),
                auth_origin: auth_origin.to_string(),
                native_auth_callback_url: "http://127.0.0.1:0/native/callback".to_string(),
                preorder_public_url: "http://localhost:3001".to_string(),
                dev_tools_enabled,
                dev_auth_email: email.map(str::to_string),
                dev_auth_password: password.map(str::to_string),
                config_dir: dir.path().to_path_buf(),
            };
            assert!(!config.dev_login_available(), "{label}");
            let client = ConvexClient::new(config).expect("client");
            let error = client.dev_sign_in().expect_err(label);
            assert!(error.is_rejected(), "{label}: {error:?}");
            assert!(
                error
                    .message
                    .contains("Dev operator login is not available"),
                "{label}: {error}"
            );
        }
    }

    #[test]
    fn dev_sign_in_runs_when_gate_is_open() {
        let mock = TcpListener::bind("127.0.0.1:0").expect("mock listener");
        mock.set_nonblocking(true).expect("mock nonblocking");
        let mock_url = format!("http://{}", mock.local_addr().expect("mock addr"));

        let server = thread::spawn(move || -> Result<(), String> {
            let deadline = Instant::now() + Duration::from_secs(10);
            for index in 0..3 {
                let stream = loop {
                    if Instant::now() >= deadline {
                        return Err(format!("mock timed out after {index} requests"));
                    }
                    match mock.accept() {
                        Ok((stream, _)) => break stream,
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => return Err(format!("mock accept failed: {error}")),
                    }
                };
                let mut stream = stream;
                let request = read_test_request(&mut stream)?;
                match index {
                    0 => {
                        if request.method != "POST" || request.path != "/api/auth/sign-in/email" {
                            return Err(format!("unexpected sign-in request: {request:?}"));
                        }
                        let body: Value = serde_json::from_str(&request.body)
                            .map_err(|e| format!("bad sign-in body: {e}"))?;
                        if body.get("email").and_then(Value::as_str) != Some("dev@example.test")
                            || body.get("password").and_then(Value::as_str) != Some("secret")
                        {
                            return Err("sign-in request did not carry the dev credentials".into());
                        }
                        write_test_response(
                            &mut stream,
                            200,
                            &[(
                                "Set-Cookie",
                                "better-auth.session_token=dev-session; Path=/; HttpOnly; SameSite=Lax",
                            )],
                            "{}",
                        )?;
                    }
                    1 => {
                        if request.method != "GET" || request.path != "/api/auth/convex/token" {
                            return Err(format!("unexpected token request: {request:?}"));
                        }
                        if request.headers.get("cookie").map(String::as_str)
                            != Some("better-auth.session_token=dev-session")
                        {
                            return Err(
                                "token request did not carry the session cookie".to_string()
                            );
                        }
                        write_test_response(&mut stream, 200, &[], r#"{"token":"dev-jwt"}"#)?;
                    }
                    2 => {
                        if request.method != "POST" || request.path != "/api/query" {
                            return Err(format!("unexpected query request: {request:?}"));
                        }
                        if request.headers.get("authorization").map(String::as_str)
                            != Some("Bearer dev-jwt")
                        {
                            return Err("query request did not carry the JWT".to_string());
                        }
                        write_test_response(
                            &mut stream,
                            200,
                            &[],
                            r#"{"status":"success","value":{"name":"Dev Operator","email":"dev@example.test","banned":false}}"#,
                        )?;
                    }
                    _ => unreachable!(),
                }
            }
            Ok(())
        });

        let dir = TempDirGuard::new();
        let config = Config {
            convex_url: mock_url.clone(),
            convex_site_url: mock_url,
            auth_origin: "http://localhost:3001".to_string(),
            native_auth_callback_url: "http://127.0.0.1:0/native/callback".to_string(),
            preorder_public_url: "http://localhost:3001".to_string(),
            dev_tools_enabled: true,
            dev_auth_email: Some("dev@example.test".to_string()),
            dev_auth_password: Some("secret".to_string()),
            config_dir: dir.path().to_path_buf(),
        };
        assert!(config.dev_login_available());
        let client = ConvexClient::new(config.clone()).expect("client");
        let sign_in = client.dev_sign_in();
        server
            .join()
            .expect("mock thread panicked")
            .expect("mock server failed");
        let user = sign_in.expect("dev sign-in");
        assert_eq!(user.display_name(), "Dev Operator");
        assert_eq!(user.email, "dev@example.test");
        assert_eq!(
            crate::core::session_store::load_cookie(&config.session_file()).as_deref(),
            Some("better-auth.session_token=dev-session")
        );
    }

    struct TempDirGuard(std::path::PathBuf);

    impl TempDirGuard {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!("otaku-google-test-{}", Uuid::new_v4())))
        }

        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[derive(Debug)]
    struct TestRequest {
        method: String,
        path: String,
        headers: HashMap<String, String>,
        body: String,
    }

    fn read_test_request(stream: &mut TcpStream) -> Result<TestRequest, String> {
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| format!("set timeout: {e}"))?;
        let mut data = Vec::new();
        let mut buffer = [0u8; 2048];
        loop {
            let read = stream
                .read(&mut buffer)
                .map_err(|e| format!("read request: {e}"))?;
            if read == 0 {
                return Err("connection closed before headers".to_string());
            }
            data.extend_from_slice(&buffer[..read]);
            let Some(header_end) = data
                .windows(4)
                .position(|window| window == b"\r\n\r\n".as_slice())
            else {
                continue;
            };
            let head = String::from_utf8_lossy(&data[..header_end]).to_string();
            let mut lines = head.lines();
            let first_line = lines.next().unwrap_or("");
            let mut first_parts = first_line.split_whitespace();
            let method = first_parts.next().unwrap_or("").to_string();
            let path = first_parts.next().unwrap_or("").to_string();
            let mut headers = HashMap::new();
            for line in lines {
                if let Some((name, value)) = line.split_once(':') {
                    headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
                }
            }
            let content_length = headers
                .get("content-length")
                .and_then(|value| value.parse::<usize>().ok())
                .unwrap_or(0);
            let body_start = header_end + 4;
            while data.len() < body_start + content_length {
                let read = stream
                    .read(&mut buffer)
                    .map_err(|e| format!("read body: {e}"))?;
                if read == 0 {
                    break;
                }
                data.extend_from_slice(&buffer[..read]);
            }
            let body_end = (body_start + content_length).min(data.len());
            let body = String::from_utf8_lossy(&data[body_start..body_end]).to_string();
            return Ok(TestRequest {
                method,
                path,
                headers,
                body,
            });
        }
    }

    fn write_test_response(
        stream: &mut TcpStream,
        status: u16,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Result<(), String> {
        let reason = match status {
            200 => "OK",
            400 => "Bad Request",
            _ => "Error",
        };
        let mut response = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
            body.len()
        );
        for (name, value) in headers {
            response.push_str(&format!("{name}: {value}\r\n"));
        }
        response.push_str("\r\n");
        response.push_str(body);
        stream
            .write_all(response.as_bytes())
            .map_err(|e| format!("write response: {e}"))
    }

    fn send_callback_request(port: u16, target: &str) -> io::Result<String> {
        let mut stream = TcpStream::connect(("127.0.0.1", port))?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        let request =
            format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes())?;
        let mut response = String::new();
        stream.read_to_string(&mut response)?;
        Ok(response)
    }

    fn test_product(id: &str) -> Product {
        Product {
            id: id.to_string(),
            productname: id.to_string(),
            picture: None,
            price: 1.0,
            helper_price: None,
            supply_cost: None,
            category: "food".to_string(),
            supplier: "Otaku".to_string(),
            amount: 1,
            updated_at: 0.0,
        }
    }

    fn test_page(ids: &[&str], is_done: bool, continue_cursor: Option<&str>) -> Paginated<Product> {
        Paginated {
            page: ids.iter().map(|id| test_product(id)).collect(),
            is_done,
            continue_cursor: continue_cursor.map(str::to_string),
        }
    }

    #[test]
    fn product_walk_deduplicates_and_retries_a_shifted_cursor() {
        use std::collections::VecDeque;

        let mut pages = VecDeque::from([
            test_page(&["p1", "p2"], false, Some("c1")),
            test_page(&["p2", "p3"], true, None),
            test_page(&["p1", "p2"], false, Some("c2")),
            test_page(&["p3"], true, None),
        ]);
        let mut cursors = Vec::new();
        let products = collect_products(|cursor| {
            cursors.push(cursor.map(str::to_string));
            pages
                .pop_front()
                .ok_or_else(|| CoreError::unconfirmed("unexpected page request"))
        })
        .expect("stable walk after retry");
        let ids: Vec<&str> = products.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["p1", "p2", "p3"]);
        assert_eq!(
            cursors,
            [None, Some("c1".to_string()), None, Some("c2".to_string())]
        );
    }

    #[test]
    fn product_walk_retries_when_a_skipped_id_changes_the_set() {
        use std::collections::VecDeque;

        let mut pages = VecDeque::from([
            test_page(&["p1"], false, Some("c1")),
            test_page(&["p3"], true, None),
            test_page(&["p1", "p2"], false, Some("c2")),
            test_page(&["p3"], true, None),
            test_page(&["p1", "p2"], false, Some("c3")),
            test_page(&["p3"], true, None),
        ]);
        let mut calls = 0;
        let products = collect_products(|_| {
            calls += 1;
            pages
                .pop_front()
                .ok_or_else(|| CoreError::unconfirmed("unexpected page request"))
        })
        .expect("stable walk after skipped id");
        let ids: Vec<&str> = products.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["p1", "p2", "p3"]);
        assert_eq!(calls, 6);
    }

    #[test]
    fn product_walk_single_page_is_a_snapshot_and_does_not_retry() {
        use std::collections::VecDeque;

        let mut pages = VecDeque::from([test_page(&["p1", "p2"], true, None)]);
        let mut calls = 0;
        let products = collect_products(|_| {
            calls += 1;
            pages
                .pop_front()
                .ok_or_else(|| CoreError::unconfirmed("unexpected page request"))
        })
        .expect("single page walk");
        let ids: Vec<&str> = products.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["p1", "p2"]);
        assert_eq!(calls, 1);
    }

    #[test]
    fn product_walk_refuses_an_unstable_dataset() {
        use std::collections::VecDeque;

        let mut pages = VecDeque::from([
            test_page(&["p1"], false, Some("c1")),
            test_page(&["p2"], true, None),
            test_page(&["p1"], false, Some("c2")),
            test_page(&["p3"], true, None),
            test_page(&["p1"], false, Some("c3")),
            test_page(&["p4"], true, None),
        ]);
        let mut calls = 0;
        let error = collect_products(|_| {
            calls += 1;
            pages
                .pop_front()
                .ok_or_else(|| CoreError::unconfirmed("unexpected page request"))
        })
        .expect_err("unstable dataset must not be accepted");
        assert!(!error.is_rejected());
        assert!(!error.is_auth());
        assert!(
            error.message.contains("inconsistent stock list"),
            "{}",
            error.message
        );
        assert_eq!(calls, 6);
    }

    #[test]
    fn product_walk_refuses_an_incomplete_pagination_walk() {
        let error = collect_products(|_| Ok(test_page(&["p1"], false, None)))
            .expect_err("incomplete walk must fail");
        assert!(
            error.message.contains("refusing to use partial stock data"),
            "{}",
            error.message
        );
    }
}
