//! Highlights on the lesson page. A selection inside the lesson copy becomes a
//! text-quote anchor (passage plus context) that the server stores; on load,
//! each stored quote is located in the rendered text and wrapped in `<mark>`.
//! Offsets are UTF-16 code units, the unit DOM text offsets use.

use crate::highlights_page::{Highlight, locate};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Document, Element, Event, HtmlElement, HtmlTextAreaElement, KeyboardEvent, Node, Request,
    RequestCache, RequestCredentials, RequestInit, RequestMode, Response, Text,
};

const CONTEXT: usize = 32;
const SHOW_TEXT: u32 = 4;

struct Index {
    nodes: Vec<(Text, usize, usize)>,
    text: Vec<u16>,
}

fn index(document: &Document, root: &Element) -> Index {
    let mut nodes = Vec::new();
    let mut text = Vec::new();
    if let Ok(walker) = document.create_tree_walker_with_what_to_show(root, SHOW_TEXT) {
        while let Ok(Some(node)) = walker.next_node() {
            let Ok(node) = node.dyn_into::<Text>() else {
                continue;
            };
            let data: Vec<u16> = node
                .text_content()
                .unwrap_or_default()
                .encode_utf16()
                .collect();
            nodes.push((node, text.len(), data.len()));
            text.extend(data);
        }
    }
    Index { nodes, text }
}

fn is_space(unit: u16) -> bool {
    char::from_u32(u32::from(unit)).is_some_and(char::is_whitespace)
}

/// Wrap `[start, end)` in marks, one per text node it crosses.
fn wrap(document: &Document, index: &Index, start: usize, end: usize, mark: &Highlight) -> bool {
    let mut first = true;
    let mut last: Option<Element> = None;
    for (node, offset, length) in &index.nodes {
        let (offset, length) = (*offset, *length);
        if offset + length <= start || offset >= end {
            continue;
        }
        let from = start.saturating_sub(offset);
        let to = (end - offset).min(length);
        let units: Vec<u16> = index.text[offset + from..offset + to].to_vec();
        if units.iter().all(|&unit| is_space(unit)) {
            continue;
        }
        let mut target = node.clone();
        if from > 0 {
            match target.split_text(from as u32) {
                Ok(rest) => target = rest,
                Err(_) => continue,
            }
        }
        if to - from < length - from {
            let _ = target.split_text((to - from) as u32);
        }
        let Ok(element) = document.create_element("mark") else {
            continue;
        };
        let _ = element.set_attribute("class", "hl");
        let _ = element.set_attribute("data-highlight", &mark.id);
        let _ = element.set_attribute("data-category", &mark.category);
        let _ = element.set_attribute("data-style", &mark.style);
        if mark.note.is_some() {
            let _ = element.set_attribute("data-note", "true");
        }
        if first {
            let _ = element.set_attribute("id", &format!("hl-{}", mark.id));
            first = false;
        }
        let Some(parent) = target.parent_node() else {
            continue;
        };
        let _ = parent.insert_before(&element, Some(&target));
        let _ = element.append_child(&target);
        last = Some(element);
    }
    // The last segment carries the numbered note badge.
    if mark.note.is_some()
        && let Some(last) = last
    {
        let _ = last.set_attribute("data-note-end", "true");
    }
    !first
}

fn unwrap_marks(root: &Element, id: &str) {
    let Ok(marks) = root.query_selector_all(&format!("mark[data-highlight='{id}']")) else {
        return;
    };
    for position in 0..marks.length() {
        let Some(mark) = marks.item(position) else {
            continue;
        };
        let Some(parent) = mark.parent_node() else {
            continue;
        };
        while let Some(child) = mark.first_child() {
            let _ = parent.insert_before(&child, Some(&mark));
        }
        let _ = parent.remove_child(&mark);
        parent.normalize();
    }
}

struct Pending {
    quote: String,
    prefix: String,
    suffix: String,
    section: Option<String>,
    position: i16,
}

/// What happens after a highlight is created from the toolbar.
#[derive(Clone, Copy, PartialEq)]
enum Then {
    Nothing,
    EditNote,
    MakeCard,
}

/// Id of the last `##` heading at or before `node`, with its 1-based number.
fn section_of(root: &Element, node: &Node) -> Option<(String, usize)> {
    let headings = root.query_selector_all("h2[id]").ok()?;
    let mut found = None;
    for position in 0..headings.length() {
        let heading = headings.item(position)?;
        // DOCUMENT_POSITION_FOLLOWING: the node comes after this heading.
        if heading.is_same_node(Some(node)) || heading.compare_document_position(node) & 4 != 0 {
            let heading: Element = heading.dyn_into().ok()?;
            found = heading
                .get_attribute("id")
                .map(|id| (id, position as usize + 1));
        }
    }
    found
}

struct State {
    document: Document,
    root: Element,
    rail: Element,
    toolbar: HtmlElement,
    editor: HtmlElement,
    status: Element,
    edition: String,
    locale: String,
    csrf: String,
    marks: RefCell<Vec<(Highlight, bool)>>,
    pending: RefCell<Option<Pending>>,
    open: RefCell<Option<String>>,
    /// Category chosen in the editor, and the one the toolbar offers first.
    category: RefCell<String>,
    last_category: RefCell<String>,
    style: RefCell<String>,
}

fn label(rail: &Element, name: &str) -> String {
    rail.get_attribute(&format!("data-label-{name}"))
        .unwrap_or_default()
}

fn utf16_len(value: &str) -> usize {
    value.encode_utf16().count()
}

async fn request(method: &str, url: &str, body: Option<String>) -> Result<serde_json::Value, ()> {
    let options = RequestInit::new();
    options.set_method(method);
    if let Some(body) = body {
        options.set_body(&JsValue::from_str(&body));
    }
    options.set_cache(RequestCache::NoStore);
    options.set_credentials(RequestCredentials::SameOrigin);
    options.set_mode(RequestMode::SameOrigin);
    let request = Request::new_with_str_and_init(url, &options).map_err(|_| ())?;
    request
        .headers()
        .set("content-type", "application/json")
        .map_err(|_| ())?;
    request
        .headers()
        .set("accept", "application/json")
        .map_err(|_| ())?;
    let window = web_sys::window().ok_or(())?;
    let response = JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(|_| ())?
        .dyn_into::<Response>()
        .map_err(|_| ())?;
    if !response.ok() {
        return Err(());
    }
    let text = JsFuture::from(response.text().map_err(|_| ())?)
        .await
        .map_err(|_| ())?
        .as_string()
        .ok_or(())?;
    serde_json::from_str(&text).map_err(|_| ())
}

impl State {
    fn announce(&self, message: &str) {
        self.status.set_text_content(Some(message));
    }

    fn anchor(&self, mark: &Highlight) -> bool {
        let found = index(&self.document, &self.root);
        let quote: Vec<u16> = mark.quote.encode_utf16().collect();
        let prefix: Vec<u16> = mark.prefix.encode_utf16().collect();
        let suffix: Vec<u16> = mark.suffix.encode_utf16().collect();
        match locate(&found.text, &quote, &prefix, &suffix) {
            Some(start) => wrap(&self.document, &found, start, start + quote.len(), mark),
            None => false,
        }
    }

    fn render_rail(&self) {
        let marks = self.marks.borrow();
        let Ok(Some(list)) = self.rail.query_selector(".hl-list") else {
            return;
        };
        list.set_inner_html("");
        for (mark, anchored) in marks.iter() {
            let Ok(item) = self.document.create_element("li") else {
                continue;
            };
            let Ok(button) = self.document.create_element("button") else {
                continue;
            };
            let _ = button.set_attribute("type", "button");
            let _ = button.set_attribute("class", "hl-item");
            let _ = button.set_attribute("data-highlight", &mark.id);
            let _ = button.set_attribute("data-category", &mark.category);
            let _ = button.set_attribute("data-style", &mark.style);
            if let Ok(kind) = self.document.create_element("small") {
                let _ = kind.set_attribute("class", "hl-kind");
                kind.set_text_content(Some(&self.describe(mark)));
                let _ = button.append_child(&kind);
            }
            let excerpt: String = mark.quote.chars().take(140).collect();
            let excerpt = if excerpt.len() < mark.quote.len() {
                format!("{excerpt}…")
            } else {
                excerpt
            };
            let Ok(text) = self.document.create_element("span") else {
                continue;
            };
            text.set_text_content(Some(&excerpt));
            let _ = button.append_child(&text);
            if let Some(note) = &mark.note
                && let Ok(small) = self.document.create_element("small")
            {
                small.set_text_content(Some(note));
                let _ = button.append_child(&small);
            }
            if let Some(card) = &mark.card
                && let Ok(small) = self.document.create_element("small")
            {
                let _ = small.set_attribute(
                    "class",
                    if card.due {
                        "hl-card-state due"
                    } else {
                        "hl-card-state"
                    },
                );
                small.set_text_content(Some(&if card.due {
                    label(&self.rail, "card-due")
                } else {
                    format!(
                        "{} {}",
                        label(&self.rail, "card-next"),
                        card.due_on.as_deref().unwrap_or_default()
                    )
                }));
                let _ = button.append_child(&small);
            }
            if !anchored && let Ok(small) = self.document.create_element("small") {
                let _ = small.set_attribute("class", "hl-orphan");
                small.set_text_content(Some(&label(&self.rail, "orphan")));
                let _ = button.append_child(&small);
            }
            let _ = item.append_child(&button);
            let _ = list.append_child(&item);
        }
        // The count sits in the "Highlights" tab, outside the panel.
        if let Ok(Some(count)) = self.document.query_selector("[data-highlight-count]") {
            count.set_text_content(Some(&if marks.is_empty() {
                String::new()
            } else {
                marks.len().to_string()
            }));
        }
        let _ = self
            .rail
            .set_attribute("data-count", &marks.len().to_string());
    }

    /// "§02 · 40% · Exam trap · underlined" for the rail.
    fn describe(&self, mark: &Highlight) -> String {
        let mut parts = Vec::new();
        if let Some(section) = &mark.section
            && let Ok(headings) = self.root.query_selector_all("h2[id]")
        {
            for position in 0..headings.length() {
                if let Some(heading) = headings
                    .item(position)
                    .and_then(|node| node.dyn_into::<Element>().ok())
                    && heading.get_attribute("id").as_deref() == Some(section.as_str())
                {
                    parts.push(format!("§{:02}", position + 1));
                }
            }
        }
        if let Some(position) = mark.position {
            parts.push(format!("{position}%"));
        }
        let mut kind = label(&self.rail, &mark.category);
        if mark.style == "underline" {
            kind = format!("{kind} · {}", label(&self.rail, "underlined"));
        }
        parts.push(kind);
        parts.join(" · ")
    }

    fn hide_toolbar(&self) {
        let _ = self.toolbar.set_attribute("hidden", "");
        self.pending.replace(None);
    }

    /// Position a floating panel in document coordinates, kept inside the
    /// viewport. `centered` panels are centred on `left` (the toolbar uses
    /// `translateX(-50%)`); others start at `left`. Call after unhiding, so
    /// the width is known.
    fn place(&self, element: &HtmlElement, top: f64, left: f64, centered: bool) {
        let (x, y) = web_sys::window()
            .map(|window| {
                (
                    window.scroll_x().unwrap_or(0.0),
                    window.scroll_y().unwrap_or(0.0),
                )
            })
            .unwrap_or((0.0, 0.0));
        let viewport = self
            .document
            .document_element()
            .map_or(1024.0, |root| f64::from(root.client_width()));
        let width = f64::from(element.offset_width()).min(viewport - 16.0);
        let (low, high) = if centered {
            (8.0 + width / 2.0, viewport - 8.0 - width / 2.0)
        } else {
            (8.0, viewport - 8.0 - width)
        };
        let left = x + left.clamp(low, high.max(low));
        let style = element.style();
        let _ = style.set_property("top", &format!("{}px", (top + y).max(0.0)));
        let _ = style.set_property("left", &format!("{left}px"));
    }

    /// Show the toolbar for the current selection, if it lies in the lesson copy.
    fn selection_changed(&self) {
        let Some(selection) =
            web_sys::window().and_then(|window| window.get_selection().ok().flatten())
        else {
            return;
        };
        if selection.is_collapsed() || selection.range_count() == 0 {
            self.hide_toolbar();
            return;
        }
        let Ok(range) = selection.get_range_at(0) else {
            return;
        };
        let Ok(common) = range.common_ancestor_container() else {
            return;
        };
        if !self.root.contains(Some(&common)) {
            self.hide_toolbar();
            return;
        }
        let Ok(before) = self.document.create_range() else {
            return;
        };
        let _ = before.select_node_contents(&self.root);
        let (Ok(start_node), Ok(start_offset), Ok(end_node), Ok(end_offset)) = (
            range.start_container(),
            range.start_offset(),
            range.end_container(),
            range.end_offset(),
        ) else {
            return;
        };
        if before.set_end(&start_node, start_offset).is_err() {
            return;
        }
        let mut start = utf16_len(&String::from(before.to_string()));
        if before.set_end(&end_node, end_offset).is_err() {
            return;
        }
        let mut end = utf16_len(&String::from(before.to_string()));
        let found = index(&self.document, &self.root);
        end = end.min(found.text.len());
        while start < end && is_space(found.text[start]) {
            start += 1;
        }
        while end > start && is_space(found.text[end - 1]) {
            end -= 1;
        }
        if end <= start || end - start > 2000 {
            self.hide_toolbar();
            return;
        }
        let text = &found.text;
        let section = section_of(&self.root, &start_node).map(|(id, _)| id);
        let position = (start * 100 / text.len().max(1)).min(100) as i16;
        self.pending.replace(Some(Pending {
            quote: String::from_utf16_lossy(&text[start..end]),
            prefix: String::from_utf16_lossy(&text[start.saturating_sub(CONTEXT)..start]),
            suffix: String::from_utf16_lossy(&text[end..(end + CONTEXT).min(text.len())]),
            section,
            position,
        }));
        let offered = self.last_category.borrow().clone();
        press(
            &self.toolbar,
            "[data-kind='create']",
            "data-category",
            &offered,
        );
        let rect = range.get_bounding_client_rect();
        let _ = self.toolbar.remove_attribute("hidden");
        self.place(
            &self.toolbar,
            rect.top() - 56.0,
            rect.left() + rect.width() / 2.0,
            true,
        );
    }

    fn insert(&self, mark: Highlight) {
        let anchored = self.anchor(&mark);
        self.marks.borrow_mut().push((mark, anchored));
        self.render_rail();
    }

    fn find(&self, id: &str) -> Option<Highlight> {
        self.marks
            .borrow()
            .iter()
            .find(|(mark, _)| mark.id == id)
            .map(|(mark, _)| mark.clone())
    }

    fn set_editor_category(&self, category: &str) {
        self.category.replace(category.to_owned());
        press(
            &self.editor,
            "[data-kind='edit']",
            "data-category",
            category,
        );
    }

    fn set_editor_style(&self, style: &str) {
        self.style.replace(style.to_owned());
        press(&self.editor, "[data-style]", "data-style", style);
    }

    fn open_editor(&self, id: &str, focus_note: bool) {
        let Some(mark) = self.find(id) else {
            return;
        };
        self.hide_toolbar();
        self.open.replace(Some(id.to_owned()));
        if let Ok(Some(quote)) = self.editor.query_selector("[data-part='quote']") {
            quote.set_text_content(Some(&mark.quote));
        }
        if let Ok(Some(card)) = self.editor.query_selector("[data-part='card']") {
            let _ = card.set_attribute(
                "href",
                &format!(
                    "/{}/lessons/{}/cards/new?highlight={}",
                    self.locale, self.edition, mark.id
                ),
            );
        }
        self.set_editor_category(&mark.category);
        self.set_editor_style(&mark.style);
        let note = self.note_field();
        if let Some(note) = &note {
            note.set_value(mark.note.as_deref().unwrap_or(""));
        }
        let anchor = self
            .root
            .query_selector(&format!("mark[data-highlight='{id}']"))
            .ok()
            .flatten()
            .or_else(|| {
                self.rail
                    .query_selector(&format!("[data-highlight='{id}']"))
                    .ok()
                    .flatten()
            });
        let _ = self.editor.remove_attribute("hidden");
        if let Some(anchor) = anchor {
            let rect = anchor.get_bounding_client_rect();
            self.place(&self.editor, rect.bottom() + 10.0, rect.left(), false);
        }
        if focus_note {
            if let Some(note) = note {
                let _ = note.focus();
            }
        } else if let Ok(Some(first)) = self.editor.query_selector("[data-kind='edit']")
            && let Ok(first) = first.dyn_into::<HtmlElement>()
        {
            let _ = first.focus();
        }
    }

    fn note_field(&self) -> Option<HtmlTextAreaElement> {
        self.editor
            .query_selector("textarea")
            .ok()
            .flatten()
            .and_then(|field| field.dyn_into().ok())
    }

    fn close_editor(&self) {
        let _ = self.editor.set_attribute("hidden", "");
        if let Some(id) = self.open.replace(None)
            && let Ok(Some(item)) = self
                .rail
                .query_selector(&format!("button[data-highlight='{id}']"))
            && let Ok(item) = item.dyn_into::<HtmlElement>()
        {
            let _ = item.focus();
        }
    }

    fn replace(&self, updated: Highlight) {
        unwrap_marks(&self.root, &updated.id);
        let anchored = self.anchor(&updated);
        if let Some(entry) = self
            .marks
            .borrow_mut()
            .iter_mut()
            .find(|(mark, _)| mark.id == updated.id)
        {
            *entry = (updated, anchored);
        }
        self.render_rail();
    }

    fn remove(&self, id: &str) {
        unwrap_marks(&self.root, id);
        self.marks.borrow_mut().retain(|(mark, _)| mark.id != id);
        self.render_rail();
    }
}

/// Set `aria-pressed` on the buttons under `scope` whose `attribute` equals `value`.
fn press(scope: &Element, selector: &str, attribute: &str, value: &str) {
    if let Ok(buttons) = scope.query_selector_all(selector) {
        for position in 0..buttons.length() {
            if let Some(button) = buttons
                .item(position)
                .and_then(|node| node.dyn_into::<Element>().ok())
            {
                let pressed = button.get_attribute(attribute).as_deref() == Some(value);
                let _ =
                    button.set_attribute("aria-pressed", if pressed { "true" } else { "false" });
            }
        }
    }
}

fn copy(state: &Rc<State>) {
    let Some(pending) = state.pending.borrow_mut().take() else {
        return;
    };
    let _ = state.toolbar.set_attribute("hidden", "");
    let Some(window) = web_sys::window() else {
        return;
    };
    let promise = window.navigator().clipboard().write_text(&pending.quote);
    let state = Rc::clone(state);
    spawn_local(async move {
        if JsFuture::from(promise).await.is_ok() {
            state.announce(&label(&state.rail, "copied"));
        }
    });
}

fn create(state: &Rc<State>, category: &str, style: &str, then: Then) {
    let Some(pending) = state.pending.borrow_mut().take() else {
        return;
    };
    let _ = state.toolbar.set_attribute("hidden", "");
    state.last_category.replace(category.to_owned());
    let body = serde_json::json!({
        "csrf": state.csrf, "quote": pending.quote, "prefix": pending.prefix,
        "suffix": pending.suffix, "category": category, "style": style,
        "section": pending.section, "position": pending.position,
    })
    .to_string();
    let url = format!("/api/lessons/{}/highlights", state.edition);
    let state = Rc::clone(state);
    spawn_local(async move {
        let made = request("POST", &url, Some(body))
            .await
            .ok()
            .and_then(|value| {
                serde_json::from_value::<Highlight>(value.get("highlight")?.clone()).ok()
            });
        match made {
            Some(mark) => {
                if let Some(selection) =
                    web_sys::window().and_then(|window| window.get_selection().ok().flatten())
                {
                    let _ = selection.remove_all_ranges();
                }
                let id = mark.id.clone();
                state.insert(mark);
                state.announce(&label(&state.rail, "saved"));
                match then {
                    Then::EditNote => state.open_editor(&id, true),
                    Then::MakeCard => {
                        if let Some(window) = web_sys::window() {
                            let _ = window.location().assign(&format!(
                                "/{}/lessons/{}/cards/new?highlight={id}",
                                state.locale, state.edition
                            ));
                        }
                    }
                    Then::Nothing => {}
                }
            }
            None => state.announce(&label(&state.rail, "failed")),
        }
    });
}

fn change(state: &Rc<State>, action: &'static str) {
    let Some(id) = state.open.borrow().clone() else {
        return;
    };
    let note = state
        .note_field()
        .map(|field| field.value())
        .unwrap_or_default();
    let body = serde_json::json!({
        "csrf": state.csrf, "action": action, "category": *state.category.borrow(),
        "style": *state.style.borrow(), "note": note,
    })
    .to_string();
    let url = format!("/api/highlights/{id}");
    let state = Rc::clone(state);
    spawn_local(async move {
        match request("POST", &url, Some(body)).await {
            Ok(value)
                if action == "remove"
                    && value.get("status").and_then(|s| s.as_str()) == Some("removed") =>
            {
                state.close_editor();
                state.remove(&id);
                state.announce(&label(&state.rail, "removed"));
            }
            Ok(value) => match value
                .get("highlight")
                .cloned()
                .map(serde_json::from_value::<Highlight>)
            {
                Some(Ok(mark)) => {
                    state.close_editor();
                    state.replace(mark);
                    state.announce(&label(&state.rail, "updated"));
                }
                _ => state.announce(&label(&state.rail, "failed")),
            },
            Err(()) => state.announce(&label(&state.rail, "failed")),
        }
    });
}

fn listen(target: &web_sys::EventTarget, event: &str, handler: impl Fn(Event) + 'static) {
    let closure = Closure::<dyn Fn(Event)>::new(handler);
    let _ = target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
    closure.forget();
}

fn closest_attribute(event: &Event, selector: &str, attribute: &str) -> Option<String> {
    event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        .and_then(|element| element.closest(selector).ok().flatten())
        .and_then(|element| element.get_attribute(attribute))
}

fn inside(event: &Event, element: &Element) -> bool {
    event
        .target()
        .and_then(|target| target.dyn_into::<Node>().ok())
        .is_some_and(|node| element.contains(Some(&node)))
}

/// Mount highlights when the lesson page rendered its highlight tools.
pub fn mount(document: &Document, locale: &str) -> bool {
    let (Some(rail), Ok(Some(root))) = (
        document.get_element_by_id("lesson-highlights"),
        document.query_selector(".lesson-copy"),
    ) else {
        return false;
    };
    let (Some(toolbar), Some(editor), Some(status)) = (
        document
            .get_element_by_id("hl-toolbar")
            .and_then(|e| e.dyn_into::<HtmlElement>().ok()),
        document
            .get_element_by_id("hl-editor")
            .and_then(|e| e.dyn_into::<HtmlElement>().ok()),
        document.get_element_by_id("hl-status"),
    ) else {
        return false;
    };
    let (Some(edition), Some(csrf)) = (
        rail.get_attribute("data-edition"),
        rail.get_attribute("data-csrf"),
    ) else {
        return false;
    };
    // Floating panels are positioned against the document.
    if let Some(body) = document.body() {
        let _ = body.append_child(&toolbar);
        let _ = body.append_child(&editor);
    }
    let state = Rc::new(State {
        document: document.clone(),
        root,
        rail,
        toolbar,
        editor,
        status,
        edition,
        locale: locale.to_owned(),
        csrf,
        marks: RefCell::new(Vec::new()),
        pending: RefCell::new(None),
        open: RefCell::new(None),
        category: RefCell::new("concept".to_owned()),
        last_category: RefCell::new("concept".to_owned()),
        style: RefCell::new("highlight".to_owned()),
    });

    for event in ["mouseup", "keyup", "touchend"] {
        let state = Rc::clone(&state);
        listen(document, event, move |event| {
            if inside(&event, &state.toolbar) || inside(&event, &state.editor) {
                return;
            }
            if let Some(key) = event.dyn_ref::<KeyboardEvent>()
                && key.key() == "Escape"
            {
                state.hide_toolbar();
                state.close_editor();
                return;
            }
            state.selection_changed();
        });
    }
    // Keep the selection while pressing toolbar buttons.
    listen(&state.toolbar, "mousedown", |event| event.prevent_default());
    {
        let state_ref = Rc::clone(&state);
        listen(&state.toolbar, "click", move |event| {
            if let Some(category) = closest_attribute(&event, "[data-category]", "data-category") {
                create(&state_ref, &category, "highlight", Then::Nothing);
                return;
            }
            let offered = state_ref.last_category.borrow().clone();
            match closest_attribute(&event, "[data-action]", "data-action").as_deref() {
                Some("underline") => create(&state_ref, &offered, "underline", Then::Nothing),
                Some("note") => create(&state_ref, &offered, "highlight", Then::EditNote),
                Some("card") => create(&state_ref, &offered, "highlight", Then::MakeCard),
                Some("copy") => copy(&state_ref),
                _ => {}
            }
        });
    }
    {
        let state_ref = Rc::clone(&state);
        listen(&state.editor, "click", move |event| {
            if let Some(category) = closest_attribute(&event, "[data-kind='edit']", "data-category")
            {
                state_ref.set_editor_category(&category);
                return;
            }
            if let Some(style) = closest_attribute(&event, "[data-style]", "data-style") {
                state_ref.set_editor_style(&style);
                return;
            }
            match closest_attribute(&event, "[data-action]", "data-action").as_deref() {
                Some("save") => change(&state_ref, "update"),
                Some("remove") => change(&state_ref, "remove"),
                Some("close") => state_ref.close_editor(),
                _ => {}
            }
        });
    }
    {
        let state_ref = Rc::clone(&state);
        listen(&state.editor, "keydown", move |event| {
            if let Some(key) = event.dyn_ref::<KeyboardEvent>() {
                if key.key() == "Escape" {
                    state_ref.close_editor();
                } else if key.key() == "Enter" && (key.meta_key() || key.ctrl_key()) {
                    change(&state_ref, "update");
                }
            }
        });
    }
    {
        let state_ref = Rc::clone(&state);
        listen(&state.root, "click", move |event| {
            let collapsed = web_sys::window()
                .and_then(|window| window.get_selection().ok().flatten())
                .is_none_or(|selection| selection.is_collapsed());
            if collapsed && let Some(id) = closest_attribute(&event, "mark.hl", "data-highlight") {
                state_ref.open_editor(&id, false);
            }
        });
    }
    {
        let state_ref = Rc::clone(&state);
        listen(&state.rail, "click", move |event| {
            if let Some(id) = closest_attribute(&event, "button.hl-item", "data-highlight") {
                if let Ok(Some(mark)) = state_ref
                    .root
                    .query_selector(&format!("mark[data-highlight='{id}']"))
                {
                    mark.scroll_into_view();
                }
                state_ref.open_editor(&id, false);
            }
        });
    }

    let url = format!("/api/lessons/{}/highlights", state.edition);
    spawn_local(async move {
        let Ok(value) = request("GET", &url, None).await else {
            return;
        };
        let marks: Vec<Highlight> = value
            .get("highlights")
            .cloned()
            .and_then(|list| serde_json::from_value(list).ok())
            .unwrap_or_default();
        for mark in marks {
            let anchored = state.anchor(&mark);
            state.marks.borrow_mut().push((mark, anchored));
        }
        state.render_rail();
        let _ = state.rail.set_attribute("data-ready", "true");
        // Links from "My highlights" point at #hl-<id>; marks exist only now.
        if let Some(hash) = web_sys::window().and_then(|window| window.location().hash().ok())
            && let Some(id) = hash.strip_prefix("#hl-")
            && let Ok(Some(mark)) = state
                .root
                .query_selector(&format!("mark[data-highlight='{id}']"))
        {
            mark.scroll_into_view();
            let _ = mark.class_list().add_1("hl-flash");
        }
    });
    true
}
