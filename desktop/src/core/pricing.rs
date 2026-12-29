use crate::core::CoreResult;
use crate::core::format::{eur, parse_money_cents, parse_optional_money_cents};
use crate::core::models::{OnigiriImpact, OnigiriPricing};

/// Explicit load state for shared Onigiri pricing.
///
/// `Loading` means pricing has not been confirmed yet, `NotConfigured` means the
/// server confirmed there is no shared pricing row, `Loaded` holds the confirmed
/// row, and `Failed` holds the last load error without keeping stale pricing.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum OnigiriPricingState {
    #[default]
    Loading,
    NotConfigured,
    Loaded(OnigiriPricing),
    Failed(String),
}

impl OnigiriPricingState {
    pub fn from_result(result: CoreResult<Option<OnigiriPricing>>) -> Self {
        match result {
            Ok(Some(pricing)) => Self::Loaded(pricing),
            Ok(None) => Self::NotConfigured,
            Err(error) => Self::Failed(error.message),
        }
    }

    pub fn pricing(&self) -> Option<&OnigiriPricing> {
        match self {
            Self::Loaded(pricing) => Some(pricing),
            _ => None,
        }
    }

    pub fn is_confirmed(&self) -> bool {
        matches!(self, Self::Loaded(_) | Self::NotConfigured)
    }

    /// Shared pricing must be confirmed (loaded or confirmed absent) before any
    /// Onigiri save. Returns the reason when a save must be blocked.
    pub fn onigiri_save_block_reason(&self) -> Option<String> {
        match self {
            Self::Loading => Some("Shared Onigiri prices are still loading.".to_string()),
            Self::Failed(error) => Some(format!(
                "Shared Onigiri prices could not be loaded: {error}"
            )),
            Self::Loaded(_) | Self::NotConfigured => None,
        }
    }
}

/// Explicit load state for the shared Onigiri pricing impact.
///
/// The impact count is a floor when `countsTruncated` is set, and a failed or
/// still-loading query must be treated as unavailable rather than silently
/// hiding the impact line.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum OnigiriImpactState {
    #[default]
    Loading,
    Loaded(OnigiriImpact),
    Failed(String),
}

impl OnigiriImpactState {
    pub fn from_result(result: CoreResult<OnigiriImpact>) -> Self {
        match result {
            Ok(impact) => Self::Loaded(impact),
            Err(error) => Self::Failed(error.message),
        }
    }

    /// Saving can reprice live preorder forms, so an active form, truncated
    /// (floor) count, or unavailable impact requires explicit confirmation.
    pub fn needs_confirmation(&self) -> bool {
        match self {
            Self::Loading | Self::Failed(_) => true,
            Self::Loaded(impact) => impact.active_form_count > 0 || impact.counts_truncated,
        }
    }
}

/// Parse and validate the shared Onigiri pricing inputs into integer cents.
pub fn parse_onigiri_pricing_inputs(
    regular_raw: &str,
    helper_raw: &str,
) -> Result<(i64, Option<i64>), String> {
    if regular_raw.trim().is_empty() {
        return Err("Enter a regular Onigiri price.".to_string());
    }
    let regular_cents = parse_money_cents(regular_raw)?;
    if regular_cents < 1 {
        return Err("Onigiri regular price must be at least 0,01 €.".to_string());
    }
    let helper_cents = parse_optional_money_cents(helper_raw)?;
    if let Some(helper) = helper_cents
        && helper > regular_cents
    {
        return Err("Helper price cannot be higher than the regular price.".to_string());
    }
    Ok((regular_cents, helper_cents))
}

pub fn format_written_prices(regular_cents: i64, helper_cents: Option<i64>) -> String {
    let helper = match helper_cents {
        Some(cents) => format!("helpers pay {}", eur(cents)),
        None => "helpers pay the regular price".to_string(),
    };
    format!("Saving writes regular {} ({helper})", eur(regular_cents))
}

/// Counts statement for the shared-pricing panel. When the bounded backend
/// scan was truncated, both counts are floors and each gets its own "at least".
pub fn format_impact_counts(impact: &OnigiriImpact) -> String {
    let at_least = if impact.counts_truncated {
        "at least "
    } else {
        ""
    };
    format!(
        "Saving reprices {at_least}{} Onigiri product{} at POS and in {at_least}{} active preorder form{}.",
        impact.onigiri_product_count,
        if impact.onigiri_product_count == 1 {
            ""
        } else {
            "s"
        },
        impact.active_form_count,
        if impact.active_form_count == 1 {
            ""
        } else {
            "s"
        }
    )
}

pub fn format_impact_statement(
    regular_cents: i64,
    helper_cents: Option<i64>,
    impact: &OnigiriImpact,
) -> String {
    let at_least = if impact.counts_truncated {
        "at least "
    } else {
        ""
    };
    format!(
        "{} and reprices {at_least}{} Onigiri product{} at POS and in {at_least}{} active preorder form{}.",
        format_written_prices(regular_cents, helper_cents),
        impact.onigiri_product_count,
        if impact.onigiri_product_count == 1 {
            ""
        } else {
            "s"
        },
        impact.active_form_count,
        if impact.active_form_count == 1 {
            ""
        } else {
            "s"
        }
    )
}

pub fn format_impact_unavailable_statement(error: Option<&str>) -> String {
    let reason = match error {
        Some(error) if !error.trim().is_empty() => {
            format!("Could not load how many products and forms are affected: {error}")
        }
        _ => "Could not load how many products and forms are affected.".to_string(),
    };
    format!(
        "{reason} Saving still reprices every Onigiri product at POS and in any active preorder forms, and requires confirmation."
    )
}

pub fn format_confirmation_description(
    regular_cents: i64,
    helper_cents: Option<i64>,
    impact: &OnigiriImpactState,
) -> String {
    match impact {
        OnigiriImpactState::Loaded(impact) => format!(
            "{} Active preorder forms show the new price immediately.",
            format_impact_statement(regular_cents, helper_cents, impact)
        ),
        _ => format!(
            "{} and reprices every Onigiri product at POS and in any active preorder forms. The number of products and active preorder forms could not be loaded. Active preorder forms show the new price immediately.",
            format_written_prices(regular_cents, helper_cents)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::CoreError;

    fn pricing(price: f64, helper: Option<f64>) -> OnigiriPricing {
        OnigiriPricing {
            price,
            helper_price: helper,
        }
    }

    fn impact(products: i64, active_forms: i64, truncated: bool) -> OnigiriImpact {
        OnigiriImpact {
            onigiri_product_count: products,
            active_form_count: active_forms,
            counts_truncated: truncated,
        }
    }

    #[test]
    fn result_maps_to_explicit_states() {
        assert_eq!(OnigiriPricingState::default(), OnigiriPricingState::Loading);

        let loaded = OnigiriPricingState::from_result(Ok(Some(pricing(3.0, Some(2.5)))));
        assert!(
            matches!(&loaded, OnigiriPricingState::Loaded(p) if p.price == 3.0 && p.helper_price == Some(2.5))
        );
        assert_eq!(loaded.pricing(), Some(&pricing(3.0, Some(2.5))));
        assert!(loaded.is_confirmed());

        let not_configured = OnigiriPricingState::from_result(Ok(None));
        assert_eq!(not_configured, OnigiriPricingState::NotConfigured);
        assert!(not_configured.pricing().is_none());
        assert!(not_configured.is_confirmed());

        let failed = OnigiriPricingState::from_result(Err(CoreError::unconfirmed("network down")));
        assert_eq!(
            failed,
            OnigiriPricingState::Failed("network down".to_string())
        );
        assert!(failed.pricing().is_none());
        assert!(!failed.is_confirmed());
    }

    #[test]
    fn onigiri_saves_are_blocked_until_pricing_is_confirmed() {
        let loading = OnigiriPricingState::Loading;
        assert!(loading.onigiri_save_block_reason().is_some());

        let failed = OnigiriPricingState::from_result(Err(CoreError::unconfirmed(
            "Convex request failed (503).",
        )));
        let reason = failed
            .onigiri_save_block_reason()
            .expect("failed pricing blocks saves");
        assert!(reason.contains("Convex request failed (503)."), "{reason}");

        assert_eq!(
            OnigiriPricingState::NotConfigured.onigiri_save_block_reason(),
            None
        );
        let loaded = OnigiriPricingState::from_result(Ok(Some(pricing(3.0, None))));
        assert_eq!(loaded.onigiri_save_block_reason(), None);
    }

    #[test]
    fn impact_state_distinguishes_loading_loaded_and_failed() {
        assert_eq!(OnigiriImpactState::default(), OnigiriImpactState::Loading);

        let loaded = OnigiriImpactState::from_result(Ok(impact(2, 0, false)));
        assert_eq!(loaded, OnigiriImpactState::Loaded(impact(2, 0, false)));

        let failed = OnigiriImpactState::from_result(Err(CoreError::unconfirmed("network down")));
        assert_eq!(
            failed,
            OnigiriImpactState::Failed("network down".to_string())
        );
    }

    #[test]
    fn impact_confirmation_is_required_for_active_forms_truncation_or_unavailable() {
        assert!(!OnigiriImpactState::Loaded(impact(2, 0, false)).needs_confirmation());
        assert!(OnigiriImpactState::Loaded(impact(2, 1, false)).needs_confirmation());
        assert!(OnigiriImpactState::Loaded(impact(2, 0, true)).needs_confirmation());
        assert!(OnigiriImpactState::Loading.needs_confirmation());
        assert!(OnigiriImpactState::Failed("timeout".to_string()).needs_confirmation());
    }

    #[test]
    fn impact_counts_apply_at_least_to_both_truncated_counts() {
        let exact = format_impact_counts(&impact(2, 1, false));
        assert_eq!(
            exact,
            "Saving reprices 2 Onigiri products at POS and in 1 active preorder form."
        );

        let truncated = format_impact_counts(&impact(2000, 3, true));
        assert_eq!(
            truncated,
            "Saving reprices at least 2000 Onigiri products at POS and in at least 3 active preorder forms."
        );
        assert_eq!(
            truncated.matches("at least").count(),
            2,
            "both truncated counts must be marked as floors: {truncated}"
        );
    }

    #[test]
    fn confirmation_description_shows_written_prices_and_unknown_impact() {
        let written = "Saving writes regular 3,00 € (helpers pay 2,50 €)";
        let loaded = format_confirmation_description(
            300,
            Some(250),
            &OnigiriImpactState::Loaded(impact(2, 1, false)),
        );
        assert_eq!(
            loaded,
            format!(
                "{written} and reprices 2 Onigiri products at POS and in 1 active preorder form. Active preorder forms show the new price immediately."
            )
        );

        let unavailable = format_confirmation_description(
            300,
            None,
            &OnigiriImpactState::Failed("timeout".to_string()),
        );
        assert!(
            unavailable.contains("Saving writes regular 3,00 € (helpers pay the regular price)")
        );
        assert!(unavailable.contains("could not be loaded"));
        assert!(unavailable.contains("Active preorder forms show the new price immediately."));

        let unavailable_loading =
            format_confirmation_description(300, None, &OnigiriImpactState::Loading);
        assert!(unavailable_loading.contains("could not be loaded"));
    }

    #[test]
    fn unavailable_impact_statement_mentions_confirmation_and_error() {
        let statement = format_impact_unavailable_statement(Some("Convex request failed (503)."));
        assert!(
            statement.contains("Convex request failed (503)."),
            "{statement}"
        );
        assert!(statement.contains("requires confirmation"), "{statement}");
    }

    #[test]
    fn pricing_inputs_require_explicit_regular_price_and_valid_helper() {
        assert_eq!(
            parse_onigiri_pricing_inputs("   ", "").unwrap_err(),
            "Enter a regular Onigiri price."
        );
        assert_eq!(
            parse_onigiri_pricing_inputs("0", "").unwrap_err(),
            "Onigiri regular price must be at least 0,01 €."
        );
        assert_eq!(
            parse_onigiri_pricing_inputs("3,00", "3,50").unwrap_err(),
            "Helper price cannot be higher than the regular price."
        );
        assert_eq!(
            parse_onigiri_pricing_inputs("3,00", "").unwrap(),
            (300, None)
        );
        assert_eq!(
            parse_onigiri_pricing_inputs("3", "2,50").unwrap(),
            (300, Some(250))
        );
    }
}
