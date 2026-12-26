//! Centralised swipe navigation. Pure logic, no Dioxus imports, independently testable.
//!
//! ADR D6: swipe directions are ABSOLUTE destinations, never relative to the active mode.
//! ADR D16: a swipe whose destination is the already-active mode is ignored entirely.
//!
//! The keyboard is a *controlled drag*: the live displacement translates the panel track, the
//! adjacent panel is revealed progressively, and release either commits (animate the remaining
//! distance) or cancels (animate back to the origin). Nothing here triggers a fixed-duration
//! animation on recognition; the drag itself is the animation progress.
//!
//! ```text
//!               BASIC          swipe DOWN  pulls Basic in from the top
//!                 |
//! EQUATIONS -- ACTIVE -- CALCULUS   swipe RIGHT pulls Equations in from the left
//!                 |
//!              MATRICES        swipe UP    pulls Matrices in from the bottom
//! ```

/// How far the pointer must travel before the drag axis locks.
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

    /// Modes with live mathematics.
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

/// Absolute destination, unless the swipe points at the already-active mode.
#[must_use]
pub fn resolve_swipe(current: KeyboardMode, direction: SwipeDirection) -> Option<KeyboardMode> {
    let destination = mode_for_swipe(direction);
    if destination == current { None } else { Some(destination) }
}

/// Which axis a displacement belongs to, once it is large enough to tell.
#[must_use]
pub fn lock_axis(dx: f64, dy: f64) -> Option<SwipeAxis> {
    let horizontal = dx.abs();
    let vertical = dy.abs();
    if horizontal.max(vertical) < AXIS_LOCK_PX {
        return None;
    }
    Some(if horizontal >= vertical { SwipeAxis::Horizontal } else { SwipeAxis::Vertical })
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwipeConfig {
    pub min_distance: f64,
    pub axis_ratio: f64,
}

impl Default for SwipeConfig {
    fn default() -> Self {
        Self { min_distance: 48.0, axis_ratio: 1.5 }
    }
}

/// Recognise a swipe from a net displacement (used on release for a fast flick with no
/// intermediate move events).
#[must_use]
pub fn detect_swipe(dx: f64, dy: f64, config: SwipeConfig) -> Option<SwipeDirection> {
    let horizontal = dx.abs();
    let vertical = dy.abs();
    if horizontal.max(vertical) < config.min_distance {
        return None;
    }
    if horizontal >= vertical * config.axis_ratio {
        return Some(if dx > 0.0 { SwipeDirection::Right } else { SwipeDirection::Left });
    }
    if vertical >= horizontal * config.axis_ratio {
        return Some(if dy > 0.0 { SwipeDirection::Down } else { SwipeDirection::Up });
    }
    None
}

/// The signed displacement along a locked axis.
#[must_use]
pub const fn along_axis(axis: SwipeAxis, dx: f64, dy: f64) -> f64 {
    match axis {
        SwipeAxis::Horizontal => dx,
        SwipeAxis::Vertical => dy,
    }
}

const fn axis_of(direction: SwipeDirection) -> SwipeAxis {
    match direction {
        SwipeDirection::Left | SwipeDirection::Right => SwipeAxis::Horizontal,
        SwipeDirection::Up | SwipeDirection::Down => SwipeAxis::Vertical,
    }
}

/// The live track translation for a drag: the actual finger displacement along the locked axis,
/// clamped to one panel extent. Zero when the drag points at the already-active mode (you cannot
/// drag a panel toward itself). Reversing the displacement reverses the translation.
#[must_use]
pub fn drag_translation(
    axis: SwipeAxis,
    direction: SwipeDirection,
    dx: f64,
    dy: f64,
    current: KeyboardMode,
    width: f64,
    height: f64,
) -> (f64, f64) {
    if resolve_swipe(current, direction).is_none() {
        return (0.0, 0.0);
    }
    let extent = if axis == SwipeAxis::Horizontal { width } else { height };
    let along = along_axis(axis, dx, dy).clamp(-extent, extent);
    if axis == SwipeAxis::Horizontal { (along, 0.0) } else { (0.0, along) }
}

/// Whether releasing the drag commits a transition: the displacement *in the live direction*
/// reaches the commit distance. The axis is already locked, so perpendicular drift cannot veto.
#[must_use]
pub fn drag_commit(
    direction: SwipeDirection,
    dx: f64,
    dy: f64,
    current: KeyboardMode,
    config: SwipeConfig,
) -> Option<KeyboardMode> {
    let along = along_axis(axis_of(direction), dx, dy);
    let signed = match direction {
        SwipeDirection::Right | SwipeDirection::Down => along,
        SwipeDirection::Left | SwipeDirection::Up => -along,
    };
    if signed >= config.min_distance { resolve_swipe(current, direction) } else { None }
}

/// The track translation a settle animation targets: the full panel extent on commit, or the
/// exact origin on cancel.
#[must_use]
pub const fn settle_translation(
    direction: SwipeDirection,
    width: f64,
    height: f64,
    commit: bool,
) -> (f64, f64) {
    if !commit {
        return (0.0, 0.0);
    }
    match direction {
        SwipeDirection::Right => (width, 0.0),
        SwipeDirection::Left => (-width, 0.0),
        SwipeDirection::Down => (0.0, height),
        SwipeDirection::Up => (0.0, -height),
    }
}

/// The placement class of the adjacent panel being revealed (the edge it slides in from).
#[must_use]
pub const fn adjacent_class(direction: SwipeDirection) -> &'static str {
    match direction {
        SwipeDirection::Right => "from-left",
        SwipeDirection::Left => "from-right",
        SwipeDirection::Down => "from-top",
        SwipeDirection::Up => "from-bottom",
    }
}

#[cfg(test)]
mod tests {
    use super::{
        KeyboardMode, SwipeAxis, SwipeConfig, SwipeDirection, adjacent_class, along_axis,
        detect_swipe, direction_of, drag_commit, drag_translation, lock_axis, mode_for_swipe,
        resolve_swipe, settle_translation,
    };

    const W: f64 = 360.0;
    const H: f64 = 280.0;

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
    fn axis_locks_only_after_enough_travel() {
        assert_eq!(lock_axis(3.0, 2.0), None);
        assert_eq!(lock_axis(9.0, 2.0), Some(SwipeAxis::Horizontal));
        assert_eq!(lock_axis(2.0, -9.0), Some(SwipeAxis::Vertical));
    }

    #[test]
    fn drag_follows_the_finger_continuously() {
        // Slow and fast drags both map displacement directly to translation.
        let (x, y) = drag_translation(SwipeAxis::Horizontal, SwipeDirection::Right, 12.0, 0.0, KeyboardMode::Basic, W, H);
        assert_eq!((x, y), (12.0, 0.0));
        let (x, y) = drag_translation(SwipeAxis::Horizontal, SwipeDirection::Right, 200.0, 0.0, KeyboardMode::Basic, W, H);
        assert_eq!((x, y), (200.0, 0.0));
        let (x, y) = drag_translation(SwipeAxis::Vertical, SwipeDirection::Up, 0.0, -55.0, KeyboardMode::Basic, W, H);
        assert_eq!((x, y), (0.0, -55.0));
    }

    #[test]
    fn drag_is_clamped_to_one_panel() {
        let (x, _) = drag_translation(SwipeAxis::Horizontal, SwipeDirection::Right, 9999.0, 0.0, KeyboardMode::Basic, W, H);
        assert_eq!(x, W);
        let (_, y) = drag_translation(SwipeAxis::Vertical, SwipeDirection::Down, 0.0, 9999.0, KeyboardMode::Basic, W, H);
        assert_eq!(y, H);
    }

    #[test]
    fn reversing_the_drag_reverses_the_translation() {
        let forward = drag_translation(SwipeAxis::Horizontal, SwipeDirection::Right, 80.0, 0.0, KeyboardMode::Basic, W, H);
        let back = drag_translation(SwipeAxis::Horizontal, SwipeDirection::Right, 20.0, 0.0, KeyboardMode::Basic, W, H);
        assert!(back.0 < forward.0);
        // Crossing the origin flips the live direction and reveals the other neighbour.
        let reversed = drag_translation(SwipeAxis::Horizontal, SwipeDirection::Left, -30.0, 0.0, KeyboardMode::Basic, W, H);
        assert_eq!(reversed.0, -30.0);
    }

    #[test]
    fn drag_toward_the_active_mode_is_zero() {
        let (x, y) = drag_translation(SwipeAxis::Vertical, SwipeDirection::Down, 0.0, 60.0, KeyboardMode::Basic, W, H);
        assert_eq!((x, y), (0.0, 0.0));
    }

    #[test]
    fn release_far_enough_commits_to_the_absolute_destination() {
        let config = SwipeConfig::default();
        assert_eq!(drag_commit(SwipeDirection::Right, 60.0, 5.0, KeyboardMode::Basic, config), Some(KeyboardMode::Equations));
        assert_eq!(drag_commit(SwipeDirection::Left, -60.0, 5.0, KeyboardMode::Basic, config), Some(KeyboardMode::Calculus));
        assert_eq!(drag_commit(SwipeDirection::Up, 5.0, -60.0, KeyboardMode::Basic, config), Some(KeyboardMode::Matrices));
        assert_eq!(drag_commit(SwipeDirection::Down, 0.0, 60.0, KeyboardMode::Calculus, config), Some(KeyboardMode::Basic));
    }

    #[test]
    fn release_before_threshold_cancels() {
        let config = SwipeConfig::default();
        assert_eq!(drag_commit(SwipeDirection::Right, 30.0, 0.0, KeyboardMode::Basic, config), None);
        assert_eq!(drag_commit(SwipeDirection::Right, -10.0, 0.0, KeyboardMode::Basic, config), None);
        // Returning close to the origin cancels completely.
        assert_eq!(drag_commit(SwipeDirection::Right, 2.0, 0.0, KeyboardMode::Basic, config), None);
    }

    #[test]
    fn commit_never_selects_the_active_mode() {
        let config = SwipeConfig::default();
        assert_eq!(drag_commit(SwipeDirection::Down, 0.0, 200.0, KeyboardMode::Basic, config), None);
    }

    #[test]
    fn settle_targets_full_extent_on_commit_and_origin_on_cancel() {
        assert_eq!(settle_translation(SwipeDirection::Right, W, H, true), (W, 0.0));
        assert_eq!(settle_translation(SwipeDirection::Left, W, H, true), (-W, 0.0));
        assert_eq!(settle_translation(SwipeDirection::Down, W, H, true), (0.0, H));
        assert_eq!(settle_translation(SwipeDirection::Up, W, H, true), (0.0, -H));
        for d in [SwipeDirection::Up, SwipeDirection::Down, SwipeDirection::Left, SwipeDirection::Right] {
            assert_eq!(settle_translation(d, W, H, false), (0.0, 0.0));
        }
    }

    #[test]
    fn adjacent_panel_enters_from_the_correct_edge() {
        assert_eq!(adjacent_class(SwipeDirection::Right), "from-left");
        assert_eq!(adjacent_class(SwipeDirection::Left), "from-right");
        assert_eq!(adjacent_class(SwipeDirection::Down), "from-top");
        assert_eq!(adjacent_class(SwipeDirection::Up), "from-bottom");
    }

    #[test]
    fn taps_and_jitter_are_not_swipes() {
        let config = SwipeConfig::default();
        assert_eq!(detect_swipe(0.0, 0.0, config), None);
        assert_eq!(detect_swipe(10.0, 8.0, config), None);
        assert_eq!(detect_swipe(47.0, 0.0, config), None);
    }

    #[test]
    fn along_axis_selects_the_locked_component() {
        assert_eq!(along_axis(SwipeAxis::Horizontal, 30.0, 90.0), 30.0);
        assert_eq!(along_axis(SwipeAxis::Vertical, 30.0, 90.0), 90.0);
    }

    #[test]
    fn locked_axis_reports_the_live_destination() {
        assert_eq!(mode_for_swipe(direction_of(SwipeAxis::Horizontal, 30.0, 0.0).unwrap()), KeyboardMode::Equations);
        assert_eq!(mode_for_swipe(direction_of(SwipeAxis::Horizontal, -30.0, 0.0).unwrap()), KeyboardMode::Calculus);
        assert_eq!(mode_for_swipe(direction_of(SwipeAxis::Vertical, 0.0, 30.0).unwrap()), KeyboardMode::Basic);
        assert_eq!(mode_for_swipe(direction_of(SwipeAxis::Vertical, 0.0, -30.0).unwrap()), KeyboardMode::Matrices);
    }
}