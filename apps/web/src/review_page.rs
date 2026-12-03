//! Spaced review session: today's counts, the next card with its kind and
//! source, and the four ratings with the interval each one would schedule.
//! The page stays server-rendered without the shared runtime, like the study
//! plan, because visual cards reveal their answer only on an explicit request.

use crate::{Locale, Recall, visual_recall};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// A group of cards: one curriculum domain, or the error notebook.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Deck {
    pub key: String,
    #[serde(default)]
    pub program: Option<String>,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    pub due: i64,
    pub total: i64,
}

pub fn deck_label(locale: Locale, deck: &Deck) -> String {
    if deck.key == "mistakes" {
        return locale.text("Error notebook", "Caderno de erros").to_owned();
    }
    let domain = deck
        .title
        .clone()
        .or_else(|| deck.domain.as_deref().map(|id| id.replace(['-', '_'], " ")))
        .unwrap_or_default();
    match &deck.program {
        Some(program) => format!("{program} · {domain}"),
        None => domain,
    }
}

/// Everything the review page shows.
pub struct Session {
    pub card: Option<Recall>,
    pub due_count: i64,
    pub new_count: i64,
    pub review_count: i64,
    pub next_due: Option<String>,
    pub reveal: bool,
    pub decks: Vec<Deck>,
    /// The selected deck key; all decks when absent.
    pub deck: Option<String>,
}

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
        "command" => locale.text("Typed command", "Comando digitado"),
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

fn card_view(locale: Locale, card: Recall, deck: Option<String>) -> AnyView {
    let action = format!("/{}/reviews/{}", locale.code(), card.id);
    let checked = card.typed_matches;
    let typed = (card.kind == "command").then(|| {
        view! {
            <form class="review-typed" method="get" action=format!("/{}/reviews", locale.code())>
                {deck.clone().map(|deck| view! { <input type="hidden" name="deck" value=deck/> })}
                <label for="review-typed">{locale.text("Type the command as you would in the terminal",
                    "Digite o comando como faria no terminal")}</label>
                <span class="review-prompt"><span aria-hidden="true">"$"</span>
                    <input type="text" id="review-typed" name="typed" spellcheck="false" autocomplete="off"
                        autocapitalize="off" maxlength="2000" value=card.typed.clone().unwrap_or_default()/></span>
                <button type="submit">{locale.text("Check", "Verificar")}</button>
                {checked.map(|matches| view! {
                    <p class="review-check" class:match=matches role="status">{if matches {
                        locale.text("Matches the answer.", "Confere com a resposta.")
                    } else {
                        locale.text("Different from the expected answer.", "Diferente da resposta esperada.")
                    }}</p>
                })}
            </form>
        }
    });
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
            {typed}
            <details class="review-answer" open=checked.is_some()>
                <summary>{locale.text("Reveal answer", "Revelar resposta")}</summary>
                <p>{card.answer}</p>
                <form method="post" action=action>
                    <input type="hidden" name="sequence" value=card.sequence/>
                    <input type="hidden" name="csrf" value=card.csrf/>
                    {deck.map(|deck| view! { <input type="hidden" name="deck" value=deck/> })}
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

pub fn review_screen(locale: Locale, session: Session) -> AnyView {
    let Session {
        card,
        due_count,
        new_count,
        review_count,
        next_due,
        reveal,
        decks,
        deck,
    } = session;
    let base = format!("/{}/reviews", locale.code());
    let deck_nav = (!decks.is_empty()).then(|| {
        let all = deck.is_none();
        view! {
            <nav class="review-decks" aria-label=locale.text("Decks", "Baralhos")>
                <ul>
                    <li><a href=base.clone() aria-current=all.then_some("page")>
                        {locale.text("All decks", "Todos os baralhos")}</a></li>
                    {decks.iter().map(|item| {
                        let current = deck.as_deref() == Some(item.key.as_str());
                        let mut query = String::new();
                        for byte in item.key.bytes() {
                            if byte.is_ascii_alphanumeric() || b"-_.".contains(&byte) {
                                query.push(byte as char);
                            } else {
                                query.push_str(&format!("%{byte:02X}"));
                            }
                        }
                        view! {
                            <li><a href=format!("{base}?deck={query}") aria-current=current.then_some("page")>
                                <span>{deck_label(locale, item)}</span>
                                <small>{format!("{} · {}", item.due, item.total)}</small>
                            </a></li>
                        }
                    }).collect_view()}
                </ul>
            </nav>
        }
    });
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
            card_view(locale, card, deck.clone())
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
            {deck_nav}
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
            typed: None,
            typed_matches: None,
        };
        let html = review_screen(
            Locale::Portuguese,
            Session {
                card: Some(card),
                due_count: 3,
                new_count: 1,
                review_count: 2,
                next_due: None,
                reveal: false,
                decks: vec![],
                deck: None,
            },
        )
        .to_html();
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
    fn command_cards_and_decks() {
        let card = Recall {
            id: "c2".into(),
            question: "Scale web to 5 replicas".into(),
            answer: "kubectl scale deploy/web --replicas=5".into(),
            sequence: 1,
            csrf: "seal".into(),
            mistake_entry: None,
            visual: None,
            kind: "command".into(),
            intervals: vec![1, 1, 3, 8],
            source: None,
            typed: Some("kubectl scale deploy/web --replicas=5".into()),
            typed_matches: Some(true),
        };
        let decks = vec![
            Deck {
                key: "p1:setup".into(),
                program: Some("CKS".into()),
                domain: Some("setup".into()),
                title: Some("Cluster Setup".into()),
                due: 2,
                total: 5,
            },
            Deck {
                key: "mistakes".into(),
                program: None,
                domain: None,
                title: None,
                due: 1,
                total: 1,
            },
        ];
        let html = review_screen(
            Locale::English,
            Session {
                card: Some(card),
                due_count: 2,
                new_count: 2,
                review_count: 0,
                next_due: None,
                reveal: false,
                decks,
                deck: Some("p1:setup".into()),
            },
        )
        .to_html();
        assert!(html.contains("Typed command"));
        assert!(html.contains("name=\"typed\""));
        assert!(html.contains("Matches the answer."));
        assert!(
            html.contains("<details open class=\"review-answer\"")
                || html.contains("<details class=\"review-answer\" open")
        );
        assert!(html.contains("href=\"/en-US/reviews?deck=p1%3Asetup\" aria-current=\"page\""));
        assert!(html.contains("CKS · Cluster Setup"));
        assert!(html.contains("Error notebook"));
        assert_eq!(html.matches("name=\"deck\" value=\"p1:setup\"").count(), 2);
    }

    #[test]
    fn interval_labels_are_compact() {
        assert_eq!(interval_label(Locale::English, 1), "1 day");
        assert_eq!(interval_label(Locale::English, 12), "12 days");
        assert_eq!(interval_label(Locale::English, 95), "3 months");
        assert_eq!(interval_label(Locale::English, 800), "2 years");
    }
}
