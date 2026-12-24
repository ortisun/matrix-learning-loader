//! Spaced review session: today's counts, the next card with its kind and
//! source, and the four ratings with the interval each one would schedule.
//! The page stays server-rendered without the shared runtime, like the study
//! plan, because visual cards reveal their answer only on an explicit request.

use crate::lesson_text::rich_text;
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
    if deck.key.starts_with("topic:") {
        return deck.program.clone().unwrap_or_default();
    }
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

/// The learner's study techniques beside the session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Techniques {
    /// 85, 90 or 95; `None` keeps each card's own target.
    pub retention: Option<u8>,
    pub interleave: bool,
    pub elaboration: bool,
    pub csrf: String,
    pub pomodoro: Pomodoro,
    pub feynman: Option<Feynman>,
}

impl Default for Techniques {
    fn default() -> Self {
        Self {
            retention: None,
            interleave: true,
            elaboration: false,
            csrf: String::new(),
            pomodoro: Pomodoro::default(),
            feynman: None,
        }
    }
}

/// The Pomodoro clock as of this page load.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pomodoro {
    pub started: bool,
    pub running: bool,
    /// 1 to 4.
    pub cycle: u32,
    pub focus: bool,
    /// Seconds spent in the current phase.
    pub spent: u32,
    /// Seconds left in the current phase.
    pub remaining: u32,
    pub csrf: String,
}

impl Default for Pomodoro {
    fn default() -> Self {
        Self {
            started: false,
            running: false,
            cycle: 1,
            focus: true,
            spent: 0,
            remaining: 25 * 60,
            csrf: String::new(),
        }
    }
}

/// Explain the current card's lesson in plain words, saved as a notebook note.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Feynman {
    /// The id of the note the form creates.
    pub note: String,
    pub csrf: String,
    pub concept: String,
    /// The lesson edition to compare with.
    pub lesson: String,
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
    pub techniques: Techniques,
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
        .map(|part| view! { <span class="cloze-blank" aria-label="lacuna">"[ … ]"</span>{rich_text(&part)} })
        .collect_view();
    view! { {rich_text(&first)}{rest} }.into_any()
}

fn card_view(locale: Locale, card: Recall, deck: Option<String>, elaboration: bool) -> AnyView {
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
                <p>{rich_text(&card.answer)}</p>
                {elaboration.then(|| view! {
                    <p class="review-elaboration">{locale.text(
                        "Elaborate: why is this true, and how does it connect to something you already know?",
                        "Elabore: por que isso é verdade, e como se liga a algo que você já sabe?")}</p>
                })}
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

fn clock_text(seconds: u32) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn techniques_view(locale: Locale, techniques: Techniques, deck: Option<String>) -> AnyView {
    let code = locale.code();
    let Techniques {
        retention,
        interleave,
        elaboration,
        csrf,
        pomodoro,
        feynman,
    } = techniques;
    let toggles = [
        ("interleave", interleave, locale.text("Interleaving", "Intercalação"), locale.text(
            "Mix lessons in the same session instead of finishing one block at a time.",
            "Mistura aulas na mesma sessão em vez de estudar um bloco por vez.")),
        ("elaboration", elaboration, locale.text("Elaboration", "Elaboração"), locale.text(
            "After the answer, explain why it is true and connect it to what you know.",
            "Depois da resposta, explique por que ela é verdadeira e ligue ao que você já sabe.")),
    ];
    let phase = if pomodoro.focus {
        locale.text("Focus", "Foco")
    } else {
        locale.text("Break", "Pausa")
    };
    let (action, label) = match (pomodoro.started, pomodoro.running) {
        (false, _) => ("start", locale.text("Start focus", "Iniciar foco")),
        (true, true) => ("pause", locale.text("Pause", "Pausar")),
        (true, false) => ("resume", locale.text("Resume", "Retomar")),
    };
    let clock = clock_text(pomodoro.remaining);
    view! {
        <aside class="review-techniques" aria-labelledby="review-techniques-title">
            <h2 id="review-techniques-title">{locale.text("Active techniques", "Técnicas ativas")}</h2>
            <form class="review-preferences" method="post" action=format!("/{code}/reviews/preferences")>
                <input type="hidden" name="csrf" value=csrf/>
                {deck.clone().map(|deck| view! { <input type="hidden" name="deck" value=deck/> })}
                <p class="review-technique-on">{locale.text("Spaced repetition", "Repetição espaçada")}
                    " · "{locale.text("Active recall", "Recuperação ativa")}" · "{locale.text("on", "ativas")}</p>
                <fieldset class="review-retention">
                    <legend>{locale.text("Desired retention", "Retenção desejada")}</legend>
                    <label><input type="radio" name="retention" value="" checked=retention.is_none()/>
                        {locale.text("Card targets", "Alvo de cada cartão")}</label>
                    {[85_u8, 90, 95].into_iter().map(|value| view! {
                        <label><input type="radio" name="retention" value=value checked=retention == Some(value)/>
                            {format!("{value}%")}</label>
                    }).collect_view()}
                </fieldset>
                {toggles.into_iter().map(|(name, on, title, description)| view! {
                    <label class="review-toggle">
                        <input type="checkbox" name=name value="on" checked=on/>
                        <span><strong>{title}</strong><small>{description}</small></span>
                    </label>
                }).collect_view()}
                <button type="submit">{locale.text("Save techniques", "Salvar técnicas")}</button>
            </form>
            <section class="review-pomodoro" aria-labelledby="pomodoro-title">
                <h3 id="pomodoro-title">"Pomodoro"</h3>
                <p class="pomodoro-cycle">{format!("{} {} {} 4 · {phase}",
                    locale.text("cycle", "ciclo"), pomodoro.cycle, locale.text("of", "de"))}</p>
                <p class="pomodoro-clock" class:running=pomodoro.running
                    data-phase=if pomodoro.focus { "focus" } else { "break" }
                    style=format!("animation-delay:-{}s", pomodoro.spent)
                    role="timer" aria-label=format!("{clock} {}", locale.text("left", "restantes"))>
                    <span class="pomodoro-static">{clock.clone()}</span>
                </p>
                <form method="post" action=format!("/{code}/reviews/pomodoro")>
                    <input type="hidden" name="csrf" value=pomodoro.csrf/>
                    {deck.map(|deck| view! { <input type="hidden" name="deck" value=deck/> })}
                    <button type="submit" name="action" value=action>{label}</button>
                    {pomodoro.started.then(|| view! {
                        <button type="submit" name="action" value="reset">{locale.text("Reset", "Zerar")}</button>
                    })}
                </form>
                <p class="pomodoro-note">{locale.text("25 minutes of focus, 5 of rest.",
                    "25 min de foco, 5 de pausa.")}</p>
            </section>
            {feynman.map(|feynman| {
                let prompt = format!("{} «{}» {}",
                    locale.text("Explain", "Explique"), feynman.concept,
                    locale.text("to someone who has never studied it, without jargon.",
                        "para alguém que nunca estudou o assunto, sem jargão."));
                view! {
                    <section class="review-feynman" aria-labelledby="feynman-title">
                        <h3 id="feynman-title">{locale.text("Feynman technique", "Técnica Feynman")}</h3>
                        <form method="post" action=format!("/{code}/notebook")>
                            <input type="hidden" name="id" value=feynman.note/>
                            <input type="hidden" name="revision" value="0"/>
                            <input type="hidden" name="csrf" value=feynman.csrf/>
                            <input type="hidden" name="tags" value="feynman"/>
                            <input type="hidden" name="title" value=format!("Feynman · {}", feynman.concept)/>
                            <label for="feynman-body">{prompt}</label>
                            <textarea id="feynman-body" name="body" rows="5" required maxlength="65536"></textarea>
                            <button type="submit">{locale.text("Save to notebook", "Salvar no caderno")}</button>
                        </form>
                        <a href=format!("/{code}/lessons/{}", feynman.lesson)>{locale.text("Compare with the lesson", "Comparar com a aula")}</a>
                    </section>
                }
            })}
        </aside>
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
        techniques,
    } = session;
    let elaboration = techniques.elaboration;
    let retention = techniques.retention;
    let aside = techniques_view(locale, techniques, deck.clone());
    let base = format!("/{}/reviews", locale.code());
    let deck_nav = (!decks.is_empty()).then(|| {
        let all = deck.is_none();
        view! {
            <nav class="review-decks" aria-label=locale.text("Decks", "Baralhos")>
                <span class="review-decks-label" aria-hidden="true">{locale.text("Deck:", "Baralho:")}</span>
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
                            <li><a href=format!("{base}?deck={query}") aria-current=current.then_some("page")
                                title=format!("{} {} · {} {}", item.due, locale.text("due", "para hoje"), item.total, locale.text("cards", "cartões"))>
                                <span>{deck_label(locale, item)}</span>
                                <small data-due=(item.due > 0).to_string()>{item.due}</small>
                            </a></li>
                        }
                    }).collect_view()}
                </ul>
            </nav>
        }
    });
    let summary = (due_count > 0).then(|| {
        let mut line = format!(
            "{due_count} {} · {} {} min",
            if due_count == 1 {
                locale.text("card left today", "cartão restante hoje")
            } else {
                locale.text("cards left today", "cartões restantes hoje")
            },
            locale.text("about", "cerca de"),
            due_count * MINUTES_PER_CARD
        );
        if let Some(target) = retention {
            line.push_str(&format!(
                " · {} {target}%",
                locale.text("target retention", "retenção desejada")
            ));
        }
        line
    });
    let empty = (due_count == 0).then(|| {
        let code = locale.code();
        view! {
            <section class="review-empty" aria-labelledby="review-empty-title">
                <h2 id="review-empty-title">{locale.text("You are up to date", "Você está em dia")}</h2>
                <p>{locale.text("No cards due.", "Nenhum cartão pendente.")}</p>
                {next_due.clone().map(|date| view! {
                    <p class="review-next">{format!("{}: {date} UTC", locale.text("Next scheduled review", "Próxima revisão agendada"))}</p>
                })}
                <p class="review-actions">
                    <a class="button" href=format!("/{code}/highlights")>{locale.text("Cards from highlights", "Gerar de destaques")}</a>
                    <a class="button quiet" href=format!("/{code}/library")>{locale.text("Open a lesson", "Abrir uma aula")}</a>
                </p>
            </section>
        }
    });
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
            card_view(locale, card, deck.clone(), elaboration)
        }
    });
    view! {
        <div class="review-session page" data-review="">
            <header class="review-head">
                <h1>{locale.text("Spaced review", "Revisão espaçada")}</h1>
                {summary.map(|line| view! { <p>{line}</p> })}
            </header>
            {(due_count > 0).then(|| view! {
                <ul class="review-counts" aria-label=locale.text("Due today", "Para hoje")>
                    <li>{locale.text("New", "Novos")}" "<strong>{new_count}</strong></li>
                    <li>{locale.text("Review", "Revisão")}" "<strong>{review_count}</strong></li>
                    <li>{locale.text("Today", "Hoje")}" "<strong>{due_count}</strong></li>
                </ul>
            })}
            {deck_nav}
            {body}
            {empty}
            <p class="review-keys">{locale.text(
                "Each rating shows the interval the FSRS scheduler would set.",
                "Cada avaliação mostra o intervalo que o FSRS vai definir.")}" "
                <a href=format!("/{}/reviews/history", locale.code())>{locale.text("Review history", "Histórico de revisões")}</a></p>
            {(due_count > 0).then(|| next_due.map(|date| view! {
                <p class="review-next">{format!("{}: {date} UTC", locale.text("Next scheduled review", "Próxima revisão agendada"))}</p>
            })).flatten()}
            {aside}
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
            question: "A Pod becomes _____ when a `NetworkPolicy` selects it.".into(),
            answer: "isolated, and only **allowed** traffic reaches it".into(),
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
                techniques: Techniques::default(),
            },
        )
        .to_html();
        assert!(html.contains("3 cartões restantes hoje · cerca de 6 min"));
        assert!(
            html.contains("Novos")
                && html.contains("<strong>1</strong>")
                && html.contains("<strong>2</strong>")
        );
        assert!(html.contains("Lacuna"));
        assert!(html.contains("href=\"/pt-BR/lessons/e1\">NetworkPolicy"));
        assert!(html.contains("class=\"cloze-blank\""));
        assert!(!html.contains("_____"));
        assert!(html.contains("when a <code>NetworkPolicy</code> selects it"));
        assert!(html.contains("isolated, and only <strong>allowed"));
        assert!(!html.contains('`'), "card markup renders, it does not show");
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
                techniques: Techniques::default(),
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
        // The typed check, the rating, the techniques and the clock keep the deck.
        assert_eq!(html.matches("name=\"deck\" value=\"p1:setup\"").count(), 4);
    }

    #[test]
    fn techniques_render_as_script_free_forms() {
        let card = Recall {
            id: "c3".into(),
            question: "What does a Deployment manage?".into(),
            answer: "ReplicaSets".into(),
            sequence: 1,
            csrf: "seal".into(),
            mistake_entry: None,
            visual: None,
            kind: "basic".into(),
            intervals: vec![1, 1, 3, 8],
            source: Some(Link {
                id: "e9".into(),
                title: "Rolling updates".into(),
            }),
            typed: None,
            typed_matches: None,
        };
        let techniques = Techniques {
            retention: Some(95),
            interleave: false,
            elaboration: true,
            csrf: "prefs".into(),
            pomodoro: Pomodoro {
                started: true,
                running: true,
                cycle: 2,
                focus: false,
                spent: 61,
                remaining: 239,
                csrf: "clock".into(),
            },
            feynman: Some(Feynman {
                note: "n1".into(),
                csrf: "note".into(),
                concept: "Rolling updates".into(),
                lesson: "e9".into(),
            }),
        };
        let html = review_screen(
            Locale::Portuguese,
            Session {
                card: Some(card),
                due_count: 1,
                new_count: 1,
                review_count: 0,
                next_due: None,
                reveal: false,
                decks: vec![],
                deck: None,
                techniques,
            },
        )
        .to_html();
        assert!(!html.contains("<script"));
        assert!(html.contains("action=\"/pt-BR/reviews/preferences\""));
        assert!(html.contains("value=\"95\" checked") || html.contains("checked value=\"95\""));
        assert!(!html.contains("name=\"interleave\" value=\"on\" checked"));
        assert!(html.contains("Elabore: por que isso é verdade"));
        assert!(html.contains("ciclo 2 de 4 · Pausa"));
        assert!(html.contains("animation-delay:-61s"));
        assert!(html.contains("03:59 restantes"));
        assert!(html.contains("name=\"action\" value=\"pause\""));
        assert!(html.contains("action=\"/pt-BR/notebook\""));
        assert!(html.contains("value=\"Feynman · Rolling updates\""));
        assert!(html.contains("Explique «Rolling updates» para alguém"));
        assert!(html.contains("href=\"/pt-BR/lessons/e9\">Comparar com a aula"));
    }

    #[test]
    fn interval_labels_are_compact() {
        assert_eq!(interval_label(Locale::English, 1), "1 day");
        assert_eq!(interval_label(Locale::English, 12), "12 days");
        assert_eq!(interval_label(Locale::English, 95), "3 months");
        assert_eq!(interval_label(Locale::English, 800), "2 years");
    }
}
