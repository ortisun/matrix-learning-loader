use leptos::leptos_dom::helpers::{IntervalHandle, set_interval_with_handle};
use std::{
    cell::Cell,
    rc::Rc,
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};
use web_sys::{Document, Element};

static NEXT_INSTANCE: AtomicU32 = AtomicU32::new(1);

fn format_duration(seconds: i32) -> String {
    let seconds = seconds.max(0);
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let seconds = seconds % 60;
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

fn render(time: &Element, seconds: i32, label: &str) {
    let seconds = seconds.max(0);
    let formatted = format_duration(seconds);
    time.set_text_content(Some(&formatted));
    let _ = time.set_attribute("datetime", &format!("PT{seconds}S"));
    let _ = time.set_attribute("data-seconds", &seconds.to_string());
    let _ = time.set_attribute("aria-label", &format!("{label}: {formatted}"));
    if let Some(parent) = time.parent_element() {
        let _ = parent.set_attribute("data-expired", if seconds == 0 { "true" } else { "false" });
    }
}

/// Mounts the isolated advisory countdown when its SSR marker is present.
///
/// The server remains authoritative for the session deadline. The interval
/// clears at zero or when navigation removes or replaces this timer.
pub fn mount(document: &Document) -> bool {
    let Some(time) = document.get_element_by_id("exam-countdown") else {
        return false;
    };
    let initial_seconds = time
        .get_attribute("data-seconds")
        .and_then(|value| value.parse::<i32>().ok())
        .unwrap_or(0)
        .max(0);
    let label = time.get_attribute("data-label").unwrap_or_default();
    render(&time, initial_seconds, &label);
    if initial_seconds == 0 {
        return true;
    }

    let Some(clock) = web_sys::window().and_then(|window| window.performance()) else {
        return true;
    };
    let instance = NEXT_INSTANCE.fetch_add(1, Ordering::Relaxed).to_string();
    let _ = time.set_attribute("data-countdown-instance", &instance);
    let started_at = clock.now();
    let document = document.clone();
    let handle = Rc::new(Cell::new(None::<IntervalHandle>));
    let callback_handle = Rc::clone(&handle);
    let interval = set_interval_with_handle(
        move || {
            let Some(current) = document.get_element_by_id("exam-countdown") else {
                if let Some(handle) = callback_handle.take() {
                    handle.clear();
                }
                return;
            };
            if current.get_attribute("data-countdown-instance").as_deref()
                != Some(instance.as_str())
            {
                if let Some(handle) = callback_handle.take() {
                    handle.clear();
                }
                return;
            }
            let elapsed = ((clock.now() - started_at) / 1_000.0).floor() as i32;
            let remaining = (initial_seconds - elapsed).max(0);
            render(&current, remaining, &label);
            if remaining == 0
                && let Some(handle) = callback_handle.take()
            {
                handle.clear();
            }
        },
        Duration::from_secs(1),
    );
    if let Ok(interval) = interval {
        handle.set(Some(interval));
    }
    true
}
