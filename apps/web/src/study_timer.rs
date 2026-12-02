//! Live study-time counter on lesson pages. It counts only while the tab is
//! visible and the learner was active in the last two minutes, and reports in
//! heartbeats. PostgreSQL caps each beat by the real time elapsed, so this
//! module cannot inflate the stored total.

use crate::lesson_page::study_duration;
use leptos::leptos_dom::helpers::set_interval_with_handle;
use serde::Deserialize;
use std::{cell::Cell, rc::Rc, time::Duration};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Document, Element, Request, RequestCache, RequestCredentials, RequestInit, RequestMode,
    Response,
};

const BEAT_SECONDS: i32 = 30;
const IDLE_AFTER_MS: f64 = 120_000.0;

#[derive(Deserialize)]
struct Totals {
    lesson_seconds: i64,
    topic_seconds: i64,
    today_seconds: i64,
}

struct Counter {
    element: Element,
    endpoint: String,
    csrf: String,
    lesson: Cell<i64>,
    topic: Cell<i64>,
    today: Cell<i64>,
    pending: Cell<i32>,
    in_flight: Cell<bool>,
    stopped: Cell<bool>,
    last_activity: Cell<f64>,
}

fn now() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map_or(0.0, |clock| clock.now())
}

fn number(element: &Element, name: &str) -> i64 {
    element
        .get_attribute(name)
        .and_then(|value| value.parse().ok())
        .unwrap_or(0)
}

impl Counter {
    fn render(&self) {
        let pending = i64::from(self.pending.get());
        for (part, value) in [
            ("lesson", self.lesson.get() + pending),
            ("topic", self.topic.get() + pending),
            ("today", self.today.get() + pending),
        ] {
            if let Ok(Some(node)) = self
                .element
                .query_selector(&format!("[data-part='{part}']"))
            {
                node.set_text_content(Some(&study_duration(value)));
            }
        }
    }

    fn send(self: &Rc<Self>) {
        let seconds = self.pending.get().min(BEAT_SECONDS);
        if seconds <= 0 || self.in_flight.get() || self.stopped.get() {
            return;
        }
        self.in_flight.set(true);
        let counter = Rc::clone(self);
        spawn_local(async move {
            let result = counter.post(seconds).await;
            counter.in_flight.set(false);
            match result {
                Ok(totals) => {
                    counter
                        .pending
                        .set((counter.pending.get() - seconds).max(0));
                    counter.lesson.set(totals.lesson_seconds);
                    counter.topic.set(totals.topic_seconds);
                    counter.today.set(totals.today_seconds);
                    counter.render();
                }
                // Signed out, closed-book exam or a changed page: stop quietly.
                Err(Some(status)) if matches!(status, 401 | 403 | 404 | 422 | 423) => {
                    counter.stopped.set(true);
                }
                Err(_) => {}
            }
        });
    }

    async fn post(&self, seconds: i32) -> Result<Totals, Option<u16>> {
        let body = serde_json::json!({"seconds": seconds, "csrf": self.csrf}).to_string();
        let options = RequestInit::new();
        options.set_method("POST");
        options.set_body(&JsValue::from_str(&body));
        options.set_cache(RequestCache::NoStore);
        options.set_credentials(RequestCredentials::SameOrigin);
        options.set_mode(RequestMode::SameOrigin);
        let request = Request::new_with_str_and_init(&self.endpoint, &options).map_err(|_| None)?;
        request
            .headers()
            .set("content-type", "application/json")
            .map_err(|_| None)?;
        let window = web_sys::window().ok_or(None)?;
        let response = JsFuture::from(window.fetch_with_request(&request))
            .await
            .map_err(|_| None)?
            .dyn_into::<Response>()
            .map_err(|_| None)?;
        if !response.ok() {
            return Err(Some(response.status()));
        }
        let text = JsFuture::from(response.text().map_err(|_| None)?)
            .await
            .map_err(|_| None)?
            .as_string()
            .ok_or(None)?;
        serde_json::from_str(&text).map_err(|_| None)
    }
}

/// Mount the counter when the lesson page rendered its study-time marker.
pub fn mount(document: &Document) -> bool {
    let Some(element) = document.get_element_by_id("study-timer") else {
        return false;
    };
    let (Some(edition), Some(csrf)) = (
        element.get_attribute("data-edition"),
        element.get_attribute("data-csrf"),
    ) else {
        return false;
    };
    let counter = Rc::new(Counter {
        endpoint: format!("/api/lessons/{edition}/study-time"),
        csrf,
        lesson: Cell::new(number(&element, "data-lesson")),
        topic: Cell::new(number(&element, "data-topic")),
        today: Cell::new(number(&element, "data-today")),
        pending: Cell::new(0),
        in_flight: Cell::new(false),
        stopped: Cell::new(false),
        last_activity: Cell::new(now()),
        element,
    });

    let activity = {
        let counter = Rc::clone(&counter);
        Closure::<dyn Fn()>::new(move || counter.last_activity.set(now()))
    };
    for event in [
        "pointerdown",
        "pointermove",
        "keydown",
        "scroll",
        "touchstart",
        "wheel",
    ] {
        let _ = document.add_event_listener_with_callback(event, activity.as_ref().unchecked_ref());
    }
    activity.forget();

    let visibility = {
        let counter = Rc::clone(&counter);
        let document = document.clone();
        Closure::<dyn Fn()>::new(move || {
            if document.hidden() {
                counter.send();
            } else {
                counter.last_activity.set(now());
            }
        })
    };
    let _ = document
        .add_event_listener_with_callback("visibilitychange", visibility.as_ref().unchecked_ref());
    visibility.forget();

    let ticking = Rc::clone(&counter);
    let document = document.clone();
    let _ = set_interval_with_handle(
        move || {
            if ticking.stopped.get()
                || document.hidden()
                || now() - ticking.last_activity.get() > IDLE_AFTER_MS
            {
                return;
            }
            ticking.pending.set(ticking.pending.get() + 1);
            ticking.render();
            if ticking.pending.get() >= BEAT_SECONDS {
                ticking.send();
            }
        },
        Duration::from_secs(1),
    );
    true
}
