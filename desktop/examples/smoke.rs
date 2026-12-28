#![allow(dead_code)]
//! Live read-only smoke test for the native core against the configured Convex
//! dev deployment. Run with:
//!   cargo run --example smoke -- --keep-session
//! `--keep-session` leaves the signed-in cookie saved so the GUI can restore it.
#[path = "../src/core/mod.rs"]
mod core;

use core::config::Config;
use core::convex::ConvexClient;
use core::format::{day_range_ms, today_berlin};

fn main() {
    let _ = dotenvy::dotenv();
    if std::env::var("CONVEX_URL").is_err()
        && let Ok(exe) = std::env::current_exe()
    {
        let mut dir = exe.parent().map(std::path::PathBuf::from);
        for _ in 0..5 {
            let Some(current) = dir else { break };
            if dotenvy::from_path(current.join(".env")).is_ok() {
                break;
            }
            dir = current.parent().map(std::path::PathBuf::from);
        }
    }
    let keep_session = std::env::args().any(|arg| arg == "--keep-session");
    let config = Config::from_env().expect("config");
    println!("convex host: {}", config.convex_host());
    println!(
        "dev login available: {} ({})",
        config.dev_login_available(),
        config.dev_email().unwrap_or("no dev email")
    );
    if !config.dev_login_available() {
        eprintln!(
            "dev operator login is unavailable; refusing to run the smoke test. Set ENABLE_DEV_TOOLS=true with DEV_AUTH_EMAIL/DEV_AUTH_PASSWORD on a non-production origin (see desktop/README.md)."
        );
        std::process::exit(1);
    }
    let client = ConvexClient::new(config).expect("client");

    // Restore first (no saved session should exist on a clean profile).
    match client.restore_session() {
        Ok(Some(user)) => println!("restored existing session: {}", user.display_name()),
        Ok(None) => println!("no saved session to restore (expected on clean start)"),
        Err(error) => println!("restore check: {error}"),
    }

    let user = client.dev_sign_in().expect("dev sign-in");
    println!(
        "signed in: {} <{}> (banned={:?})",
        user.display_name(),
        user.email,
        user.banned
    );

    let products = client.fetch_all_products(false).expect("products");
    println!("products loaded: {} (complete pagination)", products.len());
    let pos_products = client.fetch_all_products(true).expect("pos products");
    println!("pos products loaded: {}", pos_products.len());
    if let Some(product) = pos_products.iter().find(|p| p.amount > 0).cloned() {
        let line = core::models::CheckoutLine {
            product_id: product.id.clone(),
            quantity: 1,
        };
        let quote = client.quote_cart(false, &[line]).expect("quote");
        println!(
            "single-item quote for {}: {} cents",
            product.productname, quote.total_cents
        );
    }
    let pricing = client.fetch_onigiri_pricing().expect("onigiri pricing");
    println!(
        "shared onigiri pricing: {}",
        pricing
            .as_ref()
            .map(|p| format!("{:.2} €", p.price))
            .unwrap_or_else(|| "not configured".to_string())
    );

    let forms = client.fetch_forms().expect("forms");
    println!("preorder forms loaded: {}", forms.len());
    if let Some(form) = forms.first() {
        let totals = client.fetch_prep_totals(&form.id).expect("prep totals");
        let submissions = client.fetch_submissions(&form.id).expect("submissions");
        println!(
            "first form {:?}: {} prep rows, {} submissions",
            form.name,
            totals.len(),
            submissions.len()
        );
    }

    let (start, end) = day_range_ms(today_berlin()).expect("day range");
    let sales = client.fetch_sales_for_range(start, end).expect("sales");
    println!("today's sales loaded: {}", sales.len());

    if keep_session {
        println!("keeping saved session for GUI restore check");
    } else {
        let cookie = client.take_session_and_clear_local();
        client.remote_sign_out(cookie.as_deref());
        println!("signed out and cleared session");
    }
}
