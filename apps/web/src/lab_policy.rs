use super::{LabPolicyForm, Locale, textarea_text};
use leptos::prelude::*;

#[component]
pub(super) fn Screen(locale: Locale, form: LabPolicyForm) -> impl IntoView {
    let lesson = format!("/{}/lessons/{}", locale.code(), form.edition);
    let labs = format!("{lesson}/labs");
    let action = format!("{labs}/kubernetes/{}", form.scenario);
    view! {
        <article class="lab-sheet lab-policy">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=lesson>{form.lesson_title}</a>
                <span aria-hidden="true">"/"</span>
                <a href=labs>{locale.text("Laboratories", "Laboratórios")}</a>
            </nav>
            <div class="lab-heading"><h1>{form.title}</h1></div>
            <div class="lab-policy-grid">
                <aside class="lab-policy-brief" aria-labelledby="lab-policy-task">
                    <h2 id="lab-policy-task">{locale.text("Task", "Tarefa")}</h2>
                    <p class="task-copy">{form.instructions}</p>
                    <div id="lab-policy-format" class="lab-policy-format">
                        <h3>{locale.text("Policy format", "Formato da política")}</h3>
                        <p>{locale.text(
                            "Write a JSON object with a rules array. Each rule has a resources array and a verbs array.",
                            "Escreva um objeto JSON com uma lista rules. Cada regra tem uma lista resources e uma lista verbs.",
                        )}</p>
                        <dl>
                            <div><dt><code>"resources"</code></dt><dd><code>"configmaps"</code>", "<code>"secrets"</code>", "<code>"pods"</code></dd></div>
                            <div><dt><code>"verbs"</code></dt><dd><code>"get"</code>", "<code>"list"</code>", "<code>"watch"</code>", "<code>"create"</code></dd></div>
                        </dl>
                        <p>{locale.text(
                            "The lab assigns the service account and namespace.",
                            "O laboratório define a conta de serviço e o namespace.",
                        )}</p>
                    </div>
                </aside>
                <form method="post" action=action class="lab-policy-editor">
                    <input type="hidden" name="request" value=form.request/>
                    <input type="hidden" name="csrf" value=form.csrf/>
                    <label for="lab-policy-input">{locale.text("RBAC policy in JSON", "Política RBAC em JSON")}</label>
                    {form.invalid.then(|| view! {
                        <p id="lab-policy-error" class="lab-policy-error" role="alert">{locale.text(
                            "Check the JSON syntax and the supported resources and verbs.",
                            "Confira a sintaxe JSON e os recursos e verbos aceitos.",
                        )}</p>
                    })}
                    <textarea id="lab-policy-input" name="policy" rows="13" maxlength="8192" required
                        spellcheck="false" autocapitalize="off" autocomplete="off"
                        aria-invalid=form.invalid.then_some("true")
                        aria-describedby=if form.invalid { "lab-policy-error lab-policy-format" } else { "lab-policy-format" }
                        placeholder="{\"rules\": []}">{textarea_text(&form.policy)}</textarea>
                    <button type="submit">{locale.text("Submit policy for assessment", "Enviar política para avaliação")}</button>
                </form>
            </div>
        </article>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Page, render};

    #[test]
    fn the_native_form_preserves_invalid_input_as_escaped_text_in_both_locales() {
        let form = LabPolicyForm {
            edition: "edition".into(),
            lesson_title: "Manifestos".into(),
            scenario: "scenario".into(),
            title: "Scoped ConfigMap access".into(),
            instructions: "Keep the scope narrow.".into(),
            request: "request".into(),
            csrf: "form-token".into(),
            policy: "</textarea><script>unsafe()</script>".into(),
            invalid: true,
        };
        for (locale, name) in [
            (Locale::English, "RBAC policy in JSON"),
            (Locale::Portuguese, "Política RBAC em JSON"),
        ] {
            let html = render(locale, Page::LabPolicy(Box::new(form.clone())));
            assert!(html.contains(&format!(
                "/{}/lessons/edition/labs/kubernetes/scenario",
                locale.code()
            )));
            assert!(html.contains(name));
            assert!(html.contains("aria-invalid=\"true\""));
            assert!(html.contains("role=\"alert\""));
            assert!(html.contains("&lt;/textarea&gt;&lt;script&gt;"));
            assert!(!html.contains("<script>unsafe()</script>"));
        }
    }
}
