#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
use crate::Locale;

#[derive(Clone, Debug, Eq, PartialEq)]
struct Answer {
    choice: String,
    flagged: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Transmission {
    answer: Answer,
    base_revision: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Idle,
    Saving,
    Saved,
    Retry,
    Conflict,
    Closed,
}

#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
impl Phase {
    const fn attribute(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Saving => "saving",
            Self::Saved => "saved",
            Self::Retry => "retry",
            Self::Conflict => "conflict",
            Self::Closed => "closed",
        }
    }
}

#[derive(Debug)]
struct SaveState {
    revision: i32,
    acknowledged: Answer,
    draft: Answer,
    in_flight: Option<Transmission>,
    phase: Phase,
}

impl SaveState {
    fn new(revision: i32, acknowledged: Answer, draft: Answer) -> Self {
        Self {
            revision,
            acknowledged,
            draft,
            in_flight: None,
            phase: Phase::Idle,
        }
    }

    fn update(&mut self, answer: Answer) -> Option<Transmission> {
        if matches!(self.phase, Phase::Conflict | Phase::Closed) {
            return None;
        }
        self.draft = answer;
        if self.in_flight.is_none() && self.draft != self.acknowledged {
            self.start_latest()
        } else {
            None
        }
    }

    fn start_latest(&mut self) -> Option<Transmission> {
        if self.in_flight.is_some()
            || self.draft == self.acknowledged
            || matches!(self.phase, Phase::Conflict | Phase::Closed)
        {
            return None;
        }
        let transmission = Transmission {
            answer: self.draft.clone(),
            base_revision: self.revision,
        };
        self.in_flight = Some(transmission.clone());
        self.phase = Phase::Saving;
        Some(transmission)
    }

    fn retry(&mut self) -> Option<Transmission> {
        if self.phase != Phase::Retry {
            return None;
        }
        if let Some(transmission) = self.in_flight.clone() {
            self.phase = Phase::Saving;
            Some(transmission)
        } else {
            self.start_latest()
        }
    }

    fn transport_failed(&mut self) {
        if self.in_flight.is_some() {
            self.phase = Phase::Retry;
        }
    }

    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    fn invalid(&mut self) {
        self.in_flight = None;
        self.phase = Phase::Retry;
    }

    fn saved(&mut self, revision: i32) -> SaveOutcome {
        let Some(transmission) = self.in_flight.take() else {
            return SaveOutcome::Ignored;
        };
        if transmission.base_revision.checked_add(1) != Some(revision) {
            self.phase = Phase::Conflict;
            return SaveOutcome::Conflict;
        }
        self.revision = revision;
        self.acknowledged = transmission.answer;
        if self.draft == self.acknowledged {
            self.phase = Phase::Saved;
            SaveOutcome::Settled
        } else if let Some(next) = self.start_latest() {
            SaveOutcome::Continue(next)
        } else {
            SaveOutcome::Ignored
        }
    }

    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    fn conflict(&mut self) {
        self.in_flight = None;
        self.phase = Phase::Conflict;
    }

    fn close(&mut self) {
        self.in_flight = None;
        self.phase = Phase::Closed;
    }

    fn guards_unload(&self) -> bool {
        self.phase != Phase::Closed
            && (self.phase == Phase::Conflict
                || self.draft != self.acknowledged
                || self.in_flight.is_some())
    }

    fn may_continue_navigation(&self) -> bool {
        self.phase == Phase::Closed || !self.guards_unload()
    }
}

#[derive(Debug, Eq, PartialEq)]
enum SaveOutcome {
    Continue(Transmission),
    Settled,
    Conflict,
    Ignored,
}

#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
mod browser {
    use super::{Answer, Locale, Phase, SaveOutcome, SaveState, Transmission};
    use leptos::leptos_dom::helpers::{TimeoutHandle, set_timeout_with_handle};
    use serde::Deserialize;
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
        time::Duration,
    };
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};
    use wasm_bindgen_futures::{JsFuture, spawn_local};
    use web_sys::{
        AbortController, BeforeUnloadEvent, Document, Element, Event, EventTarget, HtmlFormElement,
        HtmlInputElement, MouseEvent, Request, RequestCache, RequestCredentials, RequestInit,
        RequestMode, RequestRedirect, Response, UrlSearchParams,
    };

    const REQUEST_BOUND: Duration = Duration::from_secs(15);
    const MAX_RESPONSE_BYTES: usize = 2_048;

    #[derive(Clone)]
    struct Labels {
        saving: String,
        saved: String,
        retry: String,
        conflict: String,
        closed: String,
    }

    impl Labels {
        fn from_status(status: &Element) -> Option<Self> {
            Some(Self {
                saving: status.get_attribute("data-saving")?,
                saved: status.get_attribute("data-saved")?,
                retry: status.get_attribute("data-retry")?,
                conflict: status.get_attribute("data-conflict")?,
                closed: status.get_attribute("data-closed")?,
            })
        }

        fn for_phase(&self, phase: Phase) -> Option<&str> {
            match phase {
                Phase::Idle => None,
                Phase::Saving => Some(&self.saving),
                Phase::Saved => Some(&self.saved),
                Phase::Retry => Some(&self.retry),
                Phase::Conflict => Some(&self.conflict),
                Phase::Closed => Some(&self.closed),
            }
        }
    }

    enum DeferredAction {
        Navigate(String),
        Submit(HtmlFormElement),
    }

    struct Controller {
        action: String,
        ordinal: String,
        csrf: String,
        form: HtmlFormElement,
        revision_input: HtmlInputElement,
        flagged_input: HtmlInputElement,
        status: Element,
        retry_control: Option<Element>,
        reload_control: Option<Element>,
        current_link: Option<Element>,
        labels: Labels,
        state: RefCell<SaveState>,
        deferred: RefCell<Option<DeferredAction>>,
        allow_unload: Cell<bool>,
    }

    impl Controller {
        fn capture_answer(&self) -> Option<Answer> {
            let choice = self
                .form
                .query_selector("input[name=\"choice\"]:checked")
                .ok()??
                .dyn_into::<HtmlInputElement>()
                .ok()?
                .value();
            Some(Answer {
                choice,
                flagged: self.flagged_input.checked(),
            })
        }

        fn changed(self: &Rc<Self>) {
            let Some(answer) = self.capture_answer() else {
                self.fail_safely();
                return;
            };
            let next = self.state.borrow_mut().update(answer);
            self.render();
            if let Some(transmission) = next {
                self.send(transmission);
            }
        }

        fn retry(self: &Rc<Self>) {
            let next = self.state.borrow_mut().retry();
            self.render();
            if let Some(transmission) = next {
                self.send(transmission);
            }
        }

        fn ensure_latest_is_saving(self: &Rc<Self>) {
            self.changed();
        }

        fn submit_answer(self: &Rc<Self>) {
            if self.state.borrow().phase == Phase::Retry {
                self.retry();
            } else {
                self.ensure_latest_is_saving();
            }
        }

        fn send(self: &Rc<Self>, transmission: Transmission) {
            let client = Rc::clone(self);
            spawn_local(async move {
                let result = client.post(&transmission).await;
                client.handle_response(result);
            });
        }

        async fn post(&self, transmission: &Transmission) -> Result<Reply, ()> {
            let parameters = UrlSearchParams::new().map_err(|_| ())?;
            parameters.append("ordinal", &self.ordinal);
            parameters.append("revision", &transmission.base_revision.to_string());
            parameters.append("csrf", &self.csrf);
            parameters.append("choice", &transmission.answer.choice);
            if transmission.answer.flagged {
                parameters.append("flagged", "true");
            }
            let body = parameters.to_string().as_string().ok_or(())?;

            let abort = AbortController::new().map_err(|_| ())?;
            let options = RequestInit::new();
            options.set_method("POST");
            options.set_body(&JsValue::from_str(&body));
            options.set_cache(RequestCache::NoStore);
            options.set_credentials(RequestCredentials::SameOrigin);
            options.set_mode(RequestMode::SameOrigin);
            options.set_redirect(RequestRedirect::Error);
            options.set_signal(Some(&abort.signal()));
            let request = Request::new_with_str_and_init(&self.action, &options).map_err(|_| ())?;
            request
                .headers()
                .set("accept", "application/json")
                .map_err(|_| ())?;
            request
                .headers()
                .set(
                    "content-type",
                    "application/x-www-form-urlencoded;charset=UTF-8",
                )
                .map_err(|_| ())?;

            let window = web_sys::window().ok_or(())?;
            let timeout_abort = abort.clone();
            let timeout: TimeoutHandle =
                set_timeout_with_handle(move || timeout_abort.abort(), REQUEST_BOUND)
                    .map_err(|_| ())?;
            let response_result = async {
                let response = JsFuture::from(window.fetch_with_request(&request))
                    .await
                    .map_err(|_| ())?
                    .dyn_into::<Response>()
                    .map_err(|_| ())?;
                let status = response.status();
                let text = JsFuture::from(response.text().map_err(|_| ())?)
                    .await
                    .map_err(|_| ())?
                    .as_string()
                    .ok_or(())?;
                Ok::<_, ()>((status, text))
            }
            .await;
            timeout.clear();
            let (status, text) = response_result?;
            if text.len() > MAX_RESPONSE_BYTES {
                return Err(());
            }

            match status {
                200 => serde_json::from_str::<SavedReply>(&text)
                    .map(|reply| Reply::Saved(reply.revision))
                    .map_err(|_| ()),
                409 => match serde_json::from_str::<ReasonReply>(&text)
                    .map_err(|_| ())?
                    .reason
                    .as_str()
                {
                    "stale" => Ok(Reply::Conflict),
                    "expired" | "submitted" => Ok(Reply::Closed),
                    _ => Ok(Reply::Conflict),
                },
                422 => Ok(Reply::Invalid),
                400..=499 => Ok(Reply::Conflict),
                _ => Err(()),
            }
        }

        fn handle_response(self: &Rc<Self>, result: Result<Reply, ()>) {
            let saved_reply = matches!(&result, Ok(Reply::Saved(_)));
            let continuation = {
                let mut state = self.state.borrow_mut();
                match result {
                    Ok(Reply::Saved(revision)) => match state.saved(revision) {
                        SaveOutcome::Continue(next) => Some(next),
                        SaveOutcome::Settled | SaveOutcome::Conflict | SaveOutcome::Ignored => None,
                    },
                    Ok(Reply::Conflict) => {
                        state.conflict();
                        None
                    }
                    Ok(Reply::Closed) => {
                        state.close();
                        None
                    }
                    Ok(Reply::Invalid) => {
                        state.invalid();
                        None
                    }
                    Err(()) => {
                        state.transport_failed();
                        None
                    }
                }
            };

            self.revision_input
                .set_value(&self.state.borrow().revision.to_string());
            if saved_reply {
                self.update_current_link();
            }
            self.render();
            if let Some(next) = continuation {
                self.send(next);
            } else {
                self.release_deferred_if_safe();
            }
        }

        fn update_current_link(&self) {
            let Some(link) = &self.current_link else {
                return;
            };
            let answer = &self.state.borrow().acknowledged;
            let answered = !answer.choice.is_empty();
            let class = match (answered, answer.flagged) {
                (true, true) => "answered flagged",
                (true, false) => "answered",
                (false, true) => "flagged",
                (false, false) => "",
            };
            if class.is_empty() {
                let _ = link.remove_attribute("class");
            } else {
                let _ = link.set_attribute("class", class);
            }
            let Some(mut label) = link.get_attribute("data-label-base") else {
                return;
            };
            if answered && let Some(suffix) = link.get_attribute("data-label-answered") {
                label.push_str(&suffix);
            }
            if answer.flagged
                && let Some(suffix) = link.get_attribute("data-label-flagged")
            {
                label.push_str(&suffix);
            }
            let _ = link.set_attribute("aria-label", &label);
        }

        fn fail_safely(&self) {
            self.state.borrow_mut().conflict();
            self.render();
        }

        fn render(&self) {
            let phase = self.state.borrow().phase;
            let _ = self.status.set_attribute("data-state", phase.attribute());
            if let Some(message) = self.labels.for_phase(phase) {
                self.status.set_text_content(Some(message));
                let _ = self.status.remove_attribute("hidden");
            }
            set_hidden(self.retry_control.as_ref(), phase != Phase::Retry);
            set_hidden(
                self.reload_control.as_ref(),
                !matches!(phase, Phase::Conflict | Phase::Closed),
            );
        }

        fn defer(&self, action: DeferredAction) {
            self.deferred.replace(Some(action));
        }

        fn release_deferred_if_safe(&self) {
            if !self.state.borrow().may_continue_navigation() {
                return;
            }
            let Some(action) = self.deferred.borrow_mut().take() else {
                return;
            };
            self.allow_unload.set(true);
            match action {
                DeferredAction::Navigate(href) => {
                    if let Some(window) = web_sys::window() {
                        let _ = window.location().set_href(&href);
                    }
                }
                DeferredAction::Submit(form) => {
                    let _ = form.submit();
                }
            }
        }

        fn reload(&self) {
            self.allow_unload.set(true);
            if let Some(window) = web_sys::window() {
                let _ = window.location().reload();
            }
        }
    }

    #[derive(Deserialize)]
    struct SavedReply {
        revision: i32,
    }

    #[derive(Deserialize)]
    struct ReasonReply {
        reason: String,
    }

    enum Reply {
        Saved(i32),
        Conflict,
        Closed,
        Invalid,
    }

    fn set_hidden(control: Option<&Element>, hidden: bool) {
        let Some(control) = control else { return };
        if hidden {
            let _ = control.set_attribute("hidden", "");
        } else {
            let _ = control.remove_attribute("hidden");
        }
    }

    fn input(form: &HtmlFormElement, selector: &str) -> Option<HtmlInputElement> {
        form.query_selector(selector)
            .ok()??
            .dyn_into::<HtmlInputElement>()
            .ok()
    }

    type Listener = (EventTarget, &'static str, bool, Closure<dyn FnMut(Event)>);

    fn listener(
        target: EventTarget,
        event: &'static str,
        capture: bool,
        callback: impl FnMut(Event) + 'static,
    ) -> Listener {
        (target, event, capture, Closure::wrap(Box::new(callback)))
    }

    pub(crate) fn mount(document: &Document, _locale: Locale) -> bool {
        let Some(form) = document
            .query_selector("form.exam-answer-form[data-exam-autosave]")
            .ok()
            .flatten()
            .and_then(|form| form.dyn_into::<HtmlFormElement>().ok())
        else {
            return false;
        };
        let Some(status) = form
            .query_selector("[data-exam-autosave-status]")
            .ok()
            .flatten()
            .or_else(|| {
                document
                    .query_selector("[data-exam-autosave-status]")
                    .ok()
                    .flatten()
            })
        else {
            return false;
        };
        let Some(labels) = Labels::from_status(&status) else {
            return false;
        };
        let Some(ordinal_input) = input(&form, "input[name=\"ordinal\"]") else {
            return false;
        };
        let Some(revision_input) = input(&form, "input[name=\"revision\"]") else {
            return false;
        };
        let Some(csrf_input) = input(&form, "input[name=\"csrf\"]") else {
            return false;
        };
        let Some(flagged_input) = input(&form, "input[name=\"flagged\"]") else {
            return false;
        };
        let Ok(revision) = revision_input.value().parse::<i32>() else {
            return false;
        };
        let action = form.get_attribute("action").unwrap_or_default();
        if action.is_empty() {
            return false;
        }

        // Attribute state is the server-rendered answer. Property state may
        // already differ if the learner interacted before WASM initialized.
        let Some(server_choice) = form
            .query_selector("input[name=\"choice\"][checked]")
            .ok()
            .flatten()
            .and_then(|choice| choice.dyn_into::<HtmlInputElement>().ok())
            .map(|choice| choice.value())
        else {
            return false;
        };
        let Some(draft_choice) = form
            .query_selector("input[name=\"choice\"]:checked")
            .ok()
            .flatten()
            .and_then(|choice| choice.dyn_into::<HtmlInputElement>().ok())
            .map(|choice| choice.value())
        else {
            return false;
        };
        let acknowledged = Answer {
            choice: server_choice,
            flagged: flagged_input.default_checked(),
        };
        let draft = Answer {
            choice: draft_choice,
            flagged: flagged_input.checked(),
        };

        let controller = Rc::new(Controller {
            action,
            ordinal: ordinal_input.value(),
            csrf: csrf_input.value(),
            form: form.clone(),
            revision_input,
            flagged_input,
            status,
            retry_control: document
                .query_selector("[data-exam-autosave-retry]")
                .ok()
                .flatten(),
            reload_control: document
                .query_selector("[data-exam-autosave-reload]")
                .ok()
                .flatten(),
            current_link: document
                .query_selector("a[data-exam-question-link][aria-current=\"step\"]")
                .ok()
                .flatten(),
            labels,
            state: RefCell::new(SaveState::new(revision, acknowledged, draft)),
            deferred: RefCell::new(None),
            allow_unload: Cell::new(false),
        });

        let form_target: EventTarget = form.clone().unchecked_into();
        let document_target: EventTarget = document.clone().unchecked_into();
        let mut listeners = Vec::new();

        let client = Rc::clone(&controller);
        listeners.push(listener(form_target.clone(), "change", false, move |_| {
            client.changed()
        }));

        let client = Rc::clone(&controller);
        listeners.push(listener(form_target, "submit", false, move |event| {
            event.prevent_default();
            client.submit_answer();
        }));

        let client = Rc::clone(&controller);
        listeners.push(listener(
            document_target.clone(),
            "submit",
            true,
            move |event| {
                let Some(finish_form) = event
                    .target()
                    .and_then(|target| target.dyn_into::<HtmlFormElement>().ok())
                    .filter(|form| form.matches("form[data-exam-finish-form]").unwrap_or(false))
                else {
                    return;
                };
                client.ensure_latest_is_saving();
                if client.state.borrow().guards_unload() {
                    event.prevent_default();
                    client.defer(DeferredAction::Submit(finish_form));
                }
            },
        ));

        let client = Rc::clone(&controller);
        listeners.push(listener(document_target, "click", true, move |event| {
            let Some(mouse) = event.dyn_ref::<MouseEvent>() else {
                return;
            };
            if mouse.button() != 0
                || mouse.meta_key()
                || mouse.ctrl_key()
                || mouse.shift_key()
                || mouse.alt_key()
            {
                return;
            }
            let Some(anchor) = event
                .target()
                .and_then(|target| target.dyn_into::<Element>().ok())
                .and_then(|target| {
                    target
                        .closest("a[data-exam-question-link][href]")
                        .ok()
                        .flatten()
                })
            else {
                return;
            };
            let Some(href) = anchor.get_attribute("href") else {
                return;
            };
            client.ensure_latest_is_saving();
            if client.state.borrow().guards_unload() {
                event.prevent_default();
                client.defer(DeferredAction::Navigate(href));
            }
        }));

        let Some(window) = web_sys::window() else {
            return false;
        };
        let window_target: EventTarget = window.unchecked_into();
        let client = Rc::clone(&controller);
        listeners.push(listener(
            window_target.clone(),
            "online",
            false,
            move |_| client.retry(),
        ));
        let client = Rc::clone(&controller);
        listeners.push(listener(
            window_target,
            "beforeunload",
            false,
            move |event| {
                if client.allow_unload.get() || !client.state.borrow().guards_unload() {
                    return;
                }
                event.prevent_default();
                if let Some(before_unload) = event.dyn_ref::<BeforeUnloadEvent>() {
                    before_unload.set_return_value("");
                }
            },
        ));

        if let Some(control) = controller.retry_control.clone() {
            let client = Rc::clone(&controller);
            listeners.push(listener(
                control.unchecked_into(),
                "click",
                false,
                move |event| {
                    event.prevent_default();
                    client.retry();
                },
            ));
        }
        if let Some(control) = controller.reload_control.clone() {
            let client = Rc::clone(&controller);
            listeners.push(listener(
                control.unchecked_into(),
                "click",
                false,
                move |event| {
                    event.prevent_default();
                    client.reload();
                },
            ));
        }

        for (attached, (target, event, capture, callback)) in listeners.iter().enumerate() {
            let result = target.add_event_listener_with_callback_and_bool(
                event,
                callback.as_ref().unchecked_ref(),
                *capture,
            );
            if result.is_err() {
                for (target, event, capture, callback) in listeners.iter().take(attached) {
                    let _ = target.remove_event_listener_with_callback_and_bool(
                        event,
                        callback.as_ref().unchecked_ref(),
                        *capture,
                    );
                }
                return false;
            }
        }
        if form.set_attribute("data-autosave-ready", "true").is_err() {
            for (target, event, capture, callback) in &listeners {
                let _ = target.remove_event_listener_with_callback_and_bool(
                    event,
                    callback.as_ref().unchecked_ref(),
                    *capture,
                );
            }
            return false;
        }
        if let Some(hint) = document
            .query_selector("[data-exam-finish-hint]")
            .ok()
            .flatten()
            && let Some(copy) = hint.get_attribute("data-autosave-hint")
        {
            hint.set_text_content(Some(&copy));
        }
        for (_, _, _, callback) in listeners {
            callback.forget();
        }
        let initial = controller.state.borrow_mut().start_latest();
        controller.render();
        if let Some(transmission) = initial {
            controller.send(transmission);
        }
        true
    }
}

#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
pub(super) use browser::mount;

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(choice: &str) -> Answer {
        Answer {
            choice: choice.into(),
            flagged: false,
        }
    }

    fn state(revision: i32, answer: Answer) -> SaveState {
        SaveState::new(revision, answer.clone(), answer)
    }

    #[test]
    fn coalesces_edits_and_sends_latest_only_after_acknowledgement() {
        let mut state = state(4, answer("a"));
        let first = state.update(answer("b")).expect("first save");
        assert_eq!(first.base_revision, 4);
        assert_eq!(state.update(answer("c")), None);

        let SaveOutcome::Continue(second) = state.saved(5) else {
            panic!("latest edit should follow the acknowledgement");
        };
        assert_eq!(second.answer, answer("c"));
        assert_eq!(second.base_revision, 5);
        assert_eq!(state.saved(6), SaveOutcome::Settled);
        assert_eq!(state.phase, Phase::Saved);
        assert!(!state.guards_unload());
    }

    #[test]
    fn transport_retry_uses_exact_uncertain_snapshot_and_base_revision() {
        let mut state = state(7, answer("a"));
        let transmitted = state.update(answer("b")).expect("save");
        state.update(answer("c"));
        state.transport_failed();

        assert!(state.guards_unload());
        assert_eq!(state.retry(), Some(transmitted));
    }

    #[test]
    fn non_advancing_server_revision_requires_reload() {
        let mut state = state(9, answer("a"));
        state.update(answer("b"));

        assert_eq!(state.saved(9), SaveOutcome::Conflict);
        assert_eq!(state.phase, Phase::Conflict);
        assert!(state.guards_unload());
        assert!(!state.may_continue_navigation());
    }

    #[test]
    fn revision_leap_requires_reload_before_queued_edit_can_save() {
        let mut state = state(9, answer("a"));
        state.update(answer("b"));
        state.update(answer("c"));

        assert_eq!(state.saved(11), SaveOutcome::Conflict);
        assert_eq!(state.phase, Phase::Conflict);
        assert!(state.in_flight.is_none());
        assert!(!state.may_continue_navigation());
    }

    #[test]
    fn stale_reply_blocks_finish_even_after_draft_reverts_to_old_answer() {
        let mut state = state(1, answer("a"));
        state.update(answer("b"));
        state.update(answer("a"));

        assert_eq!(state.saved(1), SaveOutcome::Conflict);
        assert_eq!(state.draft, state.acknowledged);
        assert!(state.guards_unload());
        assert!(!state.may_continue_navigation());
    }

    #[test]
    fn pre_mount_edit_is_dirty_against_server_rendered_defaults() {
        let mut state = SaveState::new(3, answer("a"), answer("b"));

        assert!(state.guards_unload());
        assert_eq!(state.start_latest().expect("save").answer, answer("b"));
    }

    #[test]
    fn closed_attempt_releases_deferred_navigation_without_retrying() {
        let mut state = state(2, answer("a"));
        state.update(answer("b"));
        state.close();

        assert_eq!(state.phase, Phase::Closed);
        assert!(!state.guards_unload());
        assert!(state.may_continue_navigation());
        assert_eq!(state.retry(), None);
    }
}
