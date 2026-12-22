use crate::screens::CalculatorScreen;
use crate::state::{KeyboardMode, KeyboardState, SessionState};
use crate::themes::{Theme, ThemeState};
use calc_application::InputBuffer;
use dioxus::prelude::*;

#[component]
pub fn App() -> Element {
    let session = SessionState {
        buffer: use_signal(InputBuffer::new),
        history: use_signal(Vec::new),
        error: use_signal(|| None),
    };
    let keyboard = KeyboardState {
        mode: use_signal(|| KeyboardMode::Basic),
        track: use_signal(|| None),
        suppress_click: use_signal(|| false),
    };
    let theme = ThemeState {
        mode: use_signal(|| Theme::System),
    };

    provide_context(session);
    provide_context(keyboard);
    provide_context(theme);

    let theme_class = (theme.mode)().slug();
    rsx! {
        document::Stylesheet { href: asset!("/assets/styles/main.css") }
        div { class: "app-root {theme_class}",
            CalculatorScreen {}
        }
    }
}
