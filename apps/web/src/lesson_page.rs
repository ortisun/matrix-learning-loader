use crate::{Link, Locale, lesson_text};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// Active study time for the signed-in learner, in seconds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StudyTime {
    pub lesson_seconds: i64,
    pub topic_seconds: i64,
    pub today_seconds: i64,
    pub csrf: String,
}

/// Compact duration such as `45 s`, `12 min` or `1 h 05 min`.
pub fn study_duration(seconds: i64) -> String {
    let seconds = seconds.max(0);
    if seconds < 60 {
        format!("{seconds} s")
    } else if seconds < 3600 {
        format!("{} min", seconds / 60)
    } else {
        format!("{} h {:02} min", seconds / 3600, (seconds % 3600) / 60)
    }
}

fn source_label(url: &str) -> (String, String) {
    let rest = url.trim_start_matches("https://");
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.trim_start_matches("www.").to_owned();
    let path = path.trim_end_matches('/');
    let tail = path.rsplit('/').find(|part| !part.is_empty()).unwrap_or("");
    let readable = tail
        .trim_end_matches(".html")
        .trim_end_matches(".pdf")
        .replace(['-', '_'], " ")
        .replace("%20", " ");
    let readable = match readable.strip_prefix("rfc") {
        Some(number) if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) => {
            format!("RFC {number}")
        }
        _ => readable,
    };
    (
        host,
        if readable.is_empty() {
            url.to_owned()
        } else {
            readable
        },
    )
}

#[component]
pub fn LessonScreen(
    locale: Locale,
    edition: String,
    program: Link,
    title: String,
    body: String,
    sources: Vec<String>,
    revision: i32,
    study: Option<StudyTime>,
    highlights: Option<String>,
) -> AnyView {
    let document = lesson_text::parse(&body);
    let minutes = lesson_text::reading_minutes(document.words);
    let base = format!("/{}/lessons/{edition}", locale.code());
    let assets = format!("/lesson-assets/{edition}");
    let toc = document.toc;
    let has_toc = toc.len() >= 2;
    let practice = [
        (
            format!("{base}/assessments"),
            locale.text("Theoretical practice", "Prática teórica"),
            "?",
        ),
        (
            format!("{base}/labs"),
            locale.text("Laboratories", "Laboratórios"),
            ">_",
        ),
        (
            format!("{base}/cards/new"),
            locale.text("Create flashcard", "Criar cartão"),
            "+",
        ),
        (
            format!("{base}/cards/visual/new"),
            locale.text("Create visual flashcard", "Criar cartão visual"),
            "◧",
        ),
        (
            format!("{base}/note"),
            locale.text("Personal note", "Nota pessoal"),
            "✎",
        ),
        (format!("{base}/diagrams/excalidraw"), "Excalidraw", "◇"),
        (format!("{base}/diagrams/drawio"), "Draw.io", "▦"),
    ];
    let sources: Vec<_> = sources
        .into_iter()
        .filter(|url| url.starts_with("https://"))
        .collect();

    let hero = view! {
        <header class="lesson-hero">
            <nav class="lesson-trail" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}/programs/{}", locale.code(), program.id)>{program.title}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Lesson", "Aula")}</span>
            </nav>
            <h1>{title}</h1>
            <p class="lesson-meta">
                <span>{format!("{minutes} {}", locale.text("min read", "min de leitura"))}</span>
                <span>{format!("{} {revision}", locale.text("Revision", "Revisão"))}</span>
                {study.map(|study| {
                    let lesson_label = locale.text("on this lesson", "nesta aula");
                    let topic_label = locale.text("on this topic", "neste tema");
                    let today_label = locale.text("today", "hoje");
                    view! {
                        <span id="study-timer" class="study-timer" data-edition=edition.clone()
                            data-csrf=study.csrf data-lesson=study.lesson_seconds.to_string()
                            data-topic=study.topic_seconds.to_string() data-today=study.today_seconds.to_string()
                            data-label-lesson=lesson_label data-label-topic=topic_label data-label-today=today_label
                            role="timer" aria-live="off">
                            <b data-part="lesson">{study_duration(study.lesson_seconds)}</b>" "{lesson_label}
                            <i aria-hidden="true">" · "</i>
                            <b data-part="topic">{study_duration(study.topic_seconds)}</b>" "{topic_label}
                            <i aria-hidden="true">" · "</i>
                            <b data-part="today">{study_duration(study.today_seconds)}</b>" "{today_label}
                        </span>
                    }
                })}
            </p>
        </header>
    }
    .into_any();
    let contents = has_toc.then(|| {
        view! {
            <nav class="lesson-toc" aria-labelledby="lesson-toc-title">
                <details open>
                    <summary id="lesson-toc-title">{locale.text("On this page", "Nesta aula")}</summary>
                    <ol>{toc.into_iter().map(|(id, text)| view! {
                        <li><a href=format!("#{id}")>{text}</a></li>
                    }).collect_view()}</ol>
                </details>
            </nav>
        }
        .into_any()
    });
    let practice = view! {
        <section class="lesson-practice" aria-labelledby="lesson-practice-title">
            <h2 id="lesson-practice-title">{locale.text("Practice this lesson", "Pratique esta aula")}</h2>
            <ul>{practice.into_iter().map(|(href, label, glyph)| view! {
                <li><a href=href><span aria-hidden="true">{glyph}</span>{label}</a></li>
            }).collect_view()}</ul>
        </section>
    }
    .into_any();
    let reading = (!sources.is_empty()).then(|| {
        view! {
            <section class="lesson-sources" aria-labelledby="lesson-sources-title">
                <h2 id="lesson-sources-title">{locale.text("Further reading", "Leituras complementares")}</h2>
                <ol>{sources.into_iter().map(|url| {
                    let (host, label) = source_label(&url);
                    view! { <li><a class="external" href=url target="_blank" rel="noopener noreferrer">
                        <span>{label}</span><small>{host}</small>
                    </a></li> }
                }).collect_view()}</ol>
            </section>
        }
        .into_any()
    });
    let copy = lesson_text::render_blocks(document.blocks, locale, &assets);
    let (marking, overlays) = match highlights {
        Some(csrf) => {
            let (rail, overlays) =
                crate::highlights_page::lesson_tools(locale, edition.clone(), csrf);
            (Some(rail), Some(overlays))
        }
        None => (None, None),
    };
    view! {
        <div class="reading-progress" aria-hidden="true"></div>
        <article class="lesson-page" data-edition=edition>
            {hero}
            <div class="lesson-grid" class:without-toc=!has_toc>
                {contents}
                <div class="lesson-copy">{copy}</div>
                <aside class="lesson-rail" aria-label=locale.text("Study tools", "Ferramentas de estudo")>
                    {practice}
                    {marking}
                    {reading}
                </aside>
            </div>
            {overlays}
        </article>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    #[test]
    fn lesson_page_has_contents_figures_sources_and_practice() {
        let html = view! {
            <LessonScreen locale=Locale::English edition="edition-uuid".into()
                program=Link { id: "program-uuid".into(), title: "CKA".into() }
                title="DNS".into() revision=2
                study=Some(StudyTime { lesson_seconds: 3900, topic_seconds: 7260, today_seconds: 45, csrf: "seal".into() })
                highlights=Some("hl-seal".into())
                body="## First\n\nText with [docs](https://kubernetes.io/docs/).\n\n![Path](asset:dns.svg \"Query path\")\n\n## Second\n\nMore.".into()
                sources=vec!["https://www.rfc-editor.org/rfc/rfc1034".into(), "http://insecure.example".into()]/>
        }
        .to_html();
        assert!(html.contains("href=\"#first\""));
        assert!(html.contains("src=\"/lesson-assets/edition-uuid/dns.svg\""));
        assert!(html.contains("target=\"_blank\" rel=\"noopener noreferrer\""));
        assert!(html.contains("rfc-editor.org"));
        assert!(!html.contains("insecure.example"));
        assert!(html.contains("href=\"/en-US/lessons/edition-uuid/labs\""));
        assert!(html.contains("id=\"study-timer\""));
        assert!(html.contains("data-csrf=\"seal\""));
        assert!(html.contains("1 h 05 min"));
        assert!(html.contains("2 h 01 min"));
        assert!(html.contains("45 s"));
        assert!(html.contains("id=\"lesson-highlights\""));
        assert!(html.contains("data-csrf=\"hl-seal\""));
        assert!(html.contains("id=\"hl-toolbar\""));
        assert_eq!(html.matches("class=\"hl-swatch-button\"").count(), 8);
    }

    #[test]
    fn study_durations_are_compact() {
        assert_eq!(study_duration(-5), "0 s");
        assert_eq!(study_duration(59), "59 s");
        assert_eq!(study_duration(720), "12 min");
        assert_eq!(study_duration(3900), "1 h 05 min");
    }

    #[test]
    fn source_labels_are_readable() {
        assert_eq!(
            source_label("https://www.rfc-editor.org/rfc/rfc8446"),
            ("rfc-editor.org".to_owned(), "RFC 8446".to_owned())
        );
        assert_eq!(
            source_label(
                "https://kubernetes.io/docs/concepts/services-networking/dns-pod-service/"
            ),
            ("kubernetes.io".to_owned(), "dns pod service".to_owned())
        );
    }
}
