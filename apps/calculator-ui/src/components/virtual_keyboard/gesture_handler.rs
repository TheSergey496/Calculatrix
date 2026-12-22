//! Centralised swipe navigation. Pure logic, no Dioxus imports, independently testable.
//!
//! ADR D6: swipe directions are ABSOLUTE destinations. The mapping never consults the
//! currently active mode, so there is no circular or sequential navigation anywhere.
//!
//! ```text
//!               BASIC
//!                 ^  swipe DOWN
//!                 |
//! EQUATIONS <- ACTIVE -> CALCULUS     swipe RIGHT -> EQUATIONS, swipe LEFT -> CALCULUS
//!                 |
//!                 v  swipe UP
//!              MATRICES
//! ```

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardMode {
    Basic,
    Equations,
    Calculus,
    Matrices,
}

impl KeyboardMode {
    pub const ALL: [Self; 4] = [Self::Basic, Self::Equations, Self::Calculus, Self::Matrices];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Basic => "Basic",
            Self::Equations => "Equations",
            Self::Calculus => "Calculus",
            Self::Matrices => "Matrices",
        }
    }

    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Basic => "basic",
            Self::Equations => "equations",
            Self::Calculus => "calculus",
            Self::Matrices => "matrices",
        }
    }

    /// Only Basic has implemented mathematics in Phase One.
    #[must_use]
    pub const fn available(self) -> bool {
        matches!(self, Self::Basic)
    }

    #[must_use]
    pub const fn phase(self) -> &'static str {
        match self {
            Self::Basic => "P1",
            Self::Equations | Self::Matrices => "P3",
            Self::Calculus => "P4",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwipeDirection {
    Up,
    Down,
    Left,
    Right,
}

/// The single source of truth for navigation. Independent of the active mode by construction.
#[must_use]
pub const fn mode_for_swipe(direction: SwipeDirection) -> KeyboardMode {
    match direction {
        SwipeDirection::Down => KeyboardMode::Basic,
        SwipeDirection::Right => KeyboardMode::Equations,
        SwipeDirection::Left => KeyboardMode::Calculus,
        SwipeDirection::Up => KeyboardMode::Matrices,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwipeConfig {
    /// Minimum travel in CSS pixels before a gesture counts as a swipe rather than a tap.
    pub min_distance: f64,
    /// How much the dominant axis must exceed the other; rejects ambiguous diagonals.
    pub axis_ratio: f64,
}

impl Default for SwipeConfig {
    fn default() -> Self {
        Self {
            min_distance: 48.0,
            axis_ratio: 1.5,
        }
    }
}

/// Classifies a pointer displacement. Screen coordinates grow downward, so a positive `dy`
/// is a downward swipe.
#[must_use]
pub fn detect_swipe(dx: f64, dy: f64, config: SwipeConfig) -> Option<SwipeDirection> {
    let horizontal = dx.abs();
    let vertical = dy.abs();
    if horizontal.max(vertical) < config.min_distance {
        return None;
    }
    if horizontal >= vertical * config.axis_ratio {
        return Some(if dx > 0.0 {
            SwipeDirection::Right
        } else {
            SwipeDirection::Left
        });
    }
    if vertical >= horizontal * config.axis_ratio {
        return Some(if dy > 0.0 {
            SwipeDirection::Down
        } else {
            SwipeDirection::Up
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{KeyboardMode, SwipeConfig, SwipeDirection, detect_swipe, mode_for_swipe};

    /// The core product requirement: every direction yields the same destination from
    /// every starting mode.
    #[test]
    fn swipe_destinations_are_absolute_from_every_mode() {
        let expected = [
            (SwipeDirection::Down, KeyboardMode::Basic),
            (SwipeDirection::Right, KeyboardMode::Equations),
            (SwipeDirection::Left, KeyboardMode::Calculus),
            (SwipeDirection::Up, KeyboardMode::Matrices),
        ];
        for _start in KeyboardMode::ALL {
            for (direction, destination) in expected {
                assert_eq!(mode_for_swipe(direction), destination);
            }
        }
    }

    #[test]
    fn repeated_swipes_in_one_direction_do_not_advance() {
        let mut mode;
        for _ in 0..5 {
            mode = mode_for_swipe(SwipeDirection::Right);
            assert_eq!(mode, KeyboardMode::Equations);
        }
    }

    #[test]
    fn all_four_modes_are_reachable_by_one_swipe() {
        let reached: Vec<KeyboardMode> = [
            SwipeDirection::Down,
            SwipeDirection::Right,
            SwipeDirection::Left,
            SwipeDirection::Up,
        ]
        .into_iter()
        .map(mode_for_swipe)
        .collect();
        for mode in KeyboardMode::ALL {
            assert!(reached.contains(&mode), "{mode:?} is unreachable");
        }
    }

    #[test]
    fn taps_and_jitter_are_not_swipes() {
        let config = SwipeConfig::default();
        assert_eq!(detect_swipe(0.0, 0.0, config), None);
        assert_eq!(detect_swipe(10.0, 8.0, config), None);
        assert_eq!(detect_swipe(47.0, 0.0, config), None);
        assert_eq!(detect_swipe(-40.0, -30.0, config), None);
    }

    #[test]
    fn ambiguous_diagonals_are_rejected() {
        let config = SwipeConfig::default();
        assert_eq!(detect_swipe(100.0, 90.0, config), None);
        assert_eq!(detect_swipe(-90.0, 100.0, config), None);
    }

    #[test]
    fn dominant_axis_wins_and_sign_selects_direction() {
        let config = SwipeConfig::default();
        assert_eq!(detect_swipe(48.0, 0.0, config), Some(SwipeDirection::Right));
        assert_eq!(
            detect_swipe(-150.0, 0.0, config),
            Some(SwipeDirection::Left)
        );
        assert_eq!(detect_swipe(0.0, 120.0, config), Some(SwipeDirection::Down));
        assert_eq!(detect_swipe(0.0, -120.0, config), Some(SwipeDirection::Up));
        assert_eq!(
            detect_swipe(100.0, 60.0, config),
            Some(SwipeDirection::Right)
        );
        assert_eq!(
            detect_swipe(60.0, 100.0, config),
            Some(SwipeDirection::Down)
        );
    }

    #[test]
    fn thresholds_are_configurable() {
        let config = SwipeConfig {
            min_distance: 10.0,
            axis_ratio: 1.0,
        };
        assert_eq!(detect_swipe(12.0, 0.0, config), Some(SwipeDirection::Right));
    }

    #[test]
    fn only_basic_is_implemented_in_phase_one() {
        assert!(KeyboardMode::Basic.available());
        for mode in [
            KeyboardMode::Equations,
            KeyboardMode::Calculus,
            KeyboardMode::Matrices,
        ] {
            assert!(!mode.available());
        }
    }
}
