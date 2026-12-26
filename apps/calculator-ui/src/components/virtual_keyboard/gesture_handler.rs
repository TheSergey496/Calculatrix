//! Centralised swipe navigation. Pure logic, no Dioxus imports, independently testable.
//!
//! ADR D6: swipe directions are ABSOLUTE destinations, never relative to the active mode.
//! ADR D16: a swipe whose destination is the already-active mode is ignored entirely.
//!
//! ```text
//!               BASIC          swipe DOWN  pulls Basic in from the top
//!                 |
//! EQUATIONS -- ACTIVE -- CALCULUS   swipe RIGHT pulls Equations in from the left
//!                 |
//!              MATRICES        swipe UP    pulls Matrices in from the bottom
//! ```

/// How far the pointer must travel before the drag axis locks. Small, so a deliberate drag is
/// recognised quickly; committing uses the larger `SwipeConfig` threshold.
pub const AXIS_LOCK_PX: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardMode {
    Basic,
    Equations,
    Calculus,
    Matrices,
}

impl KeyboardMode {
    #[allow(dead_code)]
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

    #[must_use]
    pub const fn glyph(self) -> &'static str {
        match self {
            Self::Basic => "\u{2193}",
            Self::Equations => "\u{2192}",
            Self::Calculus => "\u{2190}",
            Self::Matrices => "\u{2191}",
        }
    }

    /// Modes with live mathematics. Phase Two brings Calculus online alongside Basic.
    #[allow(dead_code)]
    #[must_use]
    pub const fn available(self) -> bool {
        matches!(self, Self::Basic | Self::Calculus)
    }

    #[allow(dead_code)]
    #[must_use]
    pub const fn phase(self) -> &'static str {
        match self {
            Self::Basic => "P1",
            Self::Calculus => "P2",
            Self::Equations => "P2.5",
            Self::Matrices => "P3",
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwipeAxis {
    Horizontal,
    Vertical,
}

/// The single source of truth for navigation.
#[must_use]
pub const fn mode_for_swipe(direction: SwipeDirection) -> KeyboardMode {
    match direction {
        SwipeDirection::Down => KeyboardMode::Basic,
        SwipeDirection::Right => KeyboardMode::Equations,
        SwipeDirection::Left => KeyboardMode::Calculus,
        SwipeDirection::Up => KeyboardMode::Matrices,
    }
}

/// Absolute destination, unless the swipe points at the already-active mode — then the gesture
/// is ignored (no transition, no duplicate panel, no mode change).
#[must_use]
pub fn resolve_swipe(current: KeyboardMode, direction: SwipeDirection) -> Option<KeyboardMode> {
    let destination = mode_for_swipe(direction);
    if destination == current {
        None
    } else {
        Some(destination)
    }
}

/// Which axis a displacement belongs to, once it is large enough to tell.
#[must_use]
pub fn lock_axis(dx: f64, dy: f64) -> Option<SwipeAxis> {
    let horizontal = dx.abs();
    let vertical = dy.abs();
    if horizontal.max(vertical) < AXIS_LOCK_PX {
        return None;
    }
    Some(if horizontal >= vertical {
        SwipeAxis::Horizontal
    } else {
        SwipeAxis::Vertical
    })
}

#[must_use]
pub const fn direction_of(axis: SwipeAxis, dx: f64, dy: f64) -> Option<SwipeDirection> {
    match axis {
        SwipeAxis::Horizontal => {
            if dx > 0.0 {
                Some(SwipeDirection::Right)
            } else if dx < 0.0 {
                Some(SwipeDirection::Left)
            } else {
                None
            }
        }
        SwipeAxis::Vertical => {
            if dy > 0.0 {
                Some(SwipeDirection::Down)
            } else if dy < 0.0 {
                Some(SwipeDirection::Up)
            } else {
                None
            }
        }
    }
}

/// Continuation animation for the panel that has just become active.
#[must_use]
pub const fn settle_class(direction: SwipeDirection) -> &'static str {
    match direction {
        SwipeDirection::Right => "settle-from-left",
        SwipeDirection::Left => "settle-from-right",
        SwipeDirection::Down => "settle-from-top",
        SwipeDirection::Up => "settle-from-bottom",
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwipeConfig {
    pub min_distance: f64,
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

/// Recognise a swipe from a net displacement (used on release for a fast flick with no
/// intermediate move events). Requires a dominant axis and a deliberate distance.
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

/// Whether a displacement is a deliberate swipe along an already-locked direction: the travel
/// along that axis must reach the commit distance and dominate the perpendicular travel. The
/// direction is frozen by the caller, so this never re-selects an axis mid-gesture.
#[must_use]
pub fn deliberate_swipe(
    direction: SwipeDirection,
    dx: f64,
    dy: f64,
    config: SwipeConfig,
) -> bool {
    let (along, across) = match direction {
        SwipeDirection::Left | SwipeDirection::Right => (dx.abs(), dy.abs()),
        SwipeDirection::Up | SwipeDirection::Down => (dy.abs(), dx.abs()),
    };
    along >= config.min_distance && along >= across * config.axis_ratio
}

#[cfg(test)]
mod tests {
    use super::{
        KeyboardMode, SwipeAxis, SwipeConfig, SwipeDirection, deliberate_swipe, detect_swipe,
        direction_of, lock_axis, mode_for_swipe, resolve_swipe, settle_class,
    };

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
        for _ in 0..5 {
            assert_eq!(
                mode_for_swipe(SwipeDirection::Right),
                KeyboardMode::Equations
            );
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
    fn swipe_to_the_active_mode_is_ignored_from_every_mode() {
        let same = [
            (KeyboardMode::Basic, SwipeDirection::Down),
            (KeyboardMode::Equations, SwipeDirection::Right),
            (KeyboardMode::Calculus, SwipeDirection::Left),
            (KeyboardMode::Matrices, SwipeDirection::Up),
        ];
        for (mode, direction) in same {
            assert_eq!(resolve_swipe(mode, direction), None);
        }
    }

    #[test]
    fn other_swipes_still_map_absolutely() {
        for start in KeyboardMode::ALL {
            for (direction, destination) in [
                (SwipeDirection::Down, KeyboardMode::Basic),
                (SwipeDirection::Right, KeyboardMode::Equations),
                (SwipeDirection::Left, KeyboardMode::Calculus),
                (SwipeDirection::Up, KeyboardMode::Matrices),
            ] {
                let expected = if destination == start {
                    None
                } else {
                    Some(destination)
                };
                assert_eq!(resolve_swipe(start, direction), expected);
            }
        }
    }

    #[test]
    fn axis_locks_only_after_enough_travel_and_picks_the_dominant_axis() {
        assert_eq!(lock_axis(3.0, 2.0), None);
        assert_eq!(lock_axis(9.0, 2.0), Some(SwipeAxis::Horizontal));
        assert_eq!(lock_axis(2.0, -9.0), Some(SwipeAxis::Vertical));
        assert_eq!(lock_axis(-40.0, 5.0), Some(SwipeAxis::Horizontal));
    }

    #[test]
    fn locked_axis_reports_the_live_destination() {
        assert_eq!(
            mode_for_swipe(direction_of(SwipeAxis::Horizontal, 30.0, 0.0).unwrap()),
            KeyboardMode::Equations
        );
        assert_eq!(
            mode_for_swipe(direction_of(SwipeAxis::Horizontal, -30.0, 0.0).unwrap()),
            KeyboardMode::Calculus
        );
        assert_eq!(
            mode_for_swipe(direction_of(SwipeAxis::Vertical, 0.0, 30.0).unwrap()),
            KeyboardMode::Basic
        );
        assert_eq!(
            mode_for_swipe(direction_of(SwipeAxis::Vertical, 0.0, -30.0).unwrap()),
            KeyboardMode::Matrices
        );
    }

    #[test]
    fn settle_animation_matches_the_swipe_edge() {
        assert_eq!(settle_class(SwipeDirection::Right), "settle-from-left");
        assert_eq!(settle_class(SwipeDirection::Left), "settle-from-right");
        assert_eq!(settle_class(SwipeDirection::Down), "settle-from-top");
        assert_eq!(settle_class(SwipeDirection::Up), "settle-from-bottom");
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
    }

    #[test]
    fn deliberate_swipe_checks_the_locked_axis_only() {
        let config = SwipeConfig::default();
        // Locked right: needs >= 48px horizontally and dominance over vertical travel.
        assert!(deliberate_swipe(SwipeDirection::Right, 60.0, 10.0, config));
        assert!(!deliberate_swipe(SwipeDirection::Right, 30.0, 0.0, config));
        assert!(!deliberate_swipe(SwipeDirection::Right, 60.0, 50.0, config));
        // A vertical drift cannot commit a horizontally locked gesture.
        assert!(!deliberate_swipe(SwipeDirection::Right, 0.0, 120.0, config));
        assert!(deliberate_swipe(SwipeDirection::Up, 5.0, -80.0, config));
        assert!(deliberate_swipe(SwipeDirection::Down, 0.0, 90.0, config));
        assert!(!deliberate_swipe(SwipeDirection::Left, 20.0, 0.0, config));
    }

    #[test]
    fn glyphs_identify_the_swipe_that_reaches_each_mode() {
        for (direction, glyph) in [
            (SwipeDirection::Down, "\u{2193}"),
            (SwipeDirection::Right, "\u{2192}"),
            (SwipeDirection::Left, "\u{2190}"),
            (SwipeDirection::Up, "\u{2191}"),
        ] {
            assert_eq!(mode_for_swipe(direction).glyph(), glyph);
        }
    }

    #[test]
    fn basic_and_calculus_are_live_in_phase_two() {
        assert!(KeyboardMode::Basic.available());
        assert!(KeyboardMode::Calculus.available());
        for mode in [KeyboardMode::Equations, KeyboardMode::Matrices] {
            assert!(!mode.available());
        }
    }
}