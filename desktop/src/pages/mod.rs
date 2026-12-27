pub mod dashboard;
pub mod forms;
pub mod inventory;
pub mod pos;
pub mod sales;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadView {
    /// First load has not produced an outcome yet.
    Loading,
    /// First load failed; show only the error and retry action, never empty or zero data.
    FirstLoadError,
    /// Data loaded at least once; keep it visible even when a refresh fails.
    Ready,
}

/// Classifies a page's data region from its load flags so first-load failures
/// never fall through to empty or zero states meant for loaded data.
pub fn load_view(loaded_once: bool, has_error: bool) -> LoadView {
    if loaded_once {
        LoadView::Ready
    } else if has_error {
        LoadView::FirstLoadError
    } else {
        LoadView::Loading
    }
}

#[cfg(test)]
mod tests {
    use super::{LoadView, load_view};

    #[test]
    fn first_load_failure_is_not_ready_content() {
        assert_eq!(load_view(false, true), LoadView::FirstLoadError);
    }

    #[test]
    fn refresh_failure_keeps_loaded_content_visible() {
        assert_eq!(load_view(true, true), LoadView::Ready);
    }

    #[test]
    fn initial_load_without_error_is_loading() {
        assert_eq!(load_view(false, false), LoadView::Loading);
    }
}
