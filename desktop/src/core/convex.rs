use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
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
    Paginated, PreorderForm, PrepTotal, Product, Sale, Submission, TokenResponse,
};
use crate::core::session_store;
use crate::core::{CoreError, CoreResult};

const PRODUCT_PAGE_CAP: usize = 50;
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
    pub fn dev_sign_in(&self) -> CoreResult<AuthUser> {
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
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err(CoreError::rejected(
                "Auth server returned an invalid sign-in URL.",
            ));
        }
        Ok(url.to_string())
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
        let bind_host = match host.as_str() {
            "localhost" | "127.0.0.1" => "127.0.0.1",
            "::1" => "::1",
            _ => {
                return Err(CoreError::rejected(
                    "Native auth callback URL must use a loopback host (localhost, 127.0.0.1, or [::1]).",
                ));
            }
        };
        if callback_url.scheme() != "http" {
            return Err(CoreError::rejected(
                "Native auth callback URL must use http on a loopback host.",
            ));
        }
        let port = callback_url.port_or_known_default().unwrap_or(80);
        let listener = TcpListener::bind((bind_host, port)).map_err(|e| {
            CoreError::rejected(format!(
                "Could not listen for the Google sign-in callback on {bind_host}:{port} ({e}). Is another app using that port? Set NATIVE_AUTH_CALLBACK_URL to a free trusted loopback port."
            ))
        })?;
        listener.set_nonblocking(true).map_err(|e| {
            CoreError::unconfirmed(format!("Could not configure sign-in listener: {e}"))
        })?;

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
        open_in_browser(&start_url).map_err(|e| {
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
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut buffer = [0u8; 8192];
                    let read = stream.read(&mut buffer).unwrap_or(0);
                    let request = String::from_utf8_lossy(&buffer[..read]);
                    let first_line = request.lines().next().unwrap_or("");
                    let method = first_line.split_whitespace().next().unwrap_or("");
                    let target = first_line.split_whitespace().nth(1).unwrap_or("/");
                    if method != "GET" {
                        let _ = write_browser_response(&mut stream, 400, "Bad request.");
                        continue;
                    }
                    let Ok(parsed) = Url::parse(&format!("http://localhost{target}")) else {
                        let _ = write_browser_response(&mut stream, 400, "Bad request.");
                        continue;
                    };
                    if parsed.path() != callback_url.path() {
                        let _ = write_browser_response(&mut stream, 404, "Not found.");
                        continue;
                    }
                    let params: HashMap<String, String> =
                        url::form_urlencoded::parse(parsed.query().unwrap_or("").as_bytes())
                            .into_owned()
                            .collect();
                    if params.get("state").map(String::as_str) != Some(state.as_str()) {
                        let _ = write_browser_response(
                            &mut stream,
                            400,
                            "Invalid sign-in request. Return to Otaku Dashboard and try again.",
                        );
                        continue;
                    }
                    if let Some(error) = params.get("error") {
                        let _ = write_browser_response(
                            &mut stream,
                            400,
                            "Sign-in failed. You can close this tab and return to Otaku Dashboard.",
                        );
                        return Err(CoreError::rejected(format!(
                            "Google sign-in failed: {error}"
                        )));
                    }
                    let Some(ott) = params.get("ott").filter(|v| !v.is_empty()) else {
                        let _ = write_browser_response(
                            &mut stream,
                            400,
                            "Missing sign-in token. Return to Otaku Dashboard and try again.",
                        );
                        continue;
                    };
                    let _ = write_browser_response(
                        &mut stream,
                        200,
                        "Signed in. You can close this tab and return to Otaku Dashboard.",
                    );
                    return self.verify_ott_login(ott);
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(80));
                }
                Err(error) => {
                    return Err(CoreError::unconfirmed(format!(
                        "Local sign-in listener failed: {error}"
                    )));
                }
            }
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
        let mut products: Vec<Product> = Vec::new();
        let mut cursor: Option<String> = None;
        let mut complete = false;
        for _ in 0..PRODUCT_PAGE_CAP {
            let page: Paginated<Product> = self.query(
                path,
                json!({ "paginationOpts": { "numItems": 200, "cursor": cursor } }),
            )?;
            products.extend(page.page);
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
        Ok(products)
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
        name: &str,
        event_date_ms: i64,
        close_at_ms: Option<i64>,
        include_food: bool,
        include_snacks: bool,
        is_active: bool,
        items: &[CreateFormItem],
    ) -> CoreResult<CreateFormResult> {
        self.mutate(
            "preorders:createForm",
            json!({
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

    /// Commits a sale. When `expected_total_cents` is provided, the cart is
    /// re-priced from fresh products immediately before the mutation and a
    /// mismatch is rejected without recording anything.
    pub fn checkout_sale(
        &self,
        checkout_id: &str,
        is_helper: bool,
        items: &[CheckoutLine],
        expected_total_cents: Option<i64>,
    ) -> CoreResult<CheckoutResult> {
        let checkout_id = checkout_id.trim();
        if checkout_id.is_empty() || checkout_id.len() > 120 {
            return Err(CoreError::rejected("Checkout identifier is required."));
        }
        let merged = merge_cart(items)?;
        if let Some(expected) = expected_total_cents {
            let ids: Vec<String> = merged.iter().map(|(id, _)| id.clone()).collect();
            let products = self.fetch_products_by_ids(&ids)?;
            let quote = price_cart(&products, &merged, is_helper)?;
            if quote.total_cents != expected {
                return Err(CoreError::rejected(format!(
                    "Prices changed while you were confirming (confirmed {} but the current total is {}). Nothing was recorded — review the updated cart and confirm again.",
                    eur(expected),
                    eur(quote.total_cents)
                )));
            }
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

fn open_in_browser(url: &str) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
            .map(|_| ())
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(url).spawn().map(|_| ())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open").arg(url).spawn().map(|_| ())
    }
}
