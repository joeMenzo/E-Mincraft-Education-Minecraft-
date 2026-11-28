//! Focus-trap & keyboard modal primitives (WCAG 2.1 AA, FR-504, FR-1102).
//! Never blocks `Escape`; restores prior focus cleanly on close.

#[cfg(target_arch = "wasm32")]
const FOCUSABLE_SELECTOR: &str =
    "button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex=\"-1\"])";

/// Returns the currently focused `HtmlElement` so modals can restore focus on close.
pub fn capture_active_element() -> Option<web_sys::HtmlElement> {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.active_element())
            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

pub fn restore_focus(el: Option<&web_sys::HtmlElement>) {
    #[cfg(target_arch = "wasm32")]
    if let Some(target) = el {
        let _ = target.focus();
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = el;
    }
}

/// Moves focus to the first visible focusable element inside `container`.
pub fn focus_first_in_container(container: &web_sys::Element) {
    #[cfg(target_arch = "wasm32")]
    {
        let list = collect_focusables(container);
        if let Some(first) = list.first() {
            let _ = first.focus();
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = container;
    }
}

/// Handles `Tab` / `Shift+Tab` inside a modal container so keyboard focus stays trapped cyclically.
pub fn trap_tab_in_container(ev: &web_sys::KeyboardEvent, container: &web_sys::Element) {
    #[cfg(target_arch = "wasm32")]
    {
        if ev.key() != "Tab" {
            return;
        }
        let list = collect_focusables(container);
        if list.is_empty() {
            return;
        }
        let active = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.active_element());
        let first = &list[0];
        let last = &list[list.len() - 1];
        let is_first = active
            .as_ref()
            .map(|a| a.is_same_node(Some(first.as_ref())))
            .unwrap_or(false);
        let is_last = active
            .as_ref()
            .map(|a| a.is_same_node(Some(last.as_ref())))
            .unwrap_or(false);

        if ev.shift_key() && is_first {
            ev.prevent_default();
            let _ = last.focus();
        } else if !ev.shift_key() && is_last {
            ev.prevent_default();
            let _ = first.focus();
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (ev, container);
    }
}

/// Checks whether the user is currently typing in a text input or textarea so hotkeys like `E`
/// do not hijack text entry.
pub fn is_text_input_focused() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let Some(active) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.active_element())
        else {
            return false;
        };
        let tag = active.tag_name().to_ascii_uppercase();
        tag == "INPUT" || tag == "TEXTAREA" || tag == "SELECT"
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

#[cfg(target_arch = "wasm32")]
fn collect_focusables(container: &web_sys::Element) -> Vec<web_sys::HtmlElement> {
    use wasm_bindgen::JsCast;
    let Ok(nodes) = container.query_selector_all(FOCUSABLE_SELECTOR) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for i in 0..nodes.length() {
        if let Some(node) = nodes.item(i) {
            if let Ok(html) = node.dyn_into::<web_sys::HtmlElement>() {
                if html.offset_parent().is_some() {
                    out.push(html);
                }
            }
        }
    }
    out
}
