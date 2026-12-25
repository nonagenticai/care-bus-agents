//! Serde `default` helpers shared across the crate.

pub(crate) fn yes() -> bool {
    true
}

/// An absent optional field: `None`.
pub(crate) fn none<T>() -> Option<T> {
    None
}
