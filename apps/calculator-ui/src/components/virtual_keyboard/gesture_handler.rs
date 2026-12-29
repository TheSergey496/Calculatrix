//! Centralised swipe navigation. Pure logic, no Dioxus imports, independently testable.
//!
//! ADR D6: swipe directions are ABSOLUTE destinations, never relative to the active mode.
//! ADR D16: a swipe whose destination is the already-active mode is ignored entirely.
//!
//! ## One coordinate system
//!
//! The single source of truth for the keyboard's position is *progress*: a signed magnitude in
//! `[0, 1]` along the locked axis, where `1` means the incoming panel has fully replaced the
//! outgoing one. Progress is derived from the finger displacement divided by the measured panel
//! extent, and it is rendered as a percentage of the track's own box (`translate(p * 100%)`).
//! Because the adjacent panel is parked exactly one extent off-screen, progress `1` lands it
//! pixel-exactly on the current panel's resting rect — so committing and resetting the track is
//! visually a no-op, on both axes, at any panel size. Dragging and settling use the same
//! progress value, so the handoff cannot jump.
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
/// intermediate move events).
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

/// The panel extent along a locked axis, used only to normalise finger pixels into progress.
#[must_use]
pub fn axis_extent(axis: SwipeAxis, width: f64, height: f64) -> f64 {
    if axis == SwipeAxis::Horizontal {
        width
    } else {
        height
    }
}

/// Normalised drag progress in `[0, 1]` along the live direction: `0` at the origin, `1` at a
/// full panel extent. Identical geometry on both axes; there is no partial-travel cap.
#[must_use]
pub fn drag_progress(
    axis: SwipeAxis,
    direction: SwipeDirection,
    dx: f64,
    dy: f64,
    current: KeyboardMode,
    width: f64,
    height: f64,
) -> f64 {
    if resolve_swipe(current, direction).is_none() {
        return 0.0;
    }
    let extent = axis_extent(axis, width, height).max(1.0);
    let along = along_axis(axis, dx, dy);
    let signed = match direction {
        SwipeDirection::Right | SwipeDirection::Down => along,
        SwipeDirection::Left | SwipeDirection::Up => -along,
    };
    (signed / extent).clamp(0.0, 1.0)
}

/// Render a progress value as the track's `translate` percentages. The track fills the viewport
/// and the adjacent panel sits exactly one extent off-screen, so `100%` is a pixel-exact swap on
/// both axes regardless of the measured size.
#[must_use]
pub fn track_percent(direction: SwipeDirection, progress: f64) -> (f64, f64) {
    let p = progress.clamp(0.0, 1.0) * 100.0;
    match direction {
        SwipeDirection::Right => (p, 0.0),
        SwipeDirection::Left => (-p, 0.0),
        SwipeDirection::Down => (0.0, p),
        SwipeDirection::Up => (0.0, -p),
    }
}

/// The progress a settle animates to: a full extent on commit, the exact origin on cancel.
#[must_use]
pub const fn settle_progress(commit: bool) -> f64 {
    if commit { 1.0 } else { 0.0 }
}

/// The live track translation in pixels. Kept for geometry reasoning and tests; rendering uses
/// [`track_percent`] so it never depends on a measured size being correct.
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
    let progress = drag_progress(axis, direction, dx, dy, current, width, height);
    let extent = axis_extent(axis, width, height);
    let (px, py) = track_percent(direction, progress);
    (px / 100.0 * extent, py / 100.0 * extent)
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
    if signed >= config.min_distance {
        resolve_swipe(current, direction)
    } else {
        None
    }
}

/// The settle target in pixels (test/geometry helper; rendering uses progress percentages).
#[must_use]
pub fn settle_translation(
    direction: SwipeDirection,
    width: f64,
    height: f64,
    commit: bool,
) -> (f64, f64) {
    let (px, py) = track_percent(direction, settle_progress(commit));
    (px / 100.0 * width, py / 100.0 * height)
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
        axis_extent, detect_swipe, direction_of, drag_commit, drag_progress, drag_translation,
        lock_axis, mode_for_swipe, resolve_swipe, settle_progress, settle_translation,
        track_percent,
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
        let (x, y) = drag_translation(
            SwipeAxis::Horizontal,
            SwipeDirection::Right,
            12.0,
            0.0,
            KeyboardMode::Basic,
            W,
            H,
        );
        assert!((x - 12.0).abs() < 1e-9 && y.abs() < 1e-9);
        let (x, y) = drag_translation(
            SwipeAxis::Horizontal,
            SwipeDirection::Right,
            200.0,
            0.0,
            KeyboardMode::Basic,
            W,
            H,
        );
        assert!((x - 200.0).abs() < 1e-9 && y.abs() < 1e-9);
        let (x, y) = drag_translation(
            SwipeAxis::Vertical,
            SwipeDirection::Up,
            0.0,
            -55.0,
            KeyboardMode::Basic,
            W,
            H,
        );
        assert!(x.abs() < 1e-9 && (y + 55.0).abs() < 1e-9);
    }

    #[test]
    fn drag_is_clamped_to_one_panel() {
        let (x, _) = drag_translation(
            SwipeAxis::Horizontal,
            SwipeDirection::Right,
            9999.0,
            0.0,
            KeyboardMode::Basic,
            W,
            H,
        );
        assert!((x - W).abs() < 1e-9);
        // Down targets Basic, so drag from a non-Basic mode (Down from Basic is the active mode
        // and is intentionally zero — see `drag_toward_the_active_mode_is_zero`).
        let (_, y) = drag_translation(
            SwipeAxis::Vertical,
            SwipeDirection::Down,
            0.0,
            9999.0,
            KeyboardMode::Calculus,
            W,
            H,
        );
        assert!((y - H).abs() < 1e-9);
    }

    #[test]
    fn reversing_the_drag_reverses_the_translation() {
        let forward = drag_translation(
            SwipeAxis::Horizontal,
            SwipeDirection::Right,
            80.0,
            0.0,
            KeyboardMode::Basic,
            W,
            H,
        );
        let back = drag_translation(
            SwipeAxis::Horizontal,
            SwipeDirection::Right,
            20.0,
            0.0,
            KeyboardMode::Basic,
            W,
            H,
        );
        assert!(back.0 < forward.0);
        let reversed = drag_translation(
            SwipeAxis::Horizontal,
            SwipeDirection::Left,
            -30.0,
            0.0,
            KeyboardMode::Basic,
            W,
            H,
        );
        assert!((reversed.0 + 30.0).abs() < 1e-9);
    }

    #[test]
    fn drag_toward_the_active_mode_is_zero() {
        let (x, y) = drag_translation(
            SwipeAxis::Vertical,
            SwipeDirection::Down,
            0.0,
            60.0,
            KeyboardMode::Basic,
            W,
            H,
        );
        assert_eq!((x, y), (0.0, 0.0));
    }

    #[test]
    fn release_far_enough_commits_to_the_absolute_destination() {
        let config = SwipeConfig::default();
        assert_eq!(
            drag_commit(
                SwipeDirection::Right,
                60.0,
                5.0,
                KeyboardMode::Basic,
                config
            ),
            Some(KeyboardMode::Equations)
        );
        assert_eq!(
            drag_commit(
                SwipeDirection::Left,
                -60.0,
                5.0,
                KeyboardMode::Basic,
                config
            ),
            Some(KeyboardMode::Calculus)
        );
        assert_eq!(
            drag_commit(SwipeDirection::Up, 5.0, -60.0, KeyboardMode::Basic, config),
            Some(KeyboardMode::Matrices)
        );
        assert_eq!(
            drag_commit(
                SwipeDirection::Down,
                0.0,
                60.0,
                KeyboardMode::Calculus,
                config
            ),
            Some(KeyboardMode::Basic)
        );
    }

    #[test]
    fn release_before_threshold_cancels() {
        let config = SwipeConfig::default();
        assert_eq!(
            drag_commit(
                SwipeDirection::Right,
                30.0,
                0.0,
                KeyboardMode::Basic,
                config
            ),
            None
        );
        assert_eq!(
            drag_commit(
                SwipeDirection::Right,
                -10.0,
                0.0,
                KeyboardMode::Basic,
                config
            ),
            None
        );
        assert_eq!(
            drag_commit(SwipeDirection::Right, 2.0, 0.0, KeyboardMode::Basic, config),
            None
        );
    }

    #[test]
    fn commit_never_selects_the_active_mode() {
        let config = SwipeConfig::default();
        assert_eq!(
            drag_commit(
                SwipeDirection::Down,
                0.0,
                200.0,
                KeyboardMode::Basic,
                config
            ),
            None
        );
    }

    #[test]
    fn settle_targets_full_extent_on_commit_and_origin_on_cancel() {
        assert_eq!(
            settle_translation(SwipeDirection::Right, W, H, true),
            (W, 0.0)
        );
        assert_eq!(
            settle_translation(SwipeDirection::Left, W, H, true),
            (-W, 0.0)
        );
        assert_eq!(
            settle_translation(SwipeDirection::Down, W, H, true),
            (0.0, H)
        );
        assert_eq!(
            settle_translation(SwipeDirection::Up, W, H, true),
            (0.0, -H)
        );
        for d in [
            SwipeDirection::Up,
            SwipeDirection::Down,
            SwipeDirection::Left,
            SwipeDirection::Right,
        ] {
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

    // ---- Full-travel continuity and the drag→settle handoff ------------------

    #[test]
    fn axis_extent_matches_the_rendered_travel_on_both_axes() {
        assert_eq!(axis_extent(SwipeAxis::Horizontal, W, H), W);
        assert_eq!(axis_extent(SwipeAxis::Vertical, W, H), H);
    }

    /// Vertical dragging follows the finger across the *entire* extent — no partial-travel cap.
    #[test]
    fn vertical_drag_follows_through_the_full_transition() {
        for fraction in [0.1, 0.3, 0.5, 0.8, 1.0] {
            let dy = fraction * H;
            let (_, y) = drag_translation(
                SwipeAxis::Vertical,
                SwipeDirection::Down,
                0.0,
                dy,
                KeyboardMode::Calculus,
                W,
                H,
            );
            assert!((y - dy).abs() < 1e-9, "down at {fraction}: {y} != {dy}");
            let progress = drag_progress(
                SwipeAxis::Vertical,
                SwipeDirection::Down,
                0.0,
                dy,
                KeyboardMode::Calculus,
                W,
                H,
            );
            assert!((progress - fraction).abs() < 1e-9);

            let (_, y) = drag_translation(
                SwipeAxis::Vertical,
                SwipeDirection::Up,
                0.0,
                -dy,
                KeyboardMode::Basic,
                W,
                H,
            );
            assert!((y + dy).abs() < 1e-9, "up at {fraction}: {y} != -{dy}");
            let progress = drag_progress(
                SwipeAxis::Vertical,
                SwipeDirection::Up,
                0.0,
                -dy,
                KeyboardMode::Basic,
                W,
                H,
            );
            assert!((progress - fraction).abs() < 1e-9);
        }
    }

    #[test]
    fn horizontal_and_vertical_progress_share_geometry() {
        let hx = drag_progress(
            SwipeAxis::Horizontal,
            SwipeDirection::Right,
            0.8 * W,
            0.0,
            KeyboardMode::Basic,
            W,
            H,
        );
        let vy = drag_progress(
            SwipeAxis::Vertical,
            SwipeDirection::Down,
            0.0,
            0.8 * H,
            KeyboardMode::Calculus,
            W,
            H,
        );
        assert!((hx - 0.8).abs() < 1e-9);
        assert!((vy - 0.8).abs() < 1e-9);
        assert!((hx - vy).abs() < 1e-9);
    }

    /// A full extent renders as exactly 100% on the moving axis for every direction, so the
    /// incoming panel lands pixel-exactly on the outgoing panel's resting rect at any size.
    #[test]
    fn full_progress_is_one_hundred_percent_on_every_axis() {
        assert_eq!(track_percent(SwipeDirection::Right, 1.0), (100.0, 0.0));
        assert_eq!(track_percent(SwipeDirection::Left, 1.0), (-100.0, 0.0));
        assert_eq!(track_percent(SwipeDirection::Down, 1.0), (0.0, 100.0));
        assert_eq!(track_percent(SwipeDirection::Up, 1.0), (0.0, -100.0));
        for d in [
            SwipeDirection::Up,
            SwipeDirection::Down,
            SwipeDirection::Left,
            SwipeDirection::Right,
        ] {
            assert_eq!(track_percent(d, 0.0), (0.0, 0.0));
            assert_eq!(track_percent(d, settle_progress(false)), (0.0, 0.0));
            let (x, y) = track_percent(d, settle_progress(true));
            assert!((x.abs() + y.abs() - 100.0).abs() < 1e-9);
        }
    }

    /// Rendering is independent of the measured extent: the same progress gives the same
    /// percentages whatever the panel size, so a stale measurement cannot short-stop the panel.
    #[test]
    fn rendered_percent_is_independent_of_measured_size() {
        for (w, h) in [(360.0, 280.0), (412.0, 915.0), (1024.0, 600.0)] {
            let p = drag_progress(
                SwipeAxis::Vertical,
                SwipeDirection::Down,
                0.0,
                0.62 * h,
                KeyboardMode::Calculus,
                w,
                h,
            );
            assert!((p - 0.62).abs() < 1e-9);
            let (x, y) = track_percent(SwipeDirection::Down, p);
            assert!(x.abs() < 1e-9 && (y - 62.0).abs() < 1e-9);
        }
    }

    /// The settle continues from the painted drag progress to the target — the remaining
    /// distance only, never a reset to a fixed frame.
    #[test]
    fn settle_handoff_targets_remaining_distance_from_current_position() {
        let from = drag_progress(
            SwipeAxis::Vertical,
            SwipeDirection::Down,
            0.0,
            0.8 * H,
            KeyboardMode::Calculus,
            W,
            H,
        );
        let commit_target = settle_progress(true);
        assert!(commit_target > from);
        assert!((commit_target - from - 0.2).abs() < 1e-9);
        let cancel_target = settle_progress(false);
        assert!(cancel_target < from);
        assert_eq!(cancel_target, 0.0);
    }

    #[test]
    fn vertical_reversal_is_continuous() {
        let forward = drag_translation(
            SwipeAxis::Vertical,
            SwipeDirection::Down,
            0.0,
            120.0,
            KeyboardMode::Calculus,
            W,
            H,
        );
        let back = drag_translation(
            SwipeAxis::Vertical,
            SwipeDirection::Down,
            0.0,
            40.0,
            KeyboardMode::Calculus,
            W,
            H,
        );
        assert!(back.1 < forward.1);
        let reversed = drag_translation(
            SwipeAxis::Vertical,
            SwipeDirection::Up,
            0.0,
            -60.0,
            KeyboardMode::Calculus,
            W,
            H,
        );
        assert!((reversed.1 + 60.0).abs() < 1e-9);
    }
}
