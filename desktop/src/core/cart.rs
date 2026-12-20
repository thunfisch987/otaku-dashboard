use std::collections::HashMap;

use crate::core::models::{CheckoutLine, Product};
use crate::core::{CoreError, CoreResult};

#[derive(Debug, Clone)]
pub struct PricedLine {
    pub product: Product,
    pub quantity: i64,
    pub unit_cents: i64,
    pub line_cents: i64,
}

#[derive(Debug, Clone)]
pub struct PricedQuote {
    pub lines: Vec<PricedLine>,
    pub total_cents: i64,
}

pub fn effective_unit_cents(product: &Product, is_helper: bool) -> i64 {
    if is_helper {
        product
            .helper_cents()
            .unwrap_or_else(|| product.price_cents())
    } else {
        product.price_cents()
    }
}

/// Merges duplicate product lines, preserving first-seen order and checking
/// all arithmetic. Mirrors the validation the web client performed.
pub fn merge_cart(items: &[CheckoutLine]) -> CoreResult<Vec<(String, i64)>> {
    if items.is_empty() || items.len() > 100 {
        return Err(CoreError::rejected(
            "A checkout must contain between 1 and 100 products.",
        ));
    }
    let mut merged: Vec<(String, i64)> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for item in items {
        let id = item.product_id.trim().to_string();
        if id.is_empty() || id.len() > 200 {
            return Err(CoreError::rejected("A product in this cart is not valid."));
        }
        if item.quantity <= 0 || item.quantity > 100_000 {
            return Err(CoreError::rejected(
                "Product quantities must be positive whole numbers.",
            ));
        }
        if let Some(pos) = index.get(&id) {
            merged[*pos].1 = merged[*pos]
                .1
                .checked_add(item.quantity)
                .ok_or_else(|| CoreError::rejected("Product quantities are too large."))?;
        } else {
            index.insert(id.clone(), merged.len());
            merged.push((id, item.quantity));
        }
    }
    Ok(merged)
}

/// Prices the merged cart from fresh product documents in integer cents.
pub fn price_cart(
    products: &[Product],
    merged: &[(String, i64)],
    is_helper: bool,
) -> CoreResult<PricedQuote> {
    let by_id: HashMap<&str, &Product> = products.iter().map(|p| (p.id.as_str(), p)).collect();
    let mut total: i128 = 0;
    let mut lines = Vec::with_capacity(merged.len());
    for (id, quantity) in merged {
        let Some(product) = by_id.get(id.as_str()) else {
            return Err(CoreError::rejected(format!(
                "A product in this cart no longer exists ({}). Refresh the cart and try again.",
                id
            )));
        };
        let unit_cents = effective_unit_cents(product, is_helper);
        let line_cents = i128::from(unit_cents) * i128::from(*quantity);
        total += line_cents;
        lines.push(PricedLine {
            product: (*product).clone(),
            quantity: *quantity,
            unit_cents,
            line_cents: i64::try_from(line_cents)
                .map_err(|_| CoreError::rejected("A cart line total is too large."))?,
        });
    }
    let total_cents =
        i64::try_from(total).map_err(|_| CoreError::rejected("The cart total is too large."))?;
    Ok(PricedQuote { lines, total_cents })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(id: &str, qty: i64) -> CheckoutLine {
        CheckoutLine {
            product_id: id.to_string(),
            quantity: qty,
        }
    }

    fn product(id: &str, price_cents: i64, helper_cents: Option<i64>) -> Product {
        Product {
            id: id.to_string(),
            productname: format!("Product {id}"),
            picture: None,
            price: price_cents as f64 / 100.0,
            helper_price: helper_cents.map(|c| c as f64 / 100.0),
            supply_cost: None,
            category: "onigiri".to_string(),
            supplier: "Otaku".to_string(),
            amount: 5,
            updated_at: 0.0,
        }
    }

    #[test]
    fn cart_validation_merges_duplicates_and_rejects_bad_input() {
        let merged = merge_cart(&[line("a", 2), line("b", 1), line("a", 3)]).unwrap();
        assert_eq!(merged, vec![("a".to_string(), 5), ("b".to_string(), 1)]);
        assert!(merge_cart(&[]).is_err());
        assert!(merge_cart(&[line("a", 0)]).is_err());
        assert!(merge_cart(&[line("a", -1)]).is_err());
        assert!(merge_cart(&[line("", 1)]).is_err());
        let too_many: Vec<CheckoutLine> = (0..101).map(|i| line(&format!("p{i}"), 1)).collect();
        assert!(merge_cart(&too_many).is_err());
    }

    #[test]
    fn pricing_uses_helper_with_fallback_and_checked_cents() {
        let products = vec![product("a", 500, Some(350)), product("b", 300, None)];
        let merged = vec![("a".to_string(), 2), ("b".to_string(), 3)];
        let regular = price_cart(&products, &merged, false).unwrap();
        assert_eq!(regular.total_cents, 2 * 500 + 3 * 300);
        let helper = price_cart(&products, &merged, true).unwrap();
        assert_eq!(helper.total_cents, 2 * 350 + 3 * 300);
        let missing = vec![("zzz".to_string(), 1)];
        assert!(price_cart(&products, &missing, false).is_err());
    }
}
