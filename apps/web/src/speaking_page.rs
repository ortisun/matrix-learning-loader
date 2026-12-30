//! The speaking coach (ADR 0026): record or upload a talk, consent to send it
//! to the transcription model, and read pace, pauses and filler words with
//! suggestions. The upload form works without script; `/speaking.js` adds
//! in-browser recording when the browser supports it.

use crate::{Link, Locale, courses_page::course_trail};
use learning_domain::speech::{Analysis, LONG_PAUSE_SECONDS, PACE_RANGE, Piece, Suggestion};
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
    pub course: Option<Link>,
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
    /// The transcript with fillers and pauses marked where they happened.
    #[serde(default)]
    pub pieces: Vec<Piece>,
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
    format!("{} s", decimal(locale, value))
}

/// One decimal place with the locale's separator.
fn decimal(locale: Locale, value: f32) -> String {
    let text = format!("{value:.1}");
    match locale {
        Locale::English => text,
        Locale::Portuguese => text.replace('.', ","),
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
            "{} “{top}” {} {} {}.",
            locale.text("Replace", "Troque"),
            locale.text("with a short silent pause:", "por uma pausa curta em silêncio:"),
            decimal(locale, analysis.fillers_per_minute),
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
        course,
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
            {course_trail(locale, course)}
            <header class="page-title">
                <h1>{locale.text("Recorded exercises", "Exercícios gravados")}</h1>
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

/// Pace per window as a line over the comfortable band, with a dot where
/// each filler starts.
fn pace_chart(locale: Locale, analysis: &Analysis) -> impl IntoView + use<> {
    const LEFT: f32 = 40.0;
    const WIDTH: f32 = 675.0;
    const TOP: f32 = 18.0;
    const HEIGHT: f32 = 100.0;
    let peak = analysis.windows.iter().copied().max().unwrap_or(0);
    let high = (peak.max(PACE_RANGE.1 + 40) as f32 / 20.0).ceil() * 20.0;
    let low = (analysis
        .windows
        .iter()
        .copied()
        .min()
        .unwrap_or(PACE_RANGE.0)
        .min(PACE_RANGE.0 - 40) as f32
        / 20.0)
        .floor()
        * 20.0;
    let y = |value: f32| TOP + (high - value) / (high - low) * HEIGHT;
    let count = analysis.windows.len().max(1) as f32;
    let points = analysis
        .windows
        .iter()
        .enumerate()
        .map(|(index, value)| {
            format!(
                "{:.1},{:.1}",
                LEFT + (index as f32 + 0.5) / count * WIDTH,
                y(*value as f32)
            )
        })
        .collect::<Vec<_>>();
    let span = analysis.duration_seconds.max(1.0);
    let dots = analysis
        .filler_starts
        .iter()
        .map(|start| {
            let x = LEFT + (start / span).clamp(0.0, 1.0) * WIDTH;
            view! { <circle cx=format!("{x:.1}") cy="134" r="4"></circle> }
        })
        .collect_view();
    let band_top = y(PACE_RANGE.1 as f32);
    let band_bottom = y(PACE_RANGE.0 as f32);
    let label = format!(
        "{} {}–{} {}; {} {}",
        locale.text("Pace between", "Ritmo entre"),
        analysis.windows.iter().copied().min().unwrap_or(0),
        peak,
        locale.text("words per minute", "palavras por minuto"),
        analysis.filler_starts.len(),
        locale.text("fillers marked", "vícios de linguagem marcados")
    );
    let single = (points.len() == 1).then(|| {
        let (x, y) = points[0].split_once(',').unwrap_or(("0", "0"));
        view! { <circle class="speak-chart-point" cx=x.to_owned() cy=y.to_owned() r="4"></circle> }
    });
    view! {
        <svg class="speak-chart" role="img" aria-label=label viewBox="0 0 720 152">
            <rect class="speak-chart-band" x=LEFT y=format!("{band_top:.1}") width=WIDTH
                height=format!("{:.1}", band_bottom - band_top)></rect>
            <text class="speak-chart-note" x=LEFT + 4.0 y=format!("{:.1}", band_top + 12.0)>
                {locale.text("comfortable range", "faixa ideal")}</text>
            <g class="speak-chart-axis" text-anchor="end">
                <text x="32" y=format!("{:.1}", y(high) + 4.0)>{high as u32}</text>
                <text x="32" y=format!("{:.1}", y(low) + 4.0)>{low as u32}</text>
            </g>
            <polyline class="speak-chart-line" points=points.join(" ")></polyline>
            {single}
            <g class="speak-chart-fillers">{dots}</g>
            <g class="speak-chart-axis" text-anchor="middle">
                <text x=LEFT y="150">"0:00"</text>
                <text x=LEFT + WIDTH y="150" text-anchor="end">{duration(analysis.duration_seconds)}</text>
            </g>
        </svg>
    }
}

/// The transcript with fillers and pauses marked, or the plain text.
fn marked_transcript(locale: Locale, pieces: Vec<Piece>, text: Option<String>) -> Option<AnyView> {
    if pieces.is_empty() {
        return text.map(|text| view! { <p>{text}</p> }.into_any());
    }
    let parts = pieces
        .into_iter()
        .map(|piece| match piece {
            Piece::Words { text } => view! { {text}" " }.into_any(),
            Piece::Filler { text } => {
                view! { <mark class="speak-filler">{text}</mark>" " }.into_any()
            }
            Piece::Pause { seconds: gap } => {
                let long = gap >= LONG_PAUSE_SECONDS;
                view! {
                    <span class="speak-pause" data-long=long.to_string()>
                        {format!("[{} {}]", locale.text("pause", "pausa"), seconds(locale, gap))}
                    </span>" "
                }
                .into_any()
            }
        })
        .collect_view();
    Some(view! { <p>{parts}</p> }.into_any())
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
        pieces,
        delete_csrf,
        ..
    } = page;
    let spoken = analysis.as_ref().map(|analysis| {
        format!(
            "{} {}",
            duration(analysis.duration_seconds),
            locale.text("of speech", "de fala")
        )
    });
    let transcript_view = marked_transcript(locale, pieces, transcript);
    let body = match (analysis, state.as_str()) {
        (Some(analysis), _) => {
            let pace = if analysis.words_per_minute > PACE_RANGE.1 {
                "fast"
            } else if analysis.words_per_minute < PACE_RANGE.0 {
                "slow"
            } else {
                "good"
            };
            let filler_total: u32 = analysis.fillers.iter().map(|filler| filler.count).sum();
            let suggestions = analysis
                .suggestions
                .iter()
                .map(|suggestion| suggestion_text(locale, *suggestion, &analysis))
                .collect::<Vec<_>>();
            let filler_tone = if analysis.suggestions.contains(&Suggestion::FewerFillers) { "warn" } else { "ok" };
            let pause_tone = if analysis.long_pauses > 0 { "warn" } else { "ok" };
            let per_minute = decimal(locale, analysis.fillers_per_minute);
            view! {
                <section class="speak-analysis" aria-labelledby="speak-analysis-title">
                    <h2 id="speak-analysis-title" class="visually-hidden">{locale.text("Analysis", "Análise")}</h2>
                    <dl class="speak-tiles">
                        <div data-pace=pace><dt>{locale.text("Words per minute", "Palavras por minuto")}</dt>
                            <dd>{analysis.words_per_minute}</dd>
                            <small>{format!("{} {}–{}", locale.text("comfortable", "ideal"), PACE_RANGE.0, PACE_RANGE.1)}</small></div>
                        <div data-tone=filler_tone>
                            <dt>{locale.text("Filler words", "Vícios de linguagem")}</dt><dd>{filler_total}</dd>
                            <small>{format!("{per_minute} {}", locale.text("per minute", "por minuto"))}</small></div>
                        <div><dt>{locale.text("Pauses", "Pausas")}</dt><dd>{analysis.pauses}</dd>
                            <small>{locale.text("over 1 s", "acima de 1 s")}</small></div>
                        <div data-tone=pause_tone>
                            <dt>{locale.text("Longest pause", "Maior pausa")}</dt><dd>{seconds(locale, analysis.longest_pause_seconds)}</dd>
                            <small>{format!("{} {}", analysis.long_pauses, locale.text("over 3 s", "acima de 3 s"))}</small></div>
                        <div><dt>{locale.text("Words", "Palavras")}</dt><dd>{analysis.words}</dd>
                            <small>{duration(analysis.duration_seconds)}</small></div>
                    </dl>
                    <figure class="speak-pace">
                        <figcaption>
                            <span>{locale.text("Pace through the talk · dots mark filler words", "Ritmo ao longo da fala · pontos marcam vícios de linguagem")}</span>
                            <span class="speak-legend"><span data-key="pace">{locale.text("words/min", "palavras/min")}</span>
                                <span data-key="filler">{locale.text("filler", "vício")}</span></span>
                        </figcaption>
                        {pace_chart(locale, &analysis)}
                    </figure>
                    <div class="speak-columns">
                        {transcript_view.map(|text| view! {
                            <section class="speak-transcript" aria-labelledby="speak-transcript-title">
                                <h3 id="speak-transcript-title">{locale.text("Transcript", "Trecho transcrito")}</h3>
                                {text}
                                {(!analysis.fillers.is_empty()).then(|| view! {
                                    <ul class="speak-fillers">{analysis.fillers.iter().map(|filler| view! {
                                        <li><span class="pill" data-tone="orange">{format!("“{}” ×{}", filler.filler, filler.count)}</span></li>
                                    }).collect_view()}</ul>
                                })}
                            </section>
                        })}
                        <section class="speak-coach" aria-labelledby="speak-coach-title">
                            <h3 id="speak-coach-title">{locale.text("What to work on", "O que treinar")}</h3>
                            {if suggestions.is_empty() {
                                view! { <p class="speak-tip">{locale.text("Pace, pauses and fillers are within the targets. Keep practising this rhythm.",
                                    "Ritmo, pausas e vícios estão dentro das metas. Continue treinando neste ritmo.")}</p> }.into_any()
                            } else {
                                view! { <ul>{suggestions.into_iter().map(|text| view! { <li class="speak-tip">{text}</li> }).collect_view()}</ul> }.into_any()
                            }}
                        </section>
                    </div>
                </section>
            }
            .into_any()
        }
        (None, "queued" | "leased") => view! {
            <p class="speak-state card">{state_label(locale, &state)}" · "
                <a href="">{locale.text("Refresh", "Atualizar")}</a></p>
            {transcript_view.map(|text| view! { <section class="speak-transcript card">{text}</section> })}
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
            <header class="speak-heading">
                <p class="eyebrow"><a href=format!("/{code}/speaking")>{locale.text("Speaking and diction coach", "Coach de oratória e dicção")}</a></p>
                <h1>{title}</h1>
                {spoken.map(|text| view! { <p class="speak-meta">{text}</p> })}
            </header>
            {body}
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
                course: None,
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
                pieces: learning_domain::speech::transcript("pt-BR", &words),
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
        assert!(
            html.contains("<mark class=\"speak-filler\">né</mark>"),
            "fillers are marked in place"
        );
        assert!(
            html.contains("[pausa 4,1 s]"),
            "long pauses show where they happened"
        );
        assert!(
            html.contains("class=\"speak-chart\"") && html.contains("<circle cx="),
            "the pace chart marks fillers"
        );
        assert!(html.contains("action=\"/pt-BR/speaking/r1/delete\""));
    }
}
