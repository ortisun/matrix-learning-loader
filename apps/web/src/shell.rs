//! Application shell from the design system: a top bar with the brand, the
//! seven areas (Today, Map, Study, Practice, Notebook, Progress, Tutors), the
//! language switch and "Start session", and under it the tabs of the current
//! area. Timed exams and lab attempts use a focus layout without navigation.
//!
//! A skip link precedes the bar so keyboard users reach the page first.

use crate::{Locale, Page};
use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    Full,
    Focus,
}

pub fn layout_of(page: &Page) -> Layout {
    match page {
        Page::PracticalExam(_) | Page::LabAttempt(_) => Layout::Focus,
        #[cfg(feature = "ssr")]
        Page::ExamSession(_) | Page::ExamAccess { .. } | Page::Session(_) => Layout::Focus,
        _ => Layout::Full,
    }
}

/// Navigation key of the page: a tab of an area, or `home` and `lessons`,
/// which select an area without a tab of their own.
pub fn section_of(page: &Page) -> &'static str {
    match page {
        Page::Catalog { .. } => "home",
        Page::Program { .. } | Page::Lesson { .. } => "lessons",
        Page::LabList { .. }
        | Page::PracticeList(_)
        | Page::PracticeAttempt(_)
        | Page::Note { .. } => "lessons",
        Page::Diagram { drawing, .. } if drawing.is_some() => "notebook",
        Page::Diagram { .. } => "lessons",
        #[cfg(feature = "ssr")]
        Page::CreateVisualCard { .. } => "lessons",
        #[cfg(feature = "ssr")]
        Page::ReviewQueue { .. } => "reviews",
        #[cfg(feature = "ssr")]
        Page::ReviewHistory(_) | Page::CreateCard { .. } => "reviews",
        #[cfg(feature = "ssr")]
        Page::Today(_) | Page::Session(_) => "home",
        #[cfg(feature = "ssr")]
        Page::KnowledgeMap(_) | Page::Explanation(_) => "map",
        Page::NoteEditor(_) => "notebook",
        #[cfg(feature = "ssr")]
        Page::Notebook(_) => "notebook",
        #[cfg(feature = "ssr")]
        Page::Highlights(_) => "highlights",
        #[cfg(feature = "ssr")]
        Page::StudyPlan(_) | Page::StudyCalendar(_) | Page::PlannedReviews(_) => "plan",
        #[cfg(feature = "ssr")]
        Page::Library(_)
        | Page::LibraryGeneration(_)
        | Page::GeneratedDiagram(_)
        | Page::GeneratedFlashcard(_)
        | Page::GeneratedLesson(_) => "library",
        #[cfg(feature = "ssr")]
        Page::AgentMemory(_) => "memory",
        #[cfg(feature = "ssr")]
        Page::McpConnections(_) => "connections",
        #[cfg(feature = "ssr")]
        Page::PersonalGraph(_) | Page::ConnectionsGraph(_) => "graph",
        #[cfg(feature = "ssr")]
        Page::ExamIndex(_) => "exams",
        #[cfg(feature = "ssr")]
        Page::MistakeIndex(_) | Page::MistakeDetail(_) | Page::MistakeCard(_) => "mistakes",
        #[cfg(feature = "ssr")]
        Page::Readiness(_) => "readiness",
        #[cfg(feature = "ssr")]
        Page::LearnerDashboard(_) => "stats",
        #[cfg(feature = "ssr")]
        Page::Tracks(_) | Page::Topic(_) => "tracks",
        #[cfg(feature = "ssr")]
        Page::QuestionPractice(_) | Page::QuestionNotebook(_) => "questions",
        #[cfg(feature = "ssr")]
        Page::EssayList(_) | Page::Essay(_) => "essays",
        #[cfg(feature = "ssr")]
        Page::Agents(_) => "agents",
        #[cfg(feature = "ssr")]
        Page::Speaking(_) | Page::SpeakingRecording(_) => "speaking",
        #[cfg(feature = "ssr")]
        Page::Conversations(_) | Page::Conversation(_) => "conversation",
        _ => "",
    }
}

struct Tab {
    key: &'static str,
    path: &'static str,
    english: &'static str,
    portuguese: &'static str,
}

const fn tab(
    key: &'static str,
    path: &'static str,
    english: &'static str,
    portuguese: &'static str,
) -> Tab {
    Tab {
        key,
        path,
        english,
        portuguese,
    }
}

struct Area {
    key: &'static str,
    path: &'static str,
    english: &'static str,
    portuguese: &'static str,
    tabs: &'static [Tab],
    /// Sections that belong to the area without a tab of their own.
    also: &'static [&'static str],
}

const AREAS: [Area; 7] = [
    Area {
        key: "home",
        path: "",
        english: "Today",
        portuguese: "Hoje",
        tabs: &[],
        also: &["home"],
    },
    Area {
        key: "map",
        path: "/map",
        english: "Map",
        portuguese: "Mapa",
        tabs: &[
            tab("map", "/map", "Knowledge map", "Mapa do conhecimento"),
            tab("tracks", "/tracks", "My tracks", "Minhas trilhas"),
        ],
        also: &[],
    },
    Area {
        key: "study",
        path: "/study-plan",
        english: "Study",
        portuguese: "Estudar",
        tabs: &[
            tab("plan", "/study-plan", "Study plan", "Plano de estudos"),
            tab("library", "/library", "Library", "Biblioteca"),
            tab("conversation", "/conversation", "Languages", "Idiomas"),
            tab(
                "speaking",
                "/speaking",
                "Speaking and diction",
                "Oratória e dicção",
            ),
        ],
        also: &["lessons"],
    },
    Area {
        key: "practice",
        path: "/exams",
        english: "Practice",
        portuguese: "Praticar",
        tabs: &[
            tab("exams", "/exams", "Mock exams", "Simulados"),
            tab(
                "questions",
                "/questions",
                "Question bank",
                "Banco de questões",
            ),
            tab("essays", "/essays", "Essay questions", "Discursivas"),
            tab(
                "mistakes",
                "/mistakes",
                "Error notebook",
                "Caderno de erros",
            ),
        ],
        also: &[],
    },
    Area {
        key: "notebook",
        path: "/notebook",
        english: "Notebook",
        portuguese: "Caderno",
        tabs: &[
            tab("notebook", "/notebook", "Notebook", "Caderno"),
            tab(
                "graph",
                "/notebook/graph",
                "Connections graph",
                "Grafo de conexões",
            ),
            tab(
                "highlights",
                "/highlights",
                "Highlights and notes",
                "Destaques e notas",
            ),
            tab("reviews", "/reviews", "Spaced review", "Revisão espaçada"),
        ],
        also: &[],
    },
    Area {
        key: "progress",
        path: "/dashboard",
        english: "Progress",
        portuguese: "Progresso",
        tabs: &[
            tab("stats", "/dashboard", "Statistics", "Estatísticas"),
            tab("readiness", "/readiness", "Readiness", "Prontidão"),
        ],
        also: &[],
    },
    Area {
        key: "tutors",
        path: "/agents",
        english: "Tutors",
        portuguese: "Tutores",
        tabs: &[
            tab("agents", "/agents", "AI agents", "Agentes de IA"),
            tab("memory", "/library/memory", "Agent memory", "Memória"),
            tab(
                "connections",
                "/connections/mcp",
                "MCP connections",
                "Conexões MCP",
            ),
        ],
        also: &[],
    },
];

fn area_of(section: &str) -> Option<&'static Area> {
    AREAS
        .iter()
        .find(|area| area.also.contains(&section) || area.tabs.iter().any(|tab| tab.key == section))
}

/// The brand mark: a 3×3 grid with three cells off.
fn brand(locale: Locale) -> impl IntoView {
    view! {
        <a class="app-brand" href=format!("/{}", locale.code())
            aria-label=locale.text("Matrix Learning Loader, home", "Matrix Learning Loader, início")>
            <span class="matrix-grid" aria-hidden="true">
                <i></i><i></i><i></i><i></i><i></i><i class="off"></i><i></i><i class="off"></i><i class="off"></i>
            </span>
            <span class="app-brand-text"><b>"Matrix"</b>" "<span>"Learning Loader"</span></span>
        </a>
    }
}

fn languages(locale: Locale, path: &str) -> impl IntoView + use<> {
    view! {
        <nav class="app-language" aria-label=locale.text("Language", "Idioma")>
            <a lang="en-US" href=format!("/en-US{path}") aria-current=(locale == Locale::English).then_some("page")>"English"</a>
            <a lang="pt-BR" href=format!("/pt-BR{path}") aria-current=(locale == Locale::Portuguese).then_some("page")>"Português"</a>
        </nav>
    }
}

/// The top bar: brand, areas, language and "Start session", then the tabs of
/// the current area. A focus layout keeps only the brand and the language.
pub fn top_bar(
    locale: Locale,
    section: &'static str,
    layout: Layout,
    path: &str,
) -> impl IntoView + use<> {
    let code = locale.code();
    let current = area_of(section);
    let skip = view! { <a class="skip-link" href="#main">{locale.text("Skip to content", "Pular para o conteúdo")}</a> };
    if layout == Layout::Focus {
        return view! {
            {skip}
            <header class="app-top">
                <div class="app-bar">{brand(locale)}<div class="app-tools">{languages(locale, path)}</div></div>
            </header>
        }
        .into_any();
    }
    let areas = AREAS
        .iter()
        .map(|area| {
            let active = current.is_some_and(|c| c.key == area.key);
            view! {
                <a href=format!("/{code}{}", area.path) data-nav=area.key
                    aria-current=active.then_some("true")>{locale.text(area.english, area.portuguese)}</a>
            }
        })
        .collect_view();
    let tabs = current.filter(|area| !area.tabs.is_empty()).map(|area| {
        let label = locale.text(area.english, area.portuguese);
        let links = area
            .tabs
            .iter()
            .map(|tab| {
                view! {
                    <a href=format!("/{code}{}", tab.path) data-nav=tab.key
                        aria-current=(tab.key == section).then_some("page")>{locale.text(tab.english, tab.portuguese)}</a>
                }
            })
            .collect_view();
        view! { <nav class="app-subnav" aria-label=label><div>{links}</div></nav> }
    });
    view! {
        {skip}
        <header class="app-top">
            <div class="app-bar">
                {brand(locale)}
                <nav class="app-nav" aria-label=locale.text("Main", "Navegação principal")>{areas}</nav>
                <div class="app-tools">
                    {languages(locale, path)}
                    <a class="button primary app-session" href=format!("/{code}#today-session")>
                        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 5l12 7-12 7z"></path></svg>
                        <span>{locale.text("Start session", "Começar sessão")}</span>
                    </a>
                </div>
            </div>
            {tabs}
        </header>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    #[test]
    fn the_bar_marks_the_area_and_its_tab_in_both_languages() {
        let html = top_bar(
            Locale::Portuguese,
            "highlights",
            Layout::Full,
            "/highlights",
        )
        .to_html();
        assert!(
            html.contains("data-nav=\"notebook\" aria-current=\"true\">Caderno</a>"),
            "{html}"
        );
        assert!(
            html.contains("data-nav=\"highlights\" aria-current=\"page\">Destaques e notas</a>")
        );
        assert!(html.contains("href=\"/pt-BR/notebook/graph\" data-nav=\"graph\""));
        assert!(html.contains("Revisão espaçada"));
        assert_eq!(html.matches("aria-current=\"true\"").count(), 1);
        assert_eq!(
            html.matches("aria-current=\"page\"").count(),
            2,
            "the tab and the language"
        );
        assert!(html.contains("href=\"/en-US/highlights\""));
        let english = top_bar(Locale::English, "", Layout::Full, "").to_html();
        assert!(english.contains("href=\"/en-US/dashboard\" data-nav=\"progress\""));
        assert!(english.contains("Start session"));
        assert!(!english.contains("app-subnav"));
        assert!(!english.contains("aria-current=\"true\""));
    }

    #[test]
    fn lessons_belong_to_study_and_exams_hide_the_navigation() {
        let catalog = Page::Catalog {
            programs: vec![],
            can_manage: false,
            can_review: false,
        };
        assert_eq!(layout_of(&catalog), Layout::Full);
        assert_eq!(section_of(&catalog), "home");
        let lesson = top_bar(Locale::Portuguese, "lessons", Layout::Full, "").to_html();
        assert!(lesson.contains("data-nav=\"study\" aria-current=\"true\">Estudar</a>"));
        assert!(lesson.contains("Plano de estudos"));
        assert!(!lesson.contains("aria-current=\"page\">Plano"));
        let focus = top_bar(Locale::Portuguese, "", Layout::Focus, "").to_html();
        assert!(!focus.contains("app-nav"));
        assert!(!focus.contains("Começar sessão"));
        assert!(focus.contains("skip-link"));
    }

    #[test]
    fn every_section_belongs_to_one_area() {
        for section in [
            "home",
            "lessons",
            "plan",
            "library",
            "conversation",
            "speaking",
            "tracks",
            "exams",
            "questions",
            "essays",
            "mistakes",
            "notebook",
            "graph",
            "highlights",
            "reviews",
            "stats",
            "readiness",
            "agents",
            "memory",
            "connections",
        ] {
            assert_eq!(
                AREAS
                    .iter()
                    .filter(|area| area.also.contains(&section)
                        || area.tabs.iter().any(|tab| tab.key == section))
                    .count(),
                1,
                "{section}"
            );
        }
    }
}
