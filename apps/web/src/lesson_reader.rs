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

/// Turn a server-rendered tab list into ARIA tabs: the first tab selected,
/// pointer selection and arrow, Home and End keys. Returns whether it did.
fn activate_tabs(document: &Document, list: &Element) -> bool {
    let tabs = elements(list, "[role='tab']");
    if tabs.is_empty() {
        return false;
    }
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
    for (index, tab) in tabs.iter().enumerate() {
        let (document, all) = (document.clone(), tabs.clone());
        listen(tab, "click", move |_| select(&document, &all, index, true));
    }
    let document = document.clone();
    listen(list, "keydown", move |event| {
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
    true
}

fn mount_tabs(document: &Document) {
    let Some(notes) = document.query_selector(".lesson-notes").ok().flatten() else {
        return;
    };
    if let Some(list) = notes.query_selector("[role='tablist']").ok().flatten()
        && activate_tabs(document, &list)
    {
        let _ = notes.set_attribute("data-tabs", "on");
    }
}

/// Code blocks: file tabs and a copy button that copies the visible file.
fn mount_code(document: &Document) {
    let Ok(blocks) = document.query_selector_all(".lesson-copy .lesson-code") else {
        return;
    };
    for index in 0..blocks.length() {
        let Some(block) = blocks
            .item(index)
            .and_then(|node| node.dyn_into::<Element>().ok())
        else {
            continue;
        };
        if let Some(list) = block.query_selector(".code-tabs").ok().flatten()
            && activate_tabs(document, &list)
        {
            let _ = block.set_attribute("data-tabs", "on");
        }
        let Some(button) = block.query_selector(".code-copy").ok().flatten() else {
            continue;
        };
        let _ = button.remove_attribute("hidden");
        let target = block.clone();
        listen(&button, "click", move |event| {
            let Some(button) = event
                .current_target()
                .and_then(|target| target.dyn_into::<Element>().ok())
            else {
                return;
            };
            // The visible file: the only one, or the panel that is not hidden.
            let code = elements(
                &target,
                ".code-panel:not([hidden]) pre code, :scope > pre code",
            )
            .into_iter()
            .next();
            let (Some(code), Some(window)) = (code, web_sys::window()) else {
                return;
            };
            let text = code.text_content().unwrap_or_default();
            // A block without a file name is pasted in a terminal.
            let named = target
                .query_selector(".code-panel, .code-file")
                .ok()
                .flatten();
            let language = target.get_attribute("data-language").unwrap_or_default();
            let text = if named.is_none() && crate::lesson_copy::is_terminal(&language) {
                crate::lesson_copy::commands(&text)
            } else {
                text
            };
            let promise = window.navigator().clipboard().write_text(&text);
            wasm_bindgen_futures::spawn_local(async move {
                if wasm_bindgen_futures::JsFuture::from(promise).await.is_err() {
                    return;
                }
                let Some(label) = button.query_selector("span").ok().flatten() else {
                    return;
                };
                let original = label.text_content().unwrap_or_default();
                label.set_text_content(button.get_attribute("data-copied").as_deref());
                leptos::leptos_dom::helpers::set_timeout(
                    move || label.set_text_content(Some(&original)),
                    std::time::Duration::from_secs(2),
                );
            });
        });
    }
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

fn read_number(form: &Element, name: &str) -> Option<u32> {
    form.query_selector(&format!("input[name='{name}']"))
        .ok()
        .flatten()
        .and_then(|input| input.dyn_into::<web_sys::HtmlInputElement>().ok())
        .and_then(|input| input.value().trim().parse().ok())
}

fn checked(form: &Element, name: &str) -> bool {
    form.query_selector(&format!("input[name='{name}']"))
        .ok()
        .flatten()
        .and_then(|input| input.dyn_into::<web_sys::HtmlInputElement>().ok())
        .is_some_and(|input| input.checked())
}

/// Show one step at a time and announce the position.
fn show_step(figure: &Element, index: usize, locale: crate::Locale) {
    let steps = elements(figure, ".sim-step");
    let index = index.min(steps.len().saturating_sub(1));
    for (position, step) in steps.iter().enumerate() {
        if position == index {
            let _ = step.set_attribute("data-current", "");
        } else {
            let _ = step.remove_attribute("data-current");
        }
    }
    let _ = figure.set_attribute("data-index", &index.to_string());
    if let Some(position) = figure.query_selector(".sim-position").ok().flatten() {
        position.set_text_content(Some(&format!(
            "{} {} {} {}",
            locale.text("Step", "Passo"),
            index + 1,
            locale.text("of", "de"),
            steps.len()
        )));
    }
    for (action, disabled) in [("prev", index == 0), ("next", index + 1 >= steps.len())] {
        if let Some(button) = figure
            .query_selector(&format!("[data-sim='{action}']"))
            .ok()
            .flatten()
        {
            if disabled {
                let _ = button.set_attribute("disabled", "");
            } else {
                let _ = button.remove_attribute("disabled");
            }
        }
    }
}

/// NetworkPolicy simulation: switching a policy on or off re-evaluates
/// every source with the same engine the server used.
fn mount_network(figure: &Element, locale: crate::Locale) {
    let Some(network) = figure
        .get_attribute("data-spec")
        .and_then(|spec| crate::lesson_simulation::parse_network(&spec))
    else {
        return;
    };
    let boxes = elements(figure, "input[name='policy']");
    for input in &boxes {
        let _ = input.remove_attribute("disabled");
    }
    let _ = figure.set_attribute("data-interactive", "on");
    let target = figure.clone();
    listen(figure, "change", move |_| {
        let mut network = network.clone();
        for input in elements(&target, "input[name='policy']") {
            let Some(input) = input.dyn_ref::<web_sys::HtmlInputElement>() else {
                continue;
            };
            if let Some(policy) = input
                .value()
                .parse::<usize>()
                .ok()
                .and_then(|index| network.policies.get_mut(index))
            {
                policy.enabled = input.checked();
            }
        }
        if let Some(body) = target.query_selector(".sim-verdicts tbody").ok().flatten() {
            body.set_inner_html(&crate::lesson_simulation::verdict_rows(locale, &network));
        }
    });
}

/// Lesson simulations: the learner changes the parameters and steps through
/// the rollout computed by the same engine the server used.
fn mount_simulations(document: &Document, locale: crate::Locale) {
    let Ok(figures) = document.query_selector_all(".lesson-simulation") else {
        return;
    };
    for index in 0..figures.length() {
        let Some(figure) = figures
            .item(index)
            .and_then(|node| node.dyn_into::<Element>().ok())
        else {
            continue;
        };
        if figure.get_attribute("data-simulation").as_deref() == Some("network-policy") {
            mount_network(&figure, locale);
            continue;
        }
        let Some(form) = figure.query_selector(".sim-controls").ok().flatten() else {
            continue;
        };
        let _ = form.remove_attribute("hidden");
        let _ = figure.set_attribute("data-interactive", "on");
        show_step(&figure, 0, locale);
        let (target, controls) = (figure.clone(), form.clone());
        listen(&form, "input", move |_| {
            let update = learning_domain::simulation::RollingUpdate {
                replicas: read_number(&controls, "replicas").unwrap_or(0),
                max_surge: read_number(&controls, "max-surge").unwrap_or(0),
                max_unavailable: read_number(&controls, "max-unavailable").unwrap_or(0),
                readiness_fails: checked(&controls, "readiness-fails"),
            };
            let error = controls.query_selector(".sim-error").ok().flatten();
            if update.validate().is_err() {
                if let Some(error) = error {
                    let _ = error.remove_attribute("hidden");
                }
                return;
            }
            if let Some(error) = error {
                let _ = error.set_attribute("hidden", "");
            }
            if let Some(list) = target.query_selector(".sim-steps").ok().flatten() {
                list.set_inner_html(&crate::lesson_simulation::steps_html(locale, &update));
            }
            show_step(&target, 0, locale);
        });
        let target = figure.clone();
        listen(&form, "click", move |event| {
            let Some(action) = event
                .target()
                .and_then(|node| node.dyn_into::<Element>().ok())
                .and_then(|element| element.closest("[data-sim]").ok().flatten())
                .and_then(|button| button.get_attribute("data-sim"))
            else {
                return;
            };
            let current: usize = target
                .get_attribute("data-index")
                .and_then(|value| value.parse().ok())
                .unwrap_or(0);
            let next = if action == "prev" {
                current.saturating_sub(1)
            } else {
                current + 1
            };
            show_step(&target, next, locale);
        });
        listen(&form, "submit", |event| event.prevent_default());
    }
}

/// Mount on lesson pages. Returns whether this is one.
pub fn mount(document: &Document, locale: crate::Locale) -> bool {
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
    mount_code(document);
    mount_simulations(document, locale);
    true
}
