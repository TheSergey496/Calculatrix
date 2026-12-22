//! Centralised application configuration. Hard-coded defaults; a later phase adds a Settings
//! screen and persistence. Every consumer reads from this one type.

use crate::themes::Theme;
use calc_application::Precision;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum KeyboardSize {
    Small,
    Medium,
    Large,
}

#[allow(dead_code)]
impl KeyboardSize {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Small => "kb-small",
            Self::Medium => "kb-medium",
            Self::Large => "kb-large",
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Small => "Small",
            Self::Medium => "Medium",
            Self::Large => "Large",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppSettings {
    pub theme: Theme,
    pub history_limit: usize,
    pub keyboard_size: KeyboardSize,
    /// Decimal places every result is rounded to. Shown, stored, chained and copied values
    /// are all this same rounded number.
    pub precision: Precision,
}

pub const DEFAULTS: AppSettings = AppSettings {
    theme: Theme::System,
    history_limit: 200,
    keyboard_size: KeyboardSize::Medium,
    precision: Precision::DEFAULT,
};

impl Default for AppSettings {
    fn default() -> Self {
        DEFAULTS
    }
}

#[cfg(test)]
mod tests {
    use super::{AppSettings, DEFAULTS, KeyboardSize};
    use crate::themes::Theme;
    use calc_application::Precision;

    #[test]
    fn defaults_preserve_the_phase_one_appearance() {
        let settings = AppSettings::default();
        assert_eq!(settings, DEFAULTS);
        assert_eq!(settings.theme, Theme::System);
        assert_eq!(settings.keyboard_size, KeyboardSize::Medium);
        assert_eq!(settings.history_limit, 200);
        assert_eq!(settings.precision.decimals(), 10);
    }

    #[test]
    fn defaults_are_valid() {
        const { assert!(DEFAULTS.history_limit > 0) };
        assert!(DEFAULTS.precision.decimals() <= Precision::MAX_DECIMALS);
        assert!(KeyboardSize::ALL.contains(&DEFAULTS.keyboard_size));
    }

    #[test]
    fn keyboard_size_slugs_and_labels_are_distinct() {
        for (index, size) in KeyboardSize::ALL.into_iter().enumerate() {
            assert_ne!(size.slug(), "");
            assert_ne!(size.label(), "");
            for other in KeyboardSize::ALL.into_iter().skip(index + 1) {
                assert_ne!(size.slug(), other.slug());
                assert_ne!(size.label(), other.label());
            }
        }
    }
}
