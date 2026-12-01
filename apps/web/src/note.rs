use crate::Locale;
use leptos::prelude::*;

#[component]
pub fn Editor(
    locale: Locale,
    revision: i32,
    body: String,
    csrf: String,
    draft_key: String,
    history: Vec<(i32, String)>,
) -> impl IntoView {
    let pending = RwSignal::new(None::<String>);
    let text = RwSignal::new(body.clone());
    let key = StoredValue::new(draft_key);
    #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
    Effect::new(move |_| {
        if let Ok(Some(storage)) = window().session_storage()
            && let Ok(Some(value)) = storage.get_item(&key.get_value())
        {
            if value == text.get_untracked() {
                let _ = storage.remove_item(&key.get_value());
            } else {
                pending.set(Some(value));
            }
        }
    });
    let remember = move |value: &str| {
        #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
        if let Ok(Some(storage)) = window().session_storage() {
            let _ = storage.set_item(&key.get_value(), value);
        }
        #[cfg(not(all(target_arch = "wasm32", feature = "hydrate")))]
        let _ = (key, value);
    };
    view! {
        {move || pending.get().map(|saved| view! {
            <aside>
                <p>{locale.text("This tab has an unsaved draft.","Esta aba tem um rascunho não salvo.")}</p>
                <pre>{saved.clone()}</pre>
                <button type="button" on:click=move |_| {text.set(saved.clone()); pending.set(None);}>
                    {locale.text("Recover draft","Recuperar rascunho")}
                </button>
                <button type="button" on:click=move |_| {remember(&text.get_untracked()); pending.set(None);}>
                    {locale.text("Discard draft","Descartar rascunho")}
                </button>
            </aside>
        })}
        <form method="post">
            <input type="hidden" name="csrf" value=csrf/>
            <input type="hidden" name="revision" value=revision/>
            <label for="note-body">{locale.text("Your note","Sua nota")}</label>
            <textarea id="note-body" name="body" required rows="8" prop:value=move || text.get()
                on:input=move |event| {
                    let value = event_target_value(&event);
                    remember(&value); text.set(value); pending.set(None);
                }>{super::textarea_text(&body)}</textarea>
            <button type="submit">{locale.text("Save note","Salvar nota")}</button>
        </form>
        <details><summary>{locale.text("Recent revisions","Revisões recentes")}</summary>
            {history.into_iter().map(|(version,previous)| view! {
                <details><summary>{version}</summary><pre>{previous.clone()}</pre>
                    <button type="button" on:click=move |_| {
                        remember(&previous); text.set(previous.clone()); pending.set(None);
                    }>{locale.text("Use this revision","Usar esta revisão")}</button>
                </details>
            }).collect_view()}
        </details>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    #[test]
    fn note_body_stays_inside_the_native_textarea() {
        let body = "Café 🦀 & < > \"'\n</textarea><span data-note-marker>inert</span> &amp;";
        let html = view! {
            <Editor
                locale=Locale::Portuguese
                revision=7
                body=body.to_owned()
                csrf="test-csrf".to_owned()
                draft_key="test-draft".to_owned()
                history=vec![(6, "Past & saved".to_owned())]
            />
        }
        .to_html();

        assert!(html.contains(
            "Café 🦀 &amp; &lt; &gt; \"'\n&lt;/textarea&gt;&lt;span data-note-marker&gt;inert&lt;/span&gt; &amp;amp;"
        ));
        assert_eq!(html.matches("<textarea").count(), 1);
        assert_eq!(html.matches("</textarea>").count(), 1);
        assert!(!html.contains("<span data-note-marker>"));
        assert!(html.contains("name=\"body\""));
        assert!(html.contains("name=\"revision\" value=\"7\""));
        assert!(html.contains("Salvar nota"));
        assert!(html.contains("Past &amp; saved"));
        assert!(html.contains("Usar esta revisão"));
    }
}
