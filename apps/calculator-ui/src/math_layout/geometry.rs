//! Shared geometry types: the coordinate vocabulary the whole engine emits and the renderer,
//! caret placement and touch hit-testing consume. Everything is in one coordinate system
//! (origin at the layout's top-left, y grows down), so the three consumers cannot disagree.

use calc_application::{Span, TokenClass};

/// An axis-aligned rectangle in layout units (origin at the layout's top-left, y grows down).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    #[must_use]
    pub const fn at(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    #[must_use]
    pub const fn shifted(self, dx: f64, dy: f64) -> Self {
        Self::at(self.x + dx, self.y + dy, self.width, self.height)
    }

    #[must_use]
    pub fn contains(self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.width && y >= self.y && y <= self.y + self.height
    }

    #[must_use]
    pub const fn scaled(self, s: f64) -> Self {
        Self::at(self.x * s, self.y * s, self.width * s, self.height * s)
    }
}

/// What a tap on a region does. Both map onto the existing application-layer cursor API, so
/// the UI stays free of cursor logic: `AfterSymbol` goes through `cursor_after_symbol` (the
/// documented "tap places the caret after the symbol" rule, including structure edges), and
/// `Offset` is a plain interior insertion offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitAction {
    AfterSymbol(Span),
    Offset(usize),
}

/// A tappable region with nested, higher-priority regions. Rendering positions and hit
/// regions are produced together from the same boxes, so they can never diverge.
#[derive(Clone, Debug, PartialEq)]
pub struct HitRegion {
    pub rect: Rect,
    pub action: HitAction,
    pub children: Vec<HitRegion>,
}

impl HitRegion {
    #[must_use]
    pub fn hit_test(&self, x: f64, y: f64) -> Option<HitAction> {
        if !self.rect.contains(x, y) {
            return None;
        }
        for child in self.children.iter().rev() {
            if let Some(action) = child.hit_test(x, y) {
                return Some(action);
            }
        }
        Some(self.action)
    }

    #[must_use]
    pub fn shifted(mut self, dx: f64, dy: f64) -> Self {
        self.rect = self.rect.shifted(dx, dy);
        self.children = self
            .children
            .into_iter()
            .map(|c| c.shifted(dx, dy))
            .collect();
        self
    }

    #[must_use]
    pub fn scaled(mut self, s: f64) -> Self {
        self.rect = self.rect.scaled(s);
        self.children = self.children.into_iter().map(|c| c.scaled(s)).collect();
        self
    }
}

/// One positioned glyph run. `baseline` is the final alphabetic baseline in layout
/// coordinates; `stretch` is a vertical-only scale used for tall delimiters (the engine
/// pre-shifts `baseline` so the stretched ink exactly fills its box).
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub text: String,
    pub class: Option<TokenClass>,
    pub x_center: f64,
    pub baseline: f64,
    pub size: f64,
    pub stretch: f64,
    pub span: Option<Span>,
}

/// The display list. Everything the renderer draws comes from here; it draws nothing else.
#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Glyph(Glyph),
    Bar(Rect),
    SlotOutline(Rect),
}

impl Draw {
    #[must_use]
    pub fn shifted(self, dx: f64, dy: f64) -> Self {
        match self {
            Self::Glyph(glyph) => Self::Glyph(Glyph {
                x_center: glyph.x_center + dx,
                baseline: glyph.baseline + dy,
                ..glyph
            }),
            Self::Bar(rect) => Self::Bar(rect.shifted(dx, dy)),
            Self::SlotOutline(rect) => Self::SlotOutline(rect.shifted(dx, dy)),
        }
    }

    #[must_use]
    pub fn scaled(self, s: f64) -> Self {
        match self {
            Self::Glyph(glyph) => Self::Glyph(Glyph {
                x_center: glyph.x_center * s,
                baseline: glyph.baseline * s,
                size: glyph.size * s,
                ..glyph
            }),
            Self::Bar(rect) => Self::Bar(rect.scaled(s)),
            Self::SlotOutline(rect) => Self::SlotOutline(rect.scaled(s)),
        }
    }
}

/// The complete shared layout of one notation tree: dimensions, display list, caret geometry
/// and hit regions, all in the same coordinate system.
#[derive(Clone, Debug, PartialEq)]
pub struct MathLayout {
    pub width: f64,
    pub ascent: f64,
    pub descent: f64,
    pub draws: Vec<Draw>,
    pub caret: Option<Rect>,
    pub hit: HitRegion,
}

impl MathLayout {
    #[must_use]
    pub const fn height(&self) -> f64 {
        self.ascent + self.descent
    }

    /// The y coordinate of the root baseline.
    #[must_use]
    pub const fn baseline(&self) -> f64 {
        self.ascent
    }

    /// Total hit-test: the deepest region containing the point, falling back to the root.
    #[must_use]
    pub fn hit_test(&self, x: f64, y: f64) -> HitAction {
        self.hit.hit_test(x, y).unwrap_or(self.hit.action)
    }

    /// Uniformly scale the whole layout (used only as a degenerate-viewport safety net so the
    /// reported width can never exceed the available width).
    #[must_use]
    pub fn scaled(mut self, s: f64) -> Self {
        self.width *= s;
        self.ascent *= s;
        self.descent *= s;
        self.draws = self.draws.into_iter().map(|d| d.scaled(s)).collect();
        self.caret = self.caret.map(|r| r.scaled(s));
        self.hit = self.hit.scaled(s);
        self
    }
}
