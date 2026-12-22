//! Platform differences, isolated so no other module needs a `cfg` check.

/// Desktop builds accept a physical keyboard; Android uses the virtual keyboard only.
/// Focusing an element on Android would raise the soft keyboard, which we do not want.
pub const HAS_PHYSICAL_KEYBOARD: bool = !cfg!(target_os = "android");
