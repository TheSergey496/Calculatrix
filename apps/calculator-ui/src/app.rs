use dioxus::prelude::*;

#[component]
pub fn App() -> Element {
    rsx! {
        div { class: "app-shell",
            h1 { "Calculatrix" }
            p { "Phase 0 skeleton. No calculator functionality yet." }
        }
    }
}
