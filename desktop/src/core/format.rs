use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Europe::Berlin;

/// Convex stores money as JSON numbers (euros). Every calculation in this app
/// happens in integer cents; this helper is the single conversion point.
pub fn cents_from_amount(amount: f64) -> i64 {
    (amount * 100.0).round() as i64
}

fn group_thousands(value: u64) -> String {
    let whole = value.to_string();
    let mut grouped = String::new();
    for (idx, ch) in whole.chars().enumerate() {
        if idx > 0 && (whole.len() - idx).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(ch);
    }
    grouped
}

pub fn grouped_int(value: i64) -> String {
    let sign = if value < 0 { "-" } else { "" };
    format!("{sign}{}", group_thousands(value.unsigned_abs()))
}

/// Formats integer cents in German notation: `1.234,50 €`.
pub fn eur(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    let grouped = group_thousands(abs / 100);
    format!("{sign}{grouped},{:02} €", abs % 100)
}

pub fn eur_opt(cents: Option<i64>) -> String {
    match cents {
        Some(value) => eur(value),
        None => "—".to_string(),
    }
}

pub fn money_input(amount: f64) -> String {
    let cents = cents_from_amount(amount);
    format!("{},{:02}", cents / 100, (cents % 100).abs())
}

/// Parses a plain non-negative decimal with up to two decimal places into
/// integer cents. Accepts comma or period as separator and a leading separator.
pub fn parse_money_cents(input: &str) -> Result<i64, String> {
    let text = input.trim();
    if text.is_empty() {
        return Err("Enter a price.".to_string());
    }
    let normalized = text.replace(',', ".");
    if normalized.matches('.').count() > 1 {
        return Err("Enter a valid amount with up to two decimal places.".to_string());
    }
    let (whole, fraction) = match normalized.split_once('.') {
        Some((w, f)) => (w, f),
        None => (normalized.as_str(), ""),
    };
    if !whole.chars().all(|c| c.is_ascii_digit()) || !fraction.chars().all(|c| c.is_ascii_digit()) {
        return Err("Enter a valid amount with up to two decimal places.".to_string());
    }
    if whole.is_empty() && fraction.is_empty() {
        return Err("Enter a valid amount with up to two decimal places.".to_string());
    }
    if fraction.len() > 2 {
        return Err("Enter a valid amount with up to two decimal places.".to_string());
    }
    let whole_trimmed = whole.trim_start_matches('0');
    if whole_trimmed.len() > 8 {
        return Err("That amount is too large.".to_string());
    }
    let whole_value: i64 = if whole.is_empty() {
        0
    } else {
        whole
            .parse()
            .map_err(|_| "That amount is too large.".to_string())?
    };
    let frac_value: i64 = match fraction.len() {
        0 => 0,
        1 => fraction.parse::<i64>().unwrap_or(0) * 10,
        _ => fraction.parse::<i64>().unwrap_or(0),
    };
    Ok(whole_value * 100 + frac_value)
}

pub fn parse_optional_money_cents(input: &str) -> Result<Option<i64>, String> {
    if input.trim().is_empty() {
        Ok(None)
    } else {
        parse_money_cents(input).map(Some)
    }
}

pub fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

/// Formats a detail message as a sentence prefix for inline guidance copy.
pub fn sentence_prefix(text: &str) -> String {
    let trimmed = text.trim().trim_end_matches(['.', '!', '?']);
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("{trimmed}. ")
    }
}

pub fn today_berlin() -> NaiveDate {
    Utc::now().with_timezone(&Berlin).date_naive()
}

pub fn today_input() -> String {
    today_berlin().format("%Y-%m-%d").to_string()
}

pub fn parse_day(input: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(input.trim(), "%Y-%m-%d")
        .map_err(|_| "Choose a valid day as YYYY-MM-DD.".to_string())
}

fn local_ms(naive: NaiveDateTime) -> Option<i64> {
    match Berlin.from_local_datetime(&naive) {
        chrono::LocalResult::Single(dt) => Some(dt.timestamp_millis()),
        chrono::LocalResult::Ambiguous(earlier, _) => Some(earlier.timestamp_millis()),
        chrono::LocalResult::None => Berlin
            .from_local_datetime(&(naive + Duration::hours(1)))
            .earliest()
            .map(|dt| dt.timestamp_millis()),
    }
}

/// Midnight-to-midnight range in Europe/Berlin as UTC milliseconds.
pub fn day_range_ms(date: NaiveDate) -> Result<(i64, i64), String> {
    let start_naive = date
        .and_hms_opt(0, 0, 0)
        .ok_or_else(|| "Choose a valid day.".to_string())?;
    let next = date
        .succ_opt()
        .ok_or_else(|| "Choose a valid day.".to_string())?;
    let end_naive = next
        .and_hms_opt(0, 0, 0)
        .ok_or_else(|| "Choose a valid day.".to_string())?;
    let start = local_ms(start_naive).ok_or_else(|| "Choose a valid day.".to_string())?;
    let end = local_ms(end_naive).ok_or_else(|| "Choose a valid day.".to_string())?;
    if end <= start {
        return Err("Choose a valid day.".to_string());
    }
    Ok((start, end))
}

pub fn add_days_input(input: &str, delta: i64) -> String {
    match parse_day(input) {
        Ok(date) => (date + Duration::days(delta))
            .format("%Y-%m-%d")
            .to_string(),
        Err(_) => today_input(),
    }
}

pub fn local_date_ms(date: NaiveDate) -> Result<i64, String> {
    local_ms(date.and_hms_opt(0, 0, 0).unwrap()).ok_or_else(|| "Choose a valid date.".to_string())
}

pub fn local_datetime_ms(date: NaiveDate, hour: u32, minute: u32) -> Result<i64, String> {
    if hour > 23 || minute > 59 {
        return Err("Choose a valid time (HH:MM).".to_string());
    }
    let naive = date
        .and_hms_opt(hour, minute, 0)
        .ok_or_else(|| "Choose a valid time (HH:MM).".to_string())?;
    local_ms(naive).ok_or_else(|| "Choose a valid time.".to_string())
}

fn berlin_dt(ms: i64) -> DateTime<chrono_tz::Tz> {
    Berlin
        .timestamp_millis_opt(ms)
        .single()
        .unwrap_or_else(|| Berlin.timestamp_millis_opt(0).single().unwrap())
        .with_timezone(&Berlin)
}

pub fn fmt_date(ms: i64) -> String {
    berlin_dt(ms).format("%b %-d, %Y").to_string()
}

pub fn weekday_label(date: NaiveDate) -> String {
    date.format("%a, %b %-d").to_string()
}

pub fn fmt_short_day(date: NaiveDate) -> String {
    date.format("%a, %b %-d, %Y").to_string()
}

pub fn fmt_datetime(ms: i64) -> String {
    let dt = berlin_dt(ms);
    format!("{}, {}", dt.format("%b %-d, %Y"), dt.format("%H:%M"))
}

pub fn fmt_time(ms: i64) -> String {
    berlin_dt(ms).format("%H:%M").to_string()
}

pub fn fmt_csv_datetime(ms: i64) -> String {
    berlin_dt(ms).format("%Y-%m-%d %H:%M").to_string()
}

/// Quotes a CSV cell, doubles quotes, and neutralizes spreadsheet formulas.
pub fn csv_cell(value: &str) -> String {
    let mut text = value.to_string();
    if text.starts_with(['=', '+', '@', '-', '\t', '\r']) {
        text.insert(0, '\'');
    }
    format!("\"{}\"", text.replace('"', "\"\""))
}

pub fn csv_row(cells: &[String]) -> String {
    cells
        .iter()
        .map(|c| csv_cell(c))
        .collect::<Vec<_>>()
        .join(",")
}

pub fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in input.chars().flat_map(|c| c.to_lowercase()) {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    out.trim_matches('-').to_string()
}

/// Reduces a Convex error payload to a concise operator-facing sentence.
pub fn clean_convex_error(raw: &str) -> String {
    let without_request = raw
        .lines()
        .filter(|line| !line.trim_start().starts_with("at ") && !line.contains("Request ID:"))
        .collect::<Vec<_>>()
        .join("\n");
    let cleaned = without_request.trim();
    for marker in [
        "Uncaught Error:",
        "Uncaught ConvexError:",
        "ArgumentValidationError:",
    ] {
        if let Some(pos) = cleaned.find(marker) {
            let rest = cleaned[pos + marker.len()..].trim();
            let first = rest.lines().next().unwrap_or(rest).trim();
            if !first.is_empty() {
                return first.to_string();
            }
        }
    }
    let first = cleaned.lines().next().unwrap_or(cleaned).trim();
    if first.is_empty() {
        "The server rejected the request.".to_string()
    } else {
        first.chars().take(400).collect()
    }
}

pub fn category_label(category: &str) -> &'static str {
    match category {
        "onigiri" => "Onigiri",
        "food" => "Food",
        "snacks" => "Snacks",
        _ => "Other",
    }
}

pub fn section_label(section: &str) -> String {
    match section {
        "onigiri" => "Onigiri".to_string(),
        "food" => "Food".to_string(),
        "snacks" => "Snacks".to_string(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        }
    }
}

pub fn initials(name: &str) -> String {
    let mut letters = name
        .split_whitespace()
        .filter_map(|part| part.chars().next())
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase();
    if letters.is_empty() {
        letters = "OP".to_string();
    }
    letters
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_german_euro_amounts() {
        assert_eq!(eur(350), "3,50 €");
        assert_eq!(eur(123456), "1.234,56 €");
        assert_eq!(eur(0), "0,00 €");
        assert_eq!(eur(-50), "-0,50 €");
    }

    #[test]
    fn parses_money_to_exact_cents() {
        assert_eq!(parse_money_cents("3").unwrap(), 300);
        assert_eq!(parse_money_cents("3,5").unwrap(), 350);
        assert_eq!(parse_money_cents(" 3.50 ").unwrap(), 350);
        assert_eq!(parse_money_cents(",50").unwrap(), 50);
        assert_eq!(parse_money_cents("0,01").unwrap(), 1);
        assert!(parse_money_cents("").is_err());
        assert!(parse_money_cents("-1").is_err());
        assert!(parse_money_cents("1,234").is_err());
        assert!(parse_money_cents("1e3").is_err());
        assert!(parse_money_cents("1.2.3").is_err());
        assert!(parse_optional_money_cents(" ").unwrap().is_none());
    }

    #[test]
    fn day_range_respects_berlin_dst() {
        let (start, end) = day_range_ms(parse_day("2026-03-29").unwrap()).unwrap();
        assert_eq!((end - start) / 3_600_000, 23);
        let (start, end) = day_range_ms(parse_day("2026-10-25").unwrap()).unwrap();
        assert_eq!((end - start) / 3_600_000, 25);
        let (start, end) = day_range_ms(parse_day("2026-12-19").unwrap()).unwrap();
        assert_eq!((end - start) / 3_600_000, 24);
        assert!(start < end);
    }

    #[test]
    fn csv_cells_are_safe() {
        assert_eq!(csv_cell("plain"), "\"plain\"");
        assert_eq!(csv_cell("a\"b"), "\"a\"\"b\"");
        assert_eq!(csv_cell("=SUM(A1)"), "\"'=SUM(A1)\"");
        assert_eq!(csv_cell("-1"), "\"'-1\"");
        assert_eq!(csv_cell("+1"), "\"'+1\"");
    }

    #[test]
    fn cleans_convex_error_payloads() {
        let raw = "[Request ID: abc] Server Error\nUncaught Error: Not enough stock for Noods\n    at handler (../convex/transactions.ts:78:15)\n";
        assert_eq!(clean_convex_error(raw), "Not enough stock for Noods");
    }

    #[test]
    fn formats_sentence_prefixes() {
        assert_eq!(sentence_prefix("request timed out"), "request timed out. ");
        assert_eq!(sentence_prefix("Timed out."), "Timed out. ");
        assert_eq!(sentence_prefix("  "), "");
    }

    #[test]
    fn slugs_and_day_math() {
        assert_eq!(slugify("  Demo Matsuri 2026! "), "demo-matsuri-2026");
        assert_eq!(add_days_input("2026-12-31", 1), "2027-01-01");
        assert_eq!(add_days_input("2026-03-01", -1), "2026-02-28");
    }
}
