//! Spaced review session: today's counts, the next card with its kind and
//! source, and the four ratings with the interval each one would schedule.
//! The page stays server-rendered without the shared runtime, like the study
//! plan, because visual cards reveal their answer only on an explicit request.

use crate::{Locale, Recall, visual_recall};
use leptos::prelude::*;

const BLANK: &str = "_____";
/// Planned minutes per due card, as in the study plan.
const MINUTES_PER_CARD: i64 = 2;

pub fn interval_label(locale: Locale, days: i32) -> String {
    match days {
        ..=1 => locale.text("1 day", "1 dia").to_owned(),
        2..=59 => format!("{days} {}", locale.text("days", "dias")),
        60..=729 => format!("{} {}", days / 30, locale.text("months", "meses")),
        _ => format!("{} {}", days / 365, locale.text("years", "anos")),
    }
}

fn kind_label(locale: Locale, kind: &str) -> &'static str {
    match kind {
        "cloze" => locale.text("Cloze", "Lacuna"),
        "visual" => locale.text("Image occlusion", "Imagem com áreas ocultas"),
        _ => locale.text("Question and answer", "Pergunta e resposta"),
    }
}

/// The question with the cloze blank shown as a bracketed gap.
fn question_view(question: String) -> AnyView {
    let mut parts = question
        .split(BLANK)
        .map(str::to_owned)
        .collect::<Vec<_>>()
        .into_iter();
    let first = parts.next().unwrap_or_default();
    let rest = parts
        .map(|part| view! { <span class="cloze-blank" aria-label="lacuna">"[ … ]"</span>{part} })
        .collect_view();
    view! { {first}{rest} }.into_any()
}

fn card_view(locale: Locale, card: Recall) -> AnyView {
    let action = format!("/{}/reviews/{}", locale.code(), card.id);
    let ratings = [
        (1, locale.text("Again", "Errei")),
        (2, locale.text("Hard", "Difícil")),
        (3, locale.text("Good", "Bom")),
        (4, locale.text("Easy", "Fácil")),
    ];
    let intervals = card.intervals.clone();
    let source = card.source.clone().map(|source| {
        view! {
            <a href=format!("/{}/lessons/{}", locale.code(), source.id)>{source.title}</a>
        }
    });
    view! {
        <section class="review-card" aria-labelledby="review-question" data-kind=card.kind.clone()>
            <p class="review-kind"><span>{kind_label(locale, &card.kind)}</span>{source}</p>
            <h2 id="review-question">{question_view(card.question)}</h2>
            {card.mistake_entry.map(|id| view! {
                <a class="mistake-origin-link" href=format!("/{}/mistakes/{id}", locale.code())>
                    {locale.text("View original mistake", "Ver erro de origem")}
                </a>
            })}
            <details class="review-answer">
                <summary>{locale.text("Reveal answer", "Revelar resposta")}</summary>
                <p>{card.answer}</p>
                <form method="post" action=action>
                    <input type="hidden" name="sequence" value=card.sequence/>
                    <input type="hidden" name="csrf" value=card.csrf/>
                    <fieldset>
                        <legend>{locale.text("How well did you recall it?", "Como foi sua recordação?")}</legend>
                        {ratings.into_iter().map(|(rating, label)| {
                            let interval = intervals.get(rating - 1).map(|days| interval_label(locale, *days));
                            let described = interval.as_ref().map(|_| format!("interval-{rating}"));
                            view! {
                                <button type="submit" name="rating" value=rating data-rating=rating
                                    aria-describedby=described.clone()>{label}</button>
                                {interval.map(|interval| view! {
                                    <small class="review-interval" id=described>{interval}</small>
                                })}
                            }
                        }).collect_view()}
                    </fieldset>
                </form>
            </details>
        </section>
    }
    .into_any()
}

pub fn review_screen(
    locale: Locale,
    card: Option<Recall>,
    due_count: i64,
    new_count: i64,
    review_count: i64,
    next_due: Option<String>,
    reveal: bool,
) -> AnyView {
    let summary = if due_count == 0 {
        locale
            .text("No cards due.", "Nenhum cartão pendente.")
            .to_owned()
    } else {
        format!(
            "{}: {due_count} · {} {} min",
            locale.text("Cards due", "Cartões para revisar"),
            locale.text("about", "cerca de"),
            due_count * MINUTES_PER_CARD
        )
    };
    let body = card.map(|card| {
        if card.visual.is_some() {
            let reveal_href = format!("/{}/reviews?reveal={}", locale.code(), card.id);
            let action = format!("/{}/reviews/{}", locale.code(), card.id);
            visual_recall::review_card(
                locale,
                card,
                reveal,
                reveal_href,
                action,
                "visual-review-card",
            )
            .into_any()
        } else {
            card_view(locale, card)
        }
    });
    view! {
        <div class="review-session" data-review="">
            <header class="review-head">
                <h1>{locale.text("Daily reviews", "Revisões diárias")}</h1>
                <p>{summary}</p>
            </header>
            {(due_count > 0).then(|| view! {
                <ul class="review-counts" aria-label=locale.text("Due today", "Para hoje")>
                    <li>{locale.text("New", "Novos")}" "<strong>{new_count}</strong></li>
                    <li>{locale.text("Review", "Revisão")}" "<strong>{review_count}</strong></li>
                </ul>
            })}
            {body}
            <p class="review-keys">{locale.text(
                "Each rating shows the interval the FSRS scheduler would set.",
                "Cada avaliação mostra o intervalo que o FSRS vai definir.")}</p>
            <a href=format!("/{}/reviews/history", locale.code())>{locale.text("Review history", "Histórico de revisões")}</a>
            {next_due.map(|date| view! {
                <p>{format!("{}: {date} UTC", locale.text("Next scheduled review", "Próxima revisão agendada"))}</p>
            })}
        </div>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::Link;

    #[test]
    fn session_shows_counts_kind_source_and_intervals() {
        let card = Recall {
            id: "c1".into(),
            question: "A Pod becomes _____ when selected.".into(),
            answer: "isolated".into(),
            sequence: 2,
            csrf: "seal".into(),
            mistake_entry: None,
            visual: None,
            kind: "cloze".into(),
            intervals: vec![1, 2, 5, 90],
            source: Some(Link {
                id: "e1".into(),
                title: "NetworkPolicy".into(),
            }),
        };
        let html = review_screen(Locale::Portuguese, Some(card), 3, 1, 2, None, false).to_html();
        assert!(html.contains("Cartões para revisar: 3 · cerca de 6 min"));
        assert!(
            html.contains("Novos")
                && html.contains("<strong>1</strong>")
                && html.contains("<strong>2</strong>")
        );
        assert!(html.contains("Lacuna"));
        assert!(html.contains("href=\"/pt-BR/lessons/e1\">NetworkPolicy"));
        assert!(html.contains("class=\"cloze-blank\""));
        assert!(!html.contains("_____"));
        assert!(html.contains("aria-describedby=\"interval-3\">Bom</button>"));
        assert!(html.contains("id=\"interval-3\" class=\"review-interval\">5 dias"));
        assert!(html.contains("id=\"interval-4\" class=\"review-interval\">3 meses"));
        assert!(html.contains("<summary>Revelar resposta</summary>"));
    }

    #[test]
    fn interval_labels_are_compact() {
        assert_eq!(interval_label(Locale::English, 1), "1 day");
        assert_eq!(interval_label(Locale::English, 12), "12 days");
        assert_eq!(interval_label(Locale::English, 95), "3 months");
        assert_eq!(interval_label(Locale::English, 800), "2 years");
    }
}
