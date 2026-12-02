//! Lesson reading options and the tabs of the notes column. The server
//! renders every notes panel with its own heading and hides these controls,
//! so the page stays complete without this module.

use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Document, Element, Event, KeyboardEvent};

const SIZES: [&str; 3] = ["", "large", "larger"];
const SIZE_KEY: &str = "matrix.reader.size";
const FOCUS_KEY: &str = "matrix.reader.focus";

fn listen(target: &web_sys::EventTarget, event: &str, handler: impl Fn(Event) + 'static) {
    let closure = Closure::<dyn Fn(Event)>::new(handler);
    let _ = target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
    closure.forget();
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn stored(key: &str) -> String {
    storage()
        .and_then(|storage| storage.get_item(key).ok().flatten())
        .unwrap_or_default()
}

fn store(key: &str, value: &str) {
    if let Some(storage) = storage() {
        let _ = storage.set_item(key, value);
    }
}

fn elements(scope: &Element, selector: &str) -> Vec<Element> {
    let Ok(list) = scope.query_selector_all(selector) else {
        return Vec::new();
    };
    (0..list.length())
        .filter_map(|index| list.item(index)?.dyn_into::<Element>().ok())
        .collect()
}

fn select(document: &Document, tabs: &[Element], chosen: usize, focus: bool) {
    for (index, tab) in tabs.iter().enumerate() {
        let selected = index == chosen;
        let _ = tab.set_attribute("aria-selected", if selected { "true" } else { "false" });
        let _ = tab.set_attribute("tabindex", if selected { "0" } else { "-1" });
        if let Some(panel) = tab
            .get_attribute("aria-controls")
            .and_then(|id| document.get_element_by_id(&id))
        {
            if selected {
                let _ = panel.remove_attribute("hidden");
            } else {
                let _ = panel.set_attribute("hidden", "");
            }
        }
        if selected
            && focus
            && let Some(element) = tab.dyn_ref::<web_sys::HtmlElement>()
        {
            let _ = element.focus();
        }
    }
}

fn mount_tabs(document: &Document) {
    let Some(notes) = document.query_selector(".lesson-notes").ok().flatten() else {
        return;
    };
    let Some(list) = notes.query_selector("[role='tablist']").ok().flatten() else {
        return;
    };
    let tabs = elements(&list, "[role='tab']");
    for tab in &tabs {
        if let Some(panel) = tab
            .get_attribute("aria-controls")
            .and_then(|id| document.get_element_by_id(&id))
        {
            let _ = panel.set_attribute("role", "tabpanel");
            let _ = panel.set_attribute("tabindex", "0");
        }
    }
    select(document, &tabs, 0, false);
    let _ = list.remove_attribute("hidden");
    let _ = notes.set_attribute("data-tabs", "on");
    for (index, tab) in tabs.iter().enumerate() {
        let (document, all) = (document.clone(), tabs.clone());
        listen(tab, "click", move |_| select(&document, &all, index, true));
    }
    let document = document.clone();
    listen(&list, "keydown", move |event| {
        let Some(key) = event.dyn_ref::<KeyboardEvent>().map(KeyboardEvent::key) else {
            return;
        };
        let current = tabs
            .iter()
            .position(|tab| tab.get_attribute("aria-selected").as_deref() == Some("true"))
            .unwrap_or(0);
        let last = tabs.len().saturating_sub(1);
        let next = match key.as_str() {
            "ArrowRight" => (current + 1) % tabs.len(),
            "ArrowLeft" => current.checked_sub(1).unwrap_or(last),
            "Home" => 0,
            "End" => last,
            _ => return,
        };
        event.prevent_default();
        select(&document, &tabs, next, true);
    });
}

fn mount_tools(document: &Document) {
    let (Some(layout), Some(tools)) = (
        document.query_selector(".lesson-layout").ok().flatten(),
        document.query_selector(".lesson-tools").ok().flatten(),
    ) else {
        return;
    };
    let size = stored(SIZE_KEY);
    if SIZES.contains(&size.as_str()) && !size.is_empty() {
        let _ = layout.set_attribute("data-size", &size);
    }
    let focused = stored(FOCUS_KEY) == "on";
    let _ = layout.set_attribute("data-focus", if focused { "on" } else { "off" });
    if let Some(button) = tools.query_selector("[data-reader='focus']").ok().flatten() {
        let _ = button.set_attribute("aria-pressed", if focused { "true" } else { "false" });
    }
    let _ = tools.remove_attribute("hidden");
    listen(&tools, "click", move |event| {
        let Some(button) = event
            .target()
            .and_then(|target| target.dyn_into::<Element>().ok())
            .and_then(|element| element.closest("[data-reader]").ok().flatten())
        else {
            return;
        };
        match button.get_attribute("data-reader").as_deref() {
            Some("size") => {
                let current = layout.get_attribute("data-size").unwrap_or_default();
                let at = SIZES.iter().position(|size| *size == current).unwrap_or(0);
                let next = SIZES[(at + 1) % SIZES.len()];
                if next.is_empty() {
                    let _ = layout.remove_attribute("data-size");
                } else {
                    let _ = layout.set_attribute("data-size", next);
                }
                store(SIZE_KEY, next);
            }
            Some("focus") => {
                let on = layout.get_attribute("data-focus").as_deref() != Some("on");
                let _ = layout.set_attribute("data-focus", if on { "on" } else { "off" });
                let _ = button.set_attribute("aria-pressed", if on { "true" } else { "false" });
                store(FOCUS_KEY, if on { "on" } else { "off" });
            }
            _ => {}
        }
    });
}

/// Mount on lesson pages. Returns whether this is one.
pub fn mount(document: &Document) -> bool {
    if document
        .query_selector(".lesson-layout")
        .ok()
        .flatten()
        .is_none()
    {
        return false;
    }
    mount_tabs(document);
    mount_tools(document);
    true
}
