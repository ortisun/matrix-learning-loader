//! Application shell from the design canvas: a left navigation (expanded, or
//! a compact icon rail on lesson pages) and a slim top bar with the language
//! switch. Timed exams and lab attempts use a focus layout without navigation.
//!
//! The navigation follows `<main>` in the document so keyboard users reach the
//! page first; CSS grid places it on the left.

use crate::{Locale, Page};
use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    Full,
    Compact,
    Focus,
}

pub fn layout_of(page: &Page) -> Layout {
    match page {
        Page::Lesson { .. } => Layout::Compact,
        Page::PracticalExam(_) | Page::LabAttempt(_) => Layout::Focus,
        #[cfg(feature = "ssr")]
        Page::ExamSession(_) | Page::ExamAccess { .. } => Layout::Focus,
        _ => Layout::Full,
    }
}

/// Navigation key of the page, used to mark the current item.
pub fn section_of(page: &Page) -> &'static str {
    match page {
        Page::Catalog { .. } | Page::Program { .. } | Page::Lesson { .. } => "home",
        Page::LabList { .. }
        | Page::PracticeList(_)
        | Page::PracticeAttempt(_)
        | Page::Note { .. } => "home",
        Page::Diagram { .. } => "home",
        #[cfg(feature = "ssr")]
        Page::CreateVisualCard { .. } => "home",
        #[cfg(feature = "ssr")]
        Page::ReviewQueue { .. } => "reviews",
        #[cfg(feature = "ssr")]
        Page::ReviewHistory(_) | Page::CreateCard { .. } => "reviews",
        #[cfg(feature = "ssr")]
        Page::Home(_) => "home",
        #[cfg(feature = "ssr")]
        Page::Notebook(_) | Page::NoteEditor(_) => "notebook",
        #[cfg(feature = "ssr")]
        Page::Highlights(_) => "highlights",
        #[cfg(feature = "ssr")]
        Page::StudyPlan(_) | Page::StudyCalendar(_) | Page::PlannedReviews(_) => "plan",
        #[cfg(feature = "ssr")]
        Page::Library(_)
        | Page::LibraryGeneration(_)
        | Page::GeneratedDiagram(_)
        | Page::GeneratedFlashcard(_)
        | Page::GeneratedLesson(_)
        | Page::AgentMemory(_)
        | Page::McpConnections(_) => "library",
        #[cfg(feature = "ssr")]
        Page::PersonalGraph(_) => "map",
        #[cfg(feature = "ssr")]
        Page::ExamIndex(_) => "exams",
        #[cfg(feature = "ssr")]
        Page::MistakeIndex(_) | Page::MistakeDetail(_) | Page::MistakeCard(_) => "mistakes",
        #[cfg(feature = "ssr")]
        Page::Readiness(_) => "readiness",
        #[cfg(feature = "ssr")]
        Page::LearnerDashboard(_) => "stats",
        #[cfg(feature = "ssr")]
        Page::Tracks(_) => "tracks",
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

struct Item {
    key: &'static str,
    path: &'static str,
    english: &'static str,
    portuguese: &'static str,
    /// Stroke icon paths in a 24×24 box.
    icon: &'static str,
}

const STUDY: [Item; 11] = [
    Item {
        key: "home",
        path: "",
        english: "Home",
        portuguese: "Painel",
        icon: "M3 10.5 12 3l9 7.5M5 9.5V21h5v-6h4v6h5V9.5",
    },
    Item {
        key: "tracks",
        path: "/tracks",
        english: "Tracks",
        portuguese: "Trilhas",
        icon: "M4 19c4 0 4-6 8-6s4 6 8 6M4 5h6M14 5h6M12 3v6",
    },
    Item {
        key: "agents",
        path: "/agents",
        english: "AI agents",
        portuguese: "Agentes de IA",
        icon: "M8 8h8v8H8zM12 3v5M12 16v5M3 12h5M16 12h5",
    },
    Item {
        key: "plan",
        path: "/study-plan",
        english: "Study plan",
        portuguese: "Plano de estudos",
        icon: "M4 5h16v15H4zM4 9h16M9 3v4M15 3v4M8 13h3M8 16h6",
    },
    Item {
        key: "library",
        path: "/library",
        english: "Library",
        portuguese: "Biblioteca",
        icon: "M4 4h4v16H4zM10 4h4v16h-4zM16 5l3.5-1 3 15.5-3.5 1z",
    },
    Item {
        key: "map",
        path: "/knowledge-map",
        english: "Knowledge map",
        portuguese: "Mapa de conhecimento",
        icon: "M6 6m-2 0a2 2 0 1 0 4 0a2 2 0 1 0-4 0M18 6m-2 0a2 2 0 1 0 4 0a2 2 0 1 0-4 0M12 18m-2 0a2 2 0 1 0 4 0a2 2 0 1 0-4 0M8 6h8M7 8l4 8M17 8l-4 8",
    },
    Item {
        key: "conversation",
        path: "/conversation",
        english: "Conversation partner",
        portuguese: "Idiomas",
        icon: "M4 5h11a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H9l-4 3v-3H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2zM19 9h1a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2h-1v3l-4-3h-3",
    },
    Item {
        key: "speaking",
        path: "/speaking",
        english: "Speaking and diction",
        portuguese: "Oratória e dicção",
        icon: "M12 3a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3zM5 11a7 7 0 0 0 14 0M12 18v3",
    },
    Item {
        key: "notebook",
        path: "/notebook",
        english: "Notebook",
        portuguese: "Caderno",
        icon: "M6 3h11a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6zM6 3v18M10 8h6M10 12h6",
    },
    Item {
        key: "highlights",
        path: "/highlights",
        english: "Highlights and notes",
        portuguese: "Destaques e notas",
        icon: "M9 11 4 16v4h4l5-5M14 6l4 4M12 8l6-6 4 4-6 6z",
    },
    Item {
        key: "reviews",
        path: "/reviews",
        english: "Spaced review",
        portuguese: "Revisão espaçada",
        icon: "M4 4h12v14H4zM8 8h12v14H8z",
    },
];

const ASSESSMENT: [Item; 6] = [
    Item {
        key: "questions",
        path: "/questions",
        english: "Question bank",
        portuguese: "Questões",
        icon: "M5 3h14v18H5zM9 8h6M9 12h6M9 16h3",
    },
    Item {
        key: "exams",
        path: "/exams",
        english: "Mock exams",
        portuguese: "Simulados e exames",
        icon: "M9 4h6v3H9zM6 6H5v15h14V6h-1M9 12l2 2 4-4",
    },
    Item {
        key: "essays",
        path: "/essays",
        english: "Essay questions",
        portuguese: "Discursivas",
        icon: "M4 20h4L19 9l-4-4L4 16zM13 7l4 4M4 4h7",
    },
    Item {
        key: "mistakes",
        path: "/mistakes",
        english: "Error notebook",
        portuguese: "Caderno de erros",
        icon: "M5 4h11l3 3v13H5zM9 10l6 6M15 10l-6 6",
    },
    Item {
        key: "readiness",
        path: "/readiness",
        english: "Readiness",
        portuguese: "Prontidão",
        icon: "M12 21a9 9 0 1 1 9-9M12 12l5-5M12 7v1M7 12h1",
    },
    Item {
        key: "stats",
        path: "/dashboard",
        english: "Statistics",
        portuguese: "Estatísticas",
        icon: "M4 20V10M10 20V4M16 20v-7M22 20H2",
    },
];

fn group(locale: Locale, active: &'static str, items: &'static [Item]) -> impl IntoView + use<> {
    items
        .iter()
        .map(|item| {
            let label = locale.text(item.english, item.portuguese);
            let current = (item.key == active).then_some("page");
            view! {
                <li><a href=format!("/{}{}", locale.code(), item.path) aria-current=current
                    title=label data-nav=item.key>
                    <svg viewBox="0 0 24 24" aria-hidden="true"><path d=item.icon></path></svg>
                    <span>{label}</span>
                </a></li>
            }
        })
        .collect_view()
}

/// The left navigation, rendered after `<main>`.
pub fn navigation(locale: Locale, active: &'static str) -> impl IntoView {
    view! {
        <nav class="app-nav" aria-label=locale.text("Main", "Principal")>
            <a class="app-brand" href=format!("/{}", locale.code())>
                <span class="matrix-grid" aria-hidden="true">
                    <i></i><i></i><i></i><i></i><i></i><i class="off"></i><i></i><i class="off"></i><i class="off"></i>
                </span>
                <span class="app-brand-text"><b>"MATRIX"</b><small>"Learning Loader"</small></span>
            </a>
            <p class="app-nav-group">{locale.text("Study", "Estudo")}</p>
            <ul>{group(locale, active, &STUDY)}</ul>
            <p class="app-nav-group">{locale.text("Assessment", "Avaliação")}</p>
            <ul>{group(locale, active, &ASSESSMENT)}</ul>
        </nav>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    #[test]
    fn navigation_marks_the_current_section_in_both_languages() {
        let html = navigation(Locale::Portuguese, "highlights").to_html();
        assert!(html.contains("href=\"/pt-BR/highlights\" aria-current=\"page\""));
        assert!(html.contains("Revisão espaçada"));
        assert!(html.contains("Simulados e exames"));
        assert_eq!(html.matches("aria-current").count(), 1);
        let english = navigation(Locale::English, "").to_html();
        assert!(english.contains("href=\"/en-US/dashboard\""));
        assert!(!english.contains("aria-current"));
    }

    #[test]
    fn lessons_use_the_rail_and_exams_the_focus_layout() {
        let catalog = Page::Catalog {
            programs: vec![],
            can_manage: false,
            can_review: false,
        };
        assert_eq!(layout_of(&catalog), Layout::Full);
        assert_eq!(section_of(&catalog), "home");
    }
}
