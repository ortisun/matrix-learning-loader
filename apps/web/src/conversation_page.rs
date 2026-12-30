//! The conversation partner (ADR 0027): pick a role-play, answer by voice or
//! by typing, and read the partner's reply with its translation, the
//! correction of what you said and useful words. Forms work without script;
//! `/conversation.js` adds in-browser recording, read-aloud with the
//! browser's speech synthesis and a refresh while a turn is answered.

use crate::{Link, Locale, courses_page::course_trail};
use learning_domain::conversation::{
    Correction, MAX_TURNS, PartnerReply, SCENARIOS, Scenario, Summary, scenario,
};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionSummary {
    pub session: String,
    pub scenario: String,
    pub target_locale: String,
    pub started_at: String,
    pub ended: bool,
    pub turns: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ConversationsPage {
    /// Whether a conversation model is configured on this server.
    pub enabled: bool,
    /// The language practised, one course each.
    pub language: String,
    pub course: Option<Link>,
    pub sessions: Vec<SessionSummary>,
    pub request: String,
    pub csrf: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TurnView {
    pub turn: String,
    pub ordinal: i16,
    pub input_kind: String,
    pub state: String,
    pub learner_text: Option<String>,
    pub reply: Option<PartnerReply>,
    pub failure: Option<String>,
    /// Seconds of speech in a recorded turn.
    #[serde(default)]
    pub speech_seconds: Option<f32>,
    /// The flashcard already made from this turn's correction.
    pub card: Option<String>,
    /// A stable id for a new flashcard, so a repeated submission is replayed.
    pub card_request: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConversationPage {
    pub session: String,
    pub scenario: String,
    pub target_locale: String,
    pub opening: String,
    pub opening_translation: String,
    pub ended: bool,
    pub turns: Vec<TurnView>,
    /// The running summary of the answered turns.
    pub summary: Option<Summary>,
    /// Whether recorded turns can be transcribed on this server.
    pub voice: bool,
    pub request: String,
    pub turn_csrf: String,
    pub end_csrf: String,
    pub delete_csrf: String,
    pub card_csrf: String,
}

fn language(locale: Locale, target: &str) -> &'static str {
    match target {
        "pt-BR" => locale.text("Portuguese", "Português"),
        _ => locale.text("English", "Inglês"),
    }
}

pub fn scenario_title(locale: Locale, scenario: &Scenario) -> &'static str {
    locale.text(scenario.title_en, scenario.title_pt)
}

fn listen(locale: Locale, text: &str, target: &str) -> impl IntoView + use<> {
    view! {
        <button type="button" class="quiet talk-listen" data-say=text.to_owned() data-lang=target.to_owned() hidden>
            {locale.text("Listen", "Ouvir")}
        </button>
    }
}

fn partner(
    locale: Locale,
    text: String,
    translation: String,
    target: &str,
) -> impl IntoView + use<> {
    view! {
        <li class="talk-turn" data-speaker="partner">
            <span class="talk-avatar" aria-hidden="true">{locale.text("AI", "IA")}</span>
            <div class="talk-body">
                <p class="talk-bubble" lang=target.to_owned()>{text.clone()}</p>
                <details class="talk-translation">
                    <summary>{locale.text("Translation", "Tradução")}</summary>
                    <p>{translation}</p>
                </details>
                {listen(locale, &text, target)}
            </div>
        </li>
    }
}

/// The learner's words with the corrected part struck through and the fix
/// inserted after it, when the quote is found in what they said.
fn marked(text: &str, correction: Option<&Correction>) -> AnyView {
    let found = correction.and_then(|correction| {
        text.find(&correction.original)
            .map(|start| (start, correction))
            .filter(|(_, correction)| !correction.original.is_empty())
    });
    match found {
        Some((start, correction)) => {
            let end = start + correction.original.len();
            view! {
                {text[..start].to_owned()}
                <del>{correction.original.clone()}</del>" "
                <ins>{correction.corrected.clone()}</ins>
                {text[end..].to_owned()}
            }
            .into_any()
        }
        None => text.to_owned().into_any(),
    }
}

/// "0:09 · 128 words/min" for a recorded turn.
fn voice_meta(locale: Locale, text: &str, seconds: Option<f32>) -> String {
    let label = locale.text("Transcribed from your voice", "Transcrito da sua voz");
    match seconds.filter(|seconds| *seconds >= 1.0) {
        Some(seconds) => {
            let whole = seconds.round() as u32;
            let pace = (text.split_whitespace().count() as f32 * 60.0 / seconds).round() as u32;
            format!(
                "{label} · {}:{:02} · {pace} {}",
                whole / 60,
                whole % 60,
                locale.text("words/min", "palavras/min")
            )
        }
        None => label.to_owned(),
    }
}

fn state_label(locale: Locale, state: &str, kind: &str) -> &'static str {
    match (state, kind) {
        ("queued" | "leased", "voice") => locale.text(
            "Transcribing and answering…",
            "Transcrevendo e respondendo…",
        ),
        ("queued" | "leased", _) => locale.text("Answering…", "Respondendo…"),
        _ => locale.text(
            "This turn could not be answered. Try again.",
            "Não foi possível responder a esta fala. Tente de novo.",
        ),
    }
}

pub fn conversations_screen(locale: Locale, page: ConversationsPage) -> AnyView {
    let code = locale.code();
    let ConversationsPage {
        enabled,
        language: practised,
        course,
        sessions,
        request,
        csrf,
    } = page;
    let scenarios = SCENARIOS
        .iter()
        .filter(|scenario| scenario.target == practised)
        .map(|scenario| {
            let form = enabled.then(|| {
                let title = scenario_title(locale, scenario);
                view! {
                    <form method="post" action=format!("/{code}/conversation")>
                        <input type="hidden" name="csrf" value=csrf.clone()/>
                        <input type="hidden" name="request" value=request.clone()/>
                        <input type="hidden" name="scenario" value=scenario.id/>
                        <button type="submit" class="primary" aria-label=format!("{}: {title}", locale.text("Start", "Começar"))>
                            {locale.text("Start", "Começar")}</button>
                    </form>
                }
            });
            view! {
                <li class="talk-scenario">
                    <div>
                        <h3>{scenario_title(locale, scenario)}</h3>
                        <p lang=scenario.target>{format!("“{}”", scenario.opening)}</p>
                    </div>
                    <span class="talk-level">{format!("{} {}", locale.text("level", "nível"), scenario.level)}</span>
                    {form}
                </li>
            }
        })
        .collect_view();
    let notice = (!enabled).then(|| {
        view! { <p class="muted">{locale.text(
        "The conversation partner is not configured on this server.",
        "O parceiro de conversação não está configurado neste servidor.")}</p> }
    });
    view! {
        <article class="conversation page">
            {course_trail(locale, course)}
            <header class="page-title">
                <h1>{locale.text("Conversations", "Conversas")}</h1>
                <p>{locale.text(
                    "Pick a situation from work. Answer by voice or by typing. The partner replies, translates and corrects one thing at a time.",
                    "Escolha uma situação de trabalho. Responda por voz ou digitando. O parceiro responde, traduz e corrige uma coisa de cada vez.")}</p>
            </header>
            {notice}
            <section class="talk-group" aria-labelledby="talk-scenarios-title">
                <h2 id="talk-scenarios-title">{locale.text("Situations", "Situações")}</h2>
                <ul class="talk-scenarios">{scenarios}</ul>
            </section>
            <section class="talk-history" aria-labelledby="talk-history-title">
                <h2 id="talk-history-title">{locale.text("Your conversations", "Suas conversas")}</h2>
                {if sessions.is_empty() {
                    view! { <p class="muted">{locale.text("No conversations yet.", "Nenhuma conversa ainda.")}</p> }.into_any()
                } else {
                    view! { <ul>{sessions.into_iter().map(|session| {
                        let title = scenario(&session.scenario).map(|s| scenario_title(locale, s)).unwrap_or("");
                        view! {
                            <li class="card">
                                <a href=format!("/{code}/conversation/{}", session.session)>{title}</a>
                                <small>{format!("{} · {} · {} {}{}", session.started_at.chars().take(10).collect::<String>(),
                                    language(locale, &session.target_locale), session.turns,
                                    locale.text("turns", "falas"),
                                    if session.ended { locale.text(" · ended", " · encerrada") } else { "" })}</small>
                            </li>
                        }
                    }).collect_view()}</ul> }.into_any()
                }}
            </section>
        </article>
    }
    .into_any()
}

pub fn conversation_screen(locale: Locale, page: ConversationPage) -> AnyView {
    let code = locale.code();
    let ConversationPage {
        session,
        scenario: scenario_id,
        target_locale,
        opening,
        opening_translation,
        ended,
        turns,
        summary,
        voice,
        request,
        turn_csrf,
        end_csrf,
        delete_csrf,
        card_csrf,
    } = page;
    let Some(scenario) = scenario(&scenario_id) else {
        return view! { <p class="muted">{locale.text("Unknown scenario.", "Cenário desconhecido.")}</p> }.into_any();
    };
    let pending = turns
        .iter()
        .any(|turn| matches!(turn.state.as_str(), "queued" | "leased"));
    let full = turns.len() >= MAX_TURNS;
    let target = target_locale.clone();
    let history = turns
        .into_iter()
        .map(|turn| {
            let correction = turn.reply.as_ref().and_then(|reply| reply.correction.as_ref());
            let learner = match (&turn.learner_text, turn.state.as_str()) {
                (Some(text), _) => view! {
                    <li class="talk-turn" data-speaker="learner">
                        <div class="talk-body">
                            <p class="talk-bubble" lang=target.clone()>{marked(text, correction)}</p>
                            {(turn.input_kind == "voice").then(|| view! {
                                <small class="talk-meta">{voice_meta(locale, text, turn.speech_seconds)}</small>
                            })}
                        </div>
                    </li>
                }
                .into_any(),
                (None, state) => view! {
                    <li class="talk-turn" data-speaker="learner" data-state=state.to_owned()>
                        <p class="talk-state muted">{state_label(locale, state, &turn.input_kind)}</p>
                    </li>
                }
                .into_any(),
            };
            let correction = turn.reply.as_ref().and_then(|reply| reply.correction.clone()).map(|correction| {
                let card = match &turn.card {
                    Some(_) => view! { <p class="talk-meta">{locale.text("Saved as a flashcard.", "Salva como flashcard.")}</p> }.into_any(),
                    None => view! {
                        <form method="post" action=format!("/{code}/conversation/{session}/turns/{}/card", turn.turn)>
                            <input type="hidden" name="csrf" value=card_csrf.clone()/>
                            <input type="hidden" name="card" value=turn.card_request.clone()/>
                            <button type="submit" class="quiet">{locale.text("Make a flashcard", "Criar flashcard")}</button>
                        </form>
                    }
                    .into_any(),
                };
                view! {
                    <li class="talk-correction">
                        <h3>{locale.text("Correction", "Correção")}</h3>
                        <p><del lang=target.clone()>{correction.original}</del>" → "
                            <ins lang=target.clone()>{correction.corrected}</ins></p>
                        <p>{correction.explanation}</p>
                        {card}
                    </li>
                }
                .into_any()
            });
            let reply = turn
                .reply
                .clone()
                .map(|reply| partner(locale, reply.reply, reply.reply_translation, &target).into_any());
            view! { {learner}{correction}{reply} }.into_any()
        })
        .collect_view();
    let composer = if ended {
        None
    } else if pending {
        Some(
            view! {
                <p class="talk-wait card" data-pending>
                    {locale.text("Your partner is answering.", "Seu parceiro está respondendo.")}" "
                    <a href="">{locale.text("Refresh", "Atualizar")}</a>
                </p>
            }
            .into_any(),
        )
    } else if full {
        Some(
            view! { <p class="muted">{locale.text("This conversation reached its turn limit. End it to see your summary.",
                "Esta conversa atingiu o limite de falas. Encerre para ver o resumo.")}</p> }
            .into_any(),
        )
    } else {
        let voice_form = voice.then(|| {
            view! {
                <form class="talk-voice speak-form card" method="post" enctype="multipart/form-data"
                    action=format!("/{code}/conversation/{session}/turns")>
                    <input type="hidden" name="csrf" value=turn_csrf.clone()/>
                    <input type="hidden" name="request" value=request.clone()/>
                    <div class="speak-recorder" data-recorder hidden>
                        <button type="button" class="primary" data-record>{locale.text("Record", "Gravar")}</button>
                        <span class="speak-timer" data-timer aria-live="polite">"0:00"</span>
                        <audio controls data-preview hidden></audio>
                    </div>
                    <div class="field">
                        <label for="talk-audio">{locale.text("Your answer as a recording", "Sua resposta gravada")}</label>
                        <input id="talk-audio" type="file" name="audio" accept="audio/*" capture="user" required/>
                    </div>
                    <label class="speak-consent">
                        <input type="checkbox" name="consent" value="1" required/>
                        {locale.text(
                            "I agree to send this recording to OpenAI (whisper-1) for transcription. The audio is deleted once the turn is answered.",
                            "Concordo em enviar esta gravação à OpenAI (whisper-1) para transcrição. O áudio é apagado assim que a fala é respondida.")}
                    </label>
                    <button type="submit" class="primary">{locale.text("Send recording", "Enviar gravação")}</button>
                </form>
            }
        });
        Some(
            view! {
                <section class="talk-composer" aria-labelledby="talk-answer-title">
                    <h2 id="talk-answer-title">{locale.text("Your answer", "Sua resposta")}</h2>
                    {voice_form}
                    <form class="talk-text card" method="post" enctype="multipart/form-data"
                        action=format!("/{code}/conversation/{session}/turns")>
                        <input type="hidden" name="csrf" value=turn_csrf.clone()/>
                        <input type="hidden" name="request" value=request.clone()/>
                        <div class="field">
                            <label for="talk-text">{locale.text("Or type it", "Ou digite")}</label>
                            <textarea id="talk-text" name="text" rows="3" maxlength="2000" required lang=target_locale.clone()></textarea>
                        </div>
                        <button type="submit" class="primary">{locale.text("Send", "Enviar")}</button>
                    </form>
                    <details class="talk-hints card">
                        <summary>{locale.text("Ask for a hint", "Pedir uma dica")}</summary>
                        <ul>{scenario.hints.iter().map(|hint| view! { <li lang=target_locale.clone()>{*hint}</li> }).collect_view()}</ul>
                    </details>
                    <form method="post" action=format!("/{code}/conversation/{session}/end")>
                        <input type="hidden" name="csrf" value=end_csrf.clone()/>
                        <button type="submit" class="quiet">{locale.text("End and see summary", "Encerrar e ver resumo")}</button>
                    </form>
                </section>
            }
            .into_any(),
        )
    };
    let summary_view = summary.map(|summary| {
        view! {
            <section class="talk-summary" aria-labelledby="talk-summary-title">
                <h2 id="talk-summary-title">{locale.text("Summary", "Resumo")}</h2>
                <dl class="talk-stats">
                    <div><dt>{locale.text("Turns", "Falas")}</dt><dd>{summary.turns}</dd></div>
                    <div><dt>{locale.text("Words you said", "Palavras ditas")}</dt><dd>{summary.words}</dd></div>
                    <div><dt>{locale.text("Words per minute", "Palavras por minuto")}</dt>
                        <dd>{summary.words_per_minute.map(|value| value.to_string()).unwrap_or_else(|| "–".to_owned())}</dd></div>
                    <div><dt>{locale.text("Corrections", "Correções")}</dt><dd>{summary.corrections.len()}</dd></div>
                </dl>
                {(!summary.vocabulary.is_empty()).then(|| view! {
                    <h3>{locale.text("New vocabulary", "Vocabulário novo")}</h3>
                    <ul class="talk-vocabulary">{summary.vocabulary.into_iter().map(|term| view! {
                        <li><strong lang=target_locale.clone()>{term.term}</strong><span>{term.meaning}</span></li>
                    }).collect_view()}</ul>
                })}
            </section>
        }
        .into_any()
    });
    view! {
        <article class="conversation-session page">
            <header class="talk-heading">
                <div>
                    <p class="eyebrow">{format!("{} · {} · ", language(locale, &target_locale), scenario.level)}
                        <a href=format!("/{code}/conversation")>{locale.text("conversation partner", "parceiro de conversação")}</a></p>
                    <h1>{scenario_title(locale, scenario)}</h1>
                </div>
                <button type="button" class="quiet talk-rate" data-rate hidden>"0,75×"</button>
            </header>
            <div class="talk-layout">
                <div class="talk-main">
                    <ol class="talk-thread">
                        {partner(locale, opening, opening_translation, &target_locale).into_any()}
                        {history}
                    </ol>
                    {composer}
                </div>
                <aside class="talk-side" aria-label=locale.text("About this conversation", "Sobre esta conversa")>
                    {summary_view}
                    <form method="post" action=format!("/{code}/conversation/{session}/delete")>
                        <input type="hidden" name="csrf" value=delete_csrf/>
                        <button type="submit" class="quiet">{locale.text("Delete this conversation", "Apagar esta conversa")}</button>
                    </form>
                </aside>
            </div>
        </article>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use learning_domain::conversation::{Correction, Term};

    fn page() -> ConversationPage {
        ConversationPage {
            session: "s1".into(),
            scenario: "sprint-planning".into(),
            target_locale: "en-US".into(),
            opening: "So, what's blocking the migration?".into(),
            opening_translation: "Então, o que está travando a migração?".into(),
            ended: false,
            turns: vec![TurnView {
                turn: "t1".into(),
                ordinal: 1,
                input_kind: "voice".into(),
                state: "completed".into(),
                learner_text: Some("We didn't tested the policies yet.".into()),
                reply: Some(PartnerReply {
                    reply: "Got it. What do you need?".into(),
                    reply_translation: "Entendi. Do que você precisa?".into(),
                    correction: Some(Correction {
                        original: "didn't tested".into(),
                        corrected: "haven't tested".into(),
                        explanation: "Use o present perfect.".into(),
                    }),
                    vocabulary: vec![Term {
                        term: "blocker".into(),
                        meaning: "impedimento".into(),
                    }],
                }),
                failure: None,
                speech_seconds: Some(3.0),
                card: None,
                card_request: "00000000-0000-4000-8000-000000000001".into(),
            }],
            summary: None,
            voice: true,
            request: "q1".into(),
            turn_csrf: "c1".into(),
            end_csrf: "e1".into(),
            delete_csrf: "d1".into(),
            card_csrf: "k1".into(),
        }
    }

    #[test]
    fn the_list_offers_scenarios_in_both_languages() {
        let html = conversations_screen(
            Locale::Portuguese,
            ConversationsPage {
                enabled: true,
                language: "en-US".into(),
                course: Some(Link {
                    id: "p9".into(),
                    title: "Inglês para tecnologia".into(),
                }),
                sessions: vec![],
                request: "q".into(),
                csrf: "c".into(),
            },
        )
        .to_html();
        assert!(html.contains("href=\"/pt-BR/programs/p9\">Inglês para tecnologia"));
        assert!(
            !html.contains("reuniao-planejamento"),
            "one language per course"
        );
        assert!(html.contains("Reunião de planejamento de sprint"));
        assert!(html.contains("name=\"scenario\" value=\"sprint-planning\""));
        let off = conversations_screen(Locale::English, ConversationsPage::default()).to_html();
        assert!(off.contains("not configured") && !off.contains("<form"));
    }

    #[test]
    fn a_session_shows_the_thread_correction_and_both_inputs() {
        let html = conversation_screen(Locale::Portuguese, page()).to_html();
        assert!(
            html.contains("So, what&#x27;s blocking the migration?")
                || html.contains("So, what's blocking the migration?")
        );
        assert!(html.contains("Transcrito da sua voz · 0:03 · 120 palavras/min"));
        assert!(
            html.contains("<del>didn&#x27;t tested</del> <ins>haven&#x27;t tested</ins>")
                || html.contains("<del>didn't tested</del> <ins>haven't tested</ins>"),
            "the correction is marked inside the learner's words"
        );
        assert!(
            html.contains("<del lang=\"en-US\">didn&#x27;t tested</del>")
                || html.contains("<del lang=\"en-US\">didn't tested</del>")
        );
        assert!(html.contains("Criar flashcard") && html.contains("/turns/t1/card"));
        assert!(html.contains("Concordo em enviar esta gravação à OpenAI (whisper-1)"));
        assert!(html.contains("name=\"text\"") && html.contains("Pedir uma dica"));
        assert!(html.contains("The main blocker is…"));
        assert!(html.contains("data-say=") && html.contains("data-lang=\"en-US\""));
    }

    #[test]
    fn pending_and_ended_sessions_hide_the_composer() {
        let mut pending = page();
        pending.turns[0].state = "leased".into();
        pending.turns[0].learner_text = None;
        pending.turns[0].reply = None;
        let html = conversation_screen(Locale::English, pending).to_html();
        assert!(html.contains("data-pending") && html.contains("Transcribing and answering"));
        assert!(!html.contains("name=\"text\""));
        let mut ended = page();
        ended.ended = true;
        ended.summary = Some(Summary {
            turns: 1,
            voice_turns: 1,
            words: 7,
            words_per_minute: None,
            corrections: vec![],
            vocabulary: vec![Term {
                term: "blocker".into(),
                meaning: "impedimento".into(),
            }],
        });
        let html = conversation_screen(Locale::Portuguese, ended).to_html();
        assert!(
            html.contains("Resumo")
                && html.contains("Vocabulário novo")
                && html.contains("blocker")
        );
        assert!(!html.contains("name=\"text\""));
    }
}
