use crate::core::CoreResult;
use crate::core::models::OnigiriPricing;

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
}
