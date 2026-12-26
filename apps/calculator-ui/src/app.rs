use crate::screens::CalculatorScreen;
use crate::settings::AppSettings;
use crate::state::{KeyboardMode, KeyboardState, SessionState};
use crate::themes::ThemeState;
use calc_application::InputBuffer;
use dioxus::prelude::*;

#[component]
pub fn App() -> Element {
    let settings = AppSettings::default();

    let session = SessionState::new(&settings);
    let keyboard = KeyboardState::new();
    let theme = ThemeState {
        mode: use_signal(|| settings.theme),
    };

    provide_context(settings);
    provide_context(session);
    provide_context(keyboard);
    provide_context(theme);

    let theme_class = (theme.mode)().slug();
    let size_class = settings.keyboard_size.slug();
    rsx! {
        document::Stylesheet { href: asset!("/assets/styles/main.css") }
        div { class: "app-root {theme_class} {size_class}",
            CalculatorScreen {}
        }
    }
}
