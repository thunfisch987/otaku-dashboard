use serde::{Deserialize, Deserializer, Serialize};

/// Convex's JSON encoding writes whole numbers as floats (`2.0`), which serde
/// refuses to deserialize into integer fields. This accepts both forms.
pub fn de_i64<'de, D>(deserializer: D) -> Result<i64, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    match value {
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(i)
            } else if let Some(f) = n.as_f64() {
                Ok(f.round() as i64)
            } else {
                Err(serde::de::Error::custom("expected a number"))
            }
        }
        _ => Err(serde::de::Error::custom("expected a number")),
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Paginated<T> {
    pub page: Vec<T>,
    #[serde(rename = "isDone", default)]
    pub is_done: bool,
    #[serde(rename = "continueCursor", default)]
    pub continue_cursor: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Product {
    #[serde(rename = "_id")]
    pub id: String,
    #[serde(default)]
    pub productname: String,
    #[serde(default)]
    pub picture: Option<String>,
    #[serde(default)]
    pub price: f64,
    #[serde(rename = "helperPrice", default)]
    pub helper_price: Option<f64>,
    #[serde(rename = "supplyCost", default)]
    pub supply_cost: Option<f64>,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub supplier: String,
    #[serde(default, deserialize_with = "de_i64")]
    pub amount: i64,
    #[serde(rename = "updatedAt", default)]
    pub updated_at: f64,
}

impl Product {
    pub fn price_cents(&self) -> i64 {
        crate::core::format::cents_from_amount(self.price)
    }
    pub fn helper_cents(&self) -> Option<i64> {
        self.helper_price
            .map(crate::core::format::cents_from_amount)
    }
    pub fn supply_cents(&self) -> Option<i64> {
        self.supply_cost.map(crate::core::format::cents_from_amount)
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct OnigiriPricing {
    #[serde(default)]
    pub price: f64,
    #[serde(rename = "helperPrice", default)]
    pub helper_price: Option<f64>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct OnigiriImpact {
    #[serde(rename = "onigiriProductCount", deserialize_with = "de_i64")]
    pub onigiri_product_count: i64,
    #[serde(rename = "activeFormCount", deserialize_with = "de_i64")]
    pub active_form_count: i64,
    #[serde(rename = "countsTruncated")]
    pub counts_truncated: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct PreorderFormUsage {
    #[serde(default)]
    pub used: bool,
    #[serde(default)]
    pub names: Vec<String>,
    #[serde(default)]
    pub truncated: bool,
}

impl PreorderFormUsage {
    pub fn form_list(&self) -> String {
        if self.names.is_empty() && !self.truncated {
            return String::new();
        }
        let mut names = self.names.clone();
        if self.truncated {
            names.push("and more".to_string());
        }
        format!(" ({})", names.join(", "))
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaleItem {
    #[serde(rename = "productName", default)]
    pub product_name: String,
    #[serde(rename = "unitPrice", default)]
    pub unit_price: f64,
    #[serde(default, deserialize_with = "de_i64")]
    pub quantity: i64,
    #[serde(rename = "lineTotal", default)]
    pub line_total: f64,
}

impl SaleItem {
    pub fn unit_cents(&self) -> i64 {
        crate::core::format::cents_from_amount(self.unit_price)
    }
    pub fn total_cents(&self) -> i64 {
        crate::core::format::cents_from_amount(self.line_total)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Sale {
    #[serde(rename = "_id")]
    pub id: String,
    #[serde(rename = "operatorName", default)]
    pub operator_name: String,
    #[serde(default)]
    pub timestamp: f64,
    #[serde(default)]
    pub total: f64,
    #[serde(rename = "isHelper")]
    pub is_helper: bool,
    #[serde(default)]
    pub items: Vec<SaleItem>,
}

impl Sale {
    pub fn total_cents(&self) -> i64 {
        crate::core::format::cents_from_amount(self.total)
    }
    pub fn item_quantity(&self) -> i64 {
        self.items.iter().map(|i| i.quantity).sum()
    }
    pub fn helper_label(&self) -> &'static str {
        if self.is_helper { "Helper" } else { "Regular" }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct CheckoutResult {
    pub total: f64,
    pub duplicate: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuthUser {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub banned: Option<bool>,
}

impl AuthUser {
    pub fn display_name(&self) -> String {
        if self.name.trim().is_empty() {
            self.email.clone()
        } else {
            self.name.clone()
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct TokenResponse {
    pub token: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreorderForm {
    #[serde(rename = "_id")]
    pub id: String,
    pub name: String,
    pub event_date: f64,
    pub close_at: Option<f64>,
    pub is_active: bool,
    pub slug: String,
    pub include_food: bool,
    pub include_snacks: bool,
}

impl PreorderForm {
    pub fn status(&self, now_ms: i64) -> (&'static str, &'static str) {
        if !self.is_active {
            ("Inactive", "inactive")
        } else if self.close_at.map(|c| c <= now_ms as f64).unwrap_or(false) {
            ("Closed", "closed")
        } else {
            ("Open", "open")
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SubmissionItem {
    #[serde(rename = "_id")]
    pub id: String,
    #[serde(rename = "productName")]
    pub product_name: String,
    #[serde(deserialize_with = "de_i64")]
    pub quantity: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Submission {
    #[serde(rename = "_id")]
    pub id: String,
    #[serde(rename = "_creationTime")]
    pub creation_time: f64,
    #[serde(default)]
    pub first_name: String,
    #[serde(default)]
    pub last_name: String,
    #[serde(default)]
    pub is_helper: bool,
    #[serde(default)]
    pub items: Vec<SubmissionItem>,
}

impl Submission {
    pub fn total_quantity(&self) -> i64 {
        self.items.iter().map(|i| i.quantity).sum()
    }
    pub fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
            .trim()
            .to_string()
    }
    pub fn items_summary(&self) -> String {
        self.items
            .iter()
            .map(|item| format!("{} × {}", item.product_name, item.quantity))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepTotal {
    pub product_id: String,
    pub product_name: String,
    pub section: String,
    #[serde(deserialize_with = "de_i64")]
    pub total_quantity: i64,
    pub unit_supply_cost: Option<f64>,
    pub total_supply_cost: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateFormResult {
    pub form_id: String,
    pub slug: String,
    #[serde(default)]
    pub duplicate: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateProductResult {
    #[serde(default)]
    pub duplicate: bool,
}

#[cfg(test)]
mod tests {
    use super::Sale;

    #[test]
    fn sale_deserializes_required_is_helper() {
        let sale: Sale = serde_json::from_str(
            r#"{"_id":"s1","operatorName":"Aiko","timestamp":1.0,"total":3.0,"isHelper":true,"items":[]}"#,
        )
        .unwrap();
        assert!(sale.is_helper);
        assert_eq!(sale.helper_label(), "Helper");
    }

    #[test]
    fn sale_rejects_missing_is_helper() {
        let result: Result<Sale, _> = serde_json::from_str(
            r#"{"_id":"s1","operatorName":"Aiko","timestamp":1.0,"total":3.0,"items":[]}"#,
        );
        assert!(result.is_err());
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckoutLine {
    #[serde(rename = "productId")]
    pub product_id: String,
    pub quantity: i64,
}
