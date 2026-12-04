//! The speaking coach (ADR 0026): record or upload a talk, consent to send it
//! to the transcription model, and read pace, pauses and filler words with
//! suggestions. The upload form works without script; `/speaking.js` adds
//! in-browser recording when the browser supports it.

use crate::Locale;
use learning_domain::speech::{Analysis, PACE_RANGE, Suggestion};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RecordingSummary {
    pub recording: String,
    pub title: String,
    pub state: String,
    #[serde(default)]
    pub duration_seconds: Option<f32>,
    pub created_at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SpeakingPage {
    /// Whether transcription is configured on this server.
    pub enabled: bool,
    pub recordings: Vec<RecordingSummary>,
    pub request: String,
    pub csrf: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecordingPage {
    pub recording: String,
    pub title: String,
    pub locale: String,
    pub state: String,
    pub transcript: Option<String>,
    pub failure: Option<String>,
    pub analysis: Option<Analysis>,
    pub delete_csrf: String,
}

fn state_label(locale: Locale, state: &str) -> &'static str {
    match state {
        "queued" => locale.text("Waiting for transcription", "Aguardando transcrição"),
        "leased" => locale.text("Transcribing", "Transcrevendo"),
        "completed" => locale.text("Analysed", "Analisada"),
        _ => locale.text("Could not be transcribed", "Não foi possível transcrever"),
    }
}

fn seconds(locale: Locale, value: f32) -> String {
    let text = format!("{value:.1}");
    match locale {
        Locale::English => format!("{text} s"),
        Locale::Portuguese => format!("{} s", text.replace('.', ",")),
    }
}

fn duration(value: f32) -> String {
    let total = value.round() as u32;
    format!("{}:{:02}", total / 60, total % 60)
}

pub fn suggestion_text(locale: Locale, suggestion: Suggestion, analysis: &Analysis) -> String {
    let top = analysis
        .fillers
        .first()
        .map(|filler| filler.filler.clone())
        .unwrap_or_default();
    match suggestion {
        Suggestion::SlowDown => format!(
            "{} {} {} {}–{}.",
            locale.text("Slow down: you spoke", "Desacelere: você falou"),
            analysis.words_per_minute,
            locale.text("words per minute; a comfortable pace is", "palavras por minuto; a faixa confortável é"),
            PACE_RANGE.0,
            PACE_RANGE.1
        ),
        Suggestion::SpeedUp => format!(
            "{} {} {} {}.",
            locale.text("Pick up the pace:", "Ganhe ritmo:"),
            analysis.words_per_minute,
            locale.text("words per minute is below", "palavras por minuto fica abaixo de"),
            PACE_RANGE.0
        ),
        Suggestion::FewerFillers => format!(
            "{} “{top}” {} {:.1} {}.",
            locale.text("Replace", "Troque"),
            locale.text("with a short silent pause:", "por uma pausa curta em silêncio:"),
            analysis.fillers_per_minute,
            locale.text("filler words per minute", "vícios de linguagem por minuto")
        ),
        Suggestion::ShorterPauses => format!(
            "{} {} {} {}).",
            locale.text("Shorten long pauses:", "Encurte as pausas longas:"),
            analysis.long_pauses,
            locale.text("went over 3 s (the longest lasted", "passaram de 3 s (a maior durou"),
            seconds(locale, analysis.longest_pause_seconds)
        ),
        Suggestion::SteadierPace => locale
            .text(
                "Keep a steadier pace: your speed changed by more than 50 words per minute between parts of the talk.",
                "Mantenha o ritmo: sua velocidade variou mais de 50 palavras por minuto entre trechos da fala.",
            )
            .to_owned(),
    }
}

pub fn speaking_screen(locale: Locale, page: SpeakingPage) -> AnyView {
    let code = locale.code();
    let SpeakingPage {
        enabled,
        recordings,
        request,
        csrf,
    } = page;
    let form = if enabled {
        view! {
            <form class="speak-form card" method="post" action=format!("/{code}/speaking") enctype="multipart/form-data">
                <input type="hidden" name="csrf" value=csrf/>
                <input type="hidden" name="request" value=request/>
                <div class="field">
                    <label for="speak-title">{locale.text("What will you present?", "O que você vai apresentar?")}</label>
                    <input id="speak-title" type="text" name="title" maxlength="200" required
                        placeholder=locale.text("For example: NetworkPolicy in 3 minutes", "Ex.: NetworkPolicy em 3 minutos")/>
                </div>
                <div class="field">
                    <label for="speak-language">{locale.text("Language of the talk", "Idioma da fala")}</label>
                    <select id="speak-language" name="language">
                        <option value="pt-BR" selected=locale == Locale::Portuguese>"Português"</option>
                        <option value="en-US" selected=locale == Locale::English>"English"</option>
                    </select>
                </div>
                <div class="speak-recorder" data-recorder hidden>
                    <button type="button" class="primary" data-record>{locale.text("Record", "Gravar")}</button>
                    <span class="speak-timer" data-timer aria-live="polite">"0:00"</span>
                    <audio controls data-preview hidden></audio>
                </div>
                <div class="field">
                    <label for="speak-audio">{locale.text("Recording (up to 10 MB)", "Gravação (até 10 MB)")}</label>
                    <input id="speak-audio" type="file" name="audio" accept="audio/*" capture="user" required/>
                </div>
                <label class="speak-consent">
                    <input type="checkbox" name="consent" value="1" required/>
                    {locale.text(
                        "I agree to send this recording to OpenAI (whisper-1) for transcription. The audio is deleted once the transcription finishes.",
                        "Concordo em enviar esta gravação à OpenAI (whisper-1) para transcrição. O áudio é apagado assim que a transcrição termina.")}
                </label>
                <button type="submit" class="primary">{locale.text("Analyse my talk", "Analisar minha fala")}</button>
            </form>
        }
        .into_any()
    } else {
        view! { <p class="muted">{locale.text(
        "Transcription is not configured on this server.",
        "A transcrição não está configurada neste servidor.")}</p> }
        .into_any()
    };
    view! {
        <article class="speaking page">
            <header class="page-heading">
                <h1>{locale.text("Speaking and diction", "Oratória e dicção")}</h1>
                <p>{locale.text(
                    "Record a short talk and see your pace, pauses and filler words, with what to work on next.",
                    "Grave uma fala curta e veja seu ritmo, suas pausas e seus vícios de linguagem, com o que treinar em seguida.")}</p>
            </header>
            {form}
            <section class="speak-history" aria-labelledby="speak-history-title">
                <h2 id="speak-history-title">{locale.text("Your recordings", "Suas gravações")}</h2>
                {if recordings.is_empty() {
                    view! { <p class="muted">{locale.text("No recordings yet.", "Nenhuma gravação ainda.")}</p> }.into_any()
                } else {
                    view! { <ul>{recordings.into_iter().map(|recording| view! {
                        <li class="card">
                            <a href=format!("/{code}/speaking/{}", recording.recording)>{recording.title}</a>
                            <small>{format!("{} · {}{}", recording.created_at.chars().take(10).collect::<String>(),
                                state_label(locale, &recording.state),
                                recording.duration_seconds.map(|value| format!(" · {}", duration(value))).unwrap_or_default())}</small>
                        </li>
                    }).collect_view()}</ul> }.into_any()
                }}
            </section>
        </article>
    }
    .into_any()
}

pub fn recording_screen(locale: Locale, page: RecordingPage) -> AnyView {
    let code = locale.code();
    let RecordingPage {
        recording,
        title,
        state,
        transcript,
        failure,
        analysis,
        delete_csrf,
        ..
    } = page;
    let body = match (analysis, state.as_str()) {
        (Some(analysis), _) => {
            let pace = if analysis.words_per_minute > PACE_RANGE.1 {
                "fast"
            } else if analysis.words_per_minute < PACE_RANGE.0 {
                "slow"
            } else {
                "good"
            };
            let peak = analysis
                .windows
                .iter()
                .copied()
                .max()
                .unwrap_or(0)
                .max(PACE_RANGE.1 + 20);
            let suggestions = analysis
                .suggestions
                .iter()
                .map(|suggestion| suggestion_text(locale, *suggestion, &analysis))
                .collect::<Vec<_>>();
            view! {
                <dl class="speak-stats card">
                    <div data-pace=pace><dt>{locale.text("Words per minute", "Palavras por minuto")}</dt>
                        <dd>{analysis.words_per_minute}</dd></div>
                    <div><dt>{locale.text("Duration", "Duração")}</dt><dd>{duration(analysis.duration_seconds)}</dd></div>
                    <div><dt>{locale.text("Words", "Palavras")}</dt><dd>{analysis.words}</dd></div>
                    <div><dt>{locale.text("Pauses over 1 s", "Pausas acima de 1 s")}</dt><dd>{analysis.pauses}</dd></div>
                    <div><dt>{locale.text("Longest pause", "Maior pausa")}</dt><dd>{seconds(locale, analysis.longest_pause_seconds)}</dd></div>
                    <div><dt>{locale.text("Fillers per minute", "Vícios por minuto")}</dt>
                        <dd>{format!("{:.1}", analysis.fillers_per_minute)}</dd></div>
                </dl>
                <section class="speak-pace card" aria-labelledby="speak-pace-title">
                    <h2 id="speak-pace-title">{locale.text("Pace through the talk", "Ritmo ao longo da fala")}</h2>
                    <p class="muted">{format!("{} {}–{} {}", locale.text("Each bar is 30 s. The band marks", "Cada barra é 30 s. A faixa marca"),
                        PACE_RANGE.0, PACE_RANGE.1, locale.text("words per minute.", "palavras por minuto."))}</p>
                    <ol class="speak-windows" style=format!("--low:{};--high:{}",
                        PACE_RANGE.0 * 100 / peak, PACE_RANGE.1 * 100 / peak)>
                        {analysis.windows.iter().map(|value| {
                            let band = if *value > PACE_RANGE.1 { "fast" } else if *value < PACE_RANGE.0 { "slow" } else { "good" };
                            view! { <li data-pace=band style=format!("--value:{}", value * 100 / peak)>
                                <span>{*value}</span></li> }
                        }).collect_view()}
                    </ol>
                </section>
                <section class="speak-coach card" aria-labelledby="speak-coach-title">
                    <h2 id="speak-coach-title">{locale.text("What to work on", "O que treinar")}</h2>
                    {if suggestions.is_empty() {
                        view! { <p>{locale.text("Pace, pauses and fillers are within the targets. Keep practising this rhythm.",
                            "Ritmo, pausas e vícios estão dentro das metas. Continue treinando neste ritmo.")}</p> }.into_any()
                    } else {
                        view! { <ul>{suggestions.into_iter().map(|text| view! { <li>{text}</li> }).collect_view()}</ul> }.into_any()
                    }}
                    {(!analysis.fillers.is_empty()).then(|| view! {
                        <ul class="speak-fillers">{analysis.fillers.iter().map(|filler| view! {
                            <li><span class="pill" data-tone="orange">{format!("“{}” ×{}", filler.filler, filler.count)}</span></li>
                        }).collect_view()}</ul>
                    })}
                </section>
            }
            .into_any()
        }
        (None, "queued" | "leased") => view! {
            <p class="speak-state card">{state_label(locale, &state)}" · "
                <a href="">{locale.text("Refresh", "Atualizar")}</a></p>
        }
        .into_any(),
        (None, _) => view! {
            <p class="speak-state card">{format!("{}{}", state_label(locale, &state),
                failure.map(|failure| format!(" ({failure})")).unwrap_or_default())}</p>
        }
        .into_any(),
    };
    view! {
        <article class="speaking-result page">
            <header class="page-heading">
                <p class="eyebrow"><a href=format!("/{code}/speaking")>{locale.text("Speaking and diction", "Oratória e dicção")}</a></p>
                <h1>{title}</h1>
            </header>
            {body}
            {transcript.map(|text| view! {
                <section class="speak-transcript card" aria-labelledby="speak-transcript-title">
                    <h2 id="speak-transcript-title">{locale.text("Transcript", "Transcrição")}</h2>
                    <p>{text}</p>
                </section>
            })}
            <form method="post" action=format!("/{code}/speaking/{recording}/delete")>
                <input type="hidden" name="csrf" value=delete_csrf/>
                <button type="submit" class="quiet">{locale.text("Delete this recording", "Apagar esta gravação")}</button>
            </form>
        </article>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use learning_domain::speech::{Word, analyze};

    #[test]
    fn the_form_asks_for_consent_and_degrades_without_script() {
        let html = speaking_screen(
            Locale::Portuguese,
            SpeakingPage {
                enabled: true,
                recordings: vec![RecordingSummary {
                    recording: "r1".into(),
                    title: "NetworkPolicy".into(),
                    state: "completed".into(),
                    duration_seconds: Some(125.0),
                    created_at: "2026-12-04T10:00:00+00:00".into(),
                }],
                request: "q1".into(),
                csrf: "c1".into(),
            },
        )
        .to_html();
        assert!(html.contains("enctype=\"multipart/form-data\""));
        assert!(html.contains("type=\"file\" name=\"audio\" accept=\"audio/*\""));
        assert!(html.contains("Concordo em enviar esta gravação à OpenAI (whisper-1)"));
        assert!(html.contains("data-recorder") && html.contains("hidden"));
        assert!(html.contains("href=\"/pt-BR/speaking/r1\"") && html.contains("2:05"));
        let off = speaking_screen(Locale::Portuguese, SpeakingPage::default()).to_html();
        assert!(off.contains("A transcrição não está configurada") && !off.contains("<form"));
    }

    #[test]
    fn the_result_shows_measures_suggestions_and_fillers() {
        let mut words = (0..60)
            .map(|index| Word {
                word: if index % 6 == 0 {
                    "né".into()
                } else {
                    "pod".into()
                },
                start: index as f32 * 0.3,
                end: index as f32 * 0.3 + 0.2,
            })
            .collect::<Vec<_>>();
        words.push(Word {
            word: "fim".into(),
            start: 22.0,
            end: 22.4,
        });
        let analysis = analyze("pt-BR", &words, 0.0);
        let html = recording_screen(
            Locale::Portuguese,
            RecordingPage {
                recording: "r1".into(),
                title: "NetworkPolicy".into(),
                locale: "pt-BR".into(),
                state: "completed".into(),
                transcript: Some("né pod pod".into()),
                failure: None,
                analysis: Some(analysis),
                delete_csrf: "d1".into(),
            },
        )
        .to_html();
        assert!(html.contains("Palavras por minuto") && html.contains("data-pace=\"fast\""));
        assert!(html.contains("Desacelere: você falou"));
        assert!(html.contains("Troque “né”"));
        assert!(html.contains("Encurte as pausas longas: 1 passaram de 3 s"));
        assert!(html.contains("“né” ×10"));
        assert!(html.contains("action=\"/pt-BR/speaking/r1/delete\""));
    }
}
