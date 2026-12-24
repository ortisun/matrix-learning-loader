#[cfg(feature = "ssr")]
pub mod agent_memory;
#[cfg(feature = "ssr")]
pub mod agents_page;
pub mod assessment;
#[cfg(feature = "ssr")]
pub mod authoring;
#[cfg(feature = "ssr")]
pub mod blueprint_studio;
#[cfg(feature = "ssr")]
pub mod catalog_admin;
#[cfg(feature = "ssr")]
pub mod connections_page;
pub mod conversation_page;
#[cfg(feature = "ssr")]
pub mod editorial;
#[cfg(feature = "ssr")]
pub mod error_notebook;
pub mod essays_page;
#[cfg(any(test, all(feature = "hydrate", target_arch = "wasm32")))]
mod exam_autosave;
#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
mod exam_countdown;
#[cfg(feature = "ssr")]
pub mod examination;
#[cfg(feature = "ssr")]
pub mod generated_diagram;
#[cfg(feature = "ssr")]
pub mod generated_flashcard;
#[cfg(feature = "ssr")]
pub mod generated_laboratory;
#[cfg(feature = "ssr")]
pub mod generated_lesson;
#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
mod highlight_marks;
pub mod highlights_page;
#[cfg(feature = "ssr")]
pub mod home_page;
mod lab;
#[cfg(feature = "ssr")]
mod lab_policy;
#[cfg(feature = "ssr")]
pub mod learner_dashboard;
mod lesson_chart;
mod lesson_code;
pub mod lesson_page;
#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
mod lesson_reader;
pub mod lesson_simulation;
mod lesson_text;
/// Reading time of a lesson body, 220 words a minute: the lesson header and
/// the session plan share it.
pub use lesson_text::{digest as lesson_digest, reading_minutes};
#[cfg(feature = "ssr")]
pub mod explanation_page;
#[cfg(feature = "ssr")]
pub mod knowledge_map_page;
#[cfg(feature = "ssr")]
pub mod library;
#[cfg(feature = "ssr")]
pub mod library_generation;
#[cfg(feature = "ssr")]
pub mod mcp_connections;
mod note;
pub mod notebook_page;
#[cfg(feature = "ssr")]
pub mod personal_graph;
#[cfg(feature = "ssr")]
pub mod practical_blueprint_studio;
pub mod practical_exam_tasks;
pub mod practical_examination;
pub mod question_bank;
#[cfg(feature = "ssr")]
pub mod question_studio;
#[cfg(feature = "ssr")]
pub mod readiness;
#[cfg(feature = "ssr")]
pub mod review_page;
#[cfg(feature = "ssr")]
pub mod scenario_studio;
#[cfg(feature = "ssr")]
pub mod session_page;
pub mod shell;
pub mod speaking_page;
#[cfg(feature = "ssr")]
pub mod statistics_view;
#[cfg(feature = "ssr")]
pub mod study_plan;
#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
mod study_timer;
mod terminal;
#[cfg(feature = "ssr")]
pub mod today_page;
#[cfg(feature = "ssr")]
pub mod topic_page;
pub mod tracks_page;
#[cfg(any(test, all(feature = "hydrate", target_arch = "wasm32")))]
mod visual_preview;
#[cfg(feature = "ssr")]
pub mod visual_recall;
use learning_domain::practical;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

fn textarea_text(value: &str) -> String {
    // Tachys emits textarea children verbatim in SSR. The DOM renderer takes the original text.
    if cfg!(target_arch = "wasm32") {
        return value.to_owned();
    }
    let escaped = value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    if escaped.starts_with('\n') {
        // HTML parsers consume the first line break after the opening textarea tag.
        format!("\n{escaped}")
    } else {
        escaped
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    English,
    Portuguese,
}

impl Locale {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "en-US" => Some(Self::English),
            "pt-BR" => Some(Self::Portuguese),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en-US",
            Self::Portuguese => "pt-BR",
        }
    }

    fn text(self, english: &'static str, portuguese: &'static str) -> &'static str {
        match self {
            Self::English => english,
            Self::Portuguese => portuguese,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Link {
    pub id: String,
    pub title: String,
}

#[cfg(feature = "ssr")]
#[derive(Clone, Serialize, Deserialize)]
pub struct Recall {
    pub id: String,
    pub question: String,
    pub answer: String,
    pub sequence: i32,
    pub csrf: String,
    #[serde(default)]
    pub mistake_entry: Option<String>,
    #[serde(default)]
    pub visual: Option<visual_recall::VisualRecall>,
    /// `basic`, `cloze` or `visual`.
    #[serde(default)]
    pub kind: String,
    /// Days until the next review for Again, Hard, Good and Easy.
    #[serde(default)]
    pub intervals: Vec<i32>,
    /// The lesson the card was made from.
    #[serde(default)]
    pub source: Option<Link>,
    /// For command cards: what the learner typed and whether it matched.
    #[serde(default)]
    pub typed: Option<String>,
    #[serde(default)]
    pub typed_matches: Option<bool>,
}

#[cfg(feature = "ssr")]
#[derive(Clone, Serialize, Deserialize)]
pub struct ReviewRecord {
    pub question: String,
    pub rating: i16,
    pub predicted: Option<f32>,
    pub reviewed: String,
    pub due: String,
    pub interval: i32,
    #[serde(default)]
    pub mistake_entry: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct LabOption {
    pub scenario: String,
    pub request: String,
    pub title: String,
    pub instructions: String,
    pub csrf: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct LabPolicyLink {
    pub scenario: String,
    pub title: String,
}

#[cfg(feature = "ssr")]
#[derive(Clone)]
pub struct LabPolicyForm {
    pub edition: String,
    pub lesson_title: String,
    pub scenario: String,
    pub title: String,
    pub instructions: String,
    pub request: String,
    pub csrf: String,
    pub policy: String,
    pub invalid: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LabCriterionResult {
    pub path: String,
    pub earned: u32,
    pub possible: u32,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct LabStatus {
    #[serde(default)]
    pub terminal_csrf: Option<String>,
    #[serde(default)]
    pub study: Option<(practical::PracticalRecord, practical::PracticeNext)>,
    #[serde(default)]
    pub mistake_csrf: Option<String>,
    pub id: String,
    pub edition_locale: Option<String>,
    pub edition: String,
    pub title: String,
    pub state: String,
    pub instructions: String,
    pub expires: String,
    pub score: Option<String>,
    pub maximum: Option<String>,
    pub criteria: Vec<LabCriterionResult>,
    pub csrf: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub enum Page {
    Catalog {
        programs: Vec<Link>,
        can_manage: bool,
        #[serde(default)]
        can_review: bool,
    },
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    ExamIndex(examination::ExamIndex),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    ExamSession(Box<examination::SessionView>),
    PracticalExam(Box<practical_examination::PracticalExam>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    ExamAccess {
        reason: examination::AccessNotice,
        attempt: Option<String>,
    },
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    MistakeIndex(error_notebook::MistakeIndex),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    MistakeDetail(Box<error_notebook::MistakeDetail>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    MistakeCard(error_notebook::MistakeCardDraft),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    LearnerDashboard(Box<learner_dashboard::Dashboard>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    Tracks(Box<tracks_page::TracksPage>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    Topic(Box<topic_page::TopicPage>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    QuestionPractice(Box<question_bank::QuestionBankPage>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    QuestionNotebook(Box<question_bank::NotebookPage>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    EssayList(Box<essays_page::EssayList>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    Essay(Box<essays_page::EssayPage>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    Agents(Box<agents_page::AgentsPage>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    Conversations(Box<conversation_page::ConversationsPage>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    Conversation(Box<conversation_page::ConversationPage>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    Speaking(Box<speaking_page::SpeakingPage>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    SpeakingRecording(Box<speaking_page::RecordingPage>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    Readiness(Box<readiness::Readiness>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    PersonalGraph(Box<personal_graph::PersonalGraph>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    ConnectionsGraph(Box<connections_page::ConnectionsGraph>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    Library(Box<library::LibraryView>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    LibraryGeneration(Box<library_generation::GenerationView>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    AgentMemory(Box<agent_memory::MemoryPage>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    McpConnections(Box<mcp_connections::ConnectionsPage>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    GeneratedDiagram(Box<generated_diagram::GeneratedDiagram>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    GeneratedFlashcard(Box<generated_flashcard::GeneratedFlashcard>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    GeneratedLesson(Box<generated_lesson::GeneratedLesson>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    StudyPlan(Box<study_plan::StudyPlan>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    StudyCalendar(Box<study_plan::StudyCalendar>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    PlannedReviews(Box<study_plan::PlannedReviews>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    CatalogAdmin(catalog_admin::Index),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    ContentStudio(authoring::Studio),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    AuthorCurriculum(authoring::CurriculumForm),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    AuthorLesson(authoring::LessonForm),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    PreviewLesson(authoring::LessonPreview),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    EditorialQueue(editorial::ReviewQueue),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    ReviewEdition(editorial::Review),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    CatalogListing(editorial::Listing),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    QuestionBank(question_studio::Bank),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    QuestionForm(Box<question_studio::QuestionForm>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    QuestionDetail(Box<question_studio::QuestionDetail>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    QuestionReviewQueue(question_studio::ReviewQueue),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    BlueprintStudio(Box<blueprint_studio::Screen>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    PracticalBlueprintStudio(Box<practical_blueprint_studio::Screen>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    ScenarioStudio(Box<scenario_studio::Screen>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    GeneratedLaboratory(Box<generated_laboratory::Screen>),
    LabList {
        edition: String,
        title: String,
        labs: Vec<LabOption>,
        #[serde(default)]
        kubernetes: Vec<LabPolicyLink>,
        attempts: Vec<Link>,
    },
    LabAttempt(Box<LabStatus>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    LabPolicy(Box<LabPolicyForm>),
    PracticeList(assessment::PracticeList),
    PracticeAttempt(Box<assessment::PracticeAttempt>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    ReviewHistory(Vec<ReviewRecord>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    CreateCard {
        edition: String,
        title: String,
        id: String,
        csrf: String,
        question: String,
        answer: String,
        /// The highlight the card is made from, linked when it is saved.
        highlight: Option<String>,
    },
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    Highlights(highlights_page::HighlightLibrary),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    Today(Box<today_page::TodayPage>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    KnowledgeMap(Box<knowledge_map_page::KnowledgeMapPage>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    Explanation(Box<explanation_page::ExplanationPage>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    Session(Box<session_page::SessionPage>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    Notebook(Box<notebook_page::NotebookIndex>),
    NoteEditor(Box<notebook_page::NoteEditor>),
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    CreateVisualCard {
        edition: String,
        title: String,
        id: String,
        csrf: String,
        draft: Option<Box<visual_recall::VisualCardDraft>>,
        notice: Option<visual_recall::VisualCardNotice>,
    },
    #[cfg(feature = "ssr")]
    #[serde(skip)]
    ReviewQueue {
        card: Option<Recall>,
        due_count: i64,
        #[serde(default)]
        new_count: i64,
        #[serde(default)]
        review_count: i64,
        next_due: Option<String>,
        reveal: bool,
        #[serde(default)]
        decks: Vec<review_page::Deck>,
        #[serde(default)]
        deck: Option<String>,
        #[serde(default)]
        techniques: review_page::Techniques,
    },
    Diagram {
        /// The lesson the drawing belongs to; empty for a notebook drawing.
        edition: String,
        /// The lesson's title, or the notebook drawing's own title.
        title: String,
        provider: String,
        editor: String,
        csrf: String,
        revision: i32,
        document: String,
        conflict: bool,
        /// A notebook drawing's id (ADR 0028): it has no lesson and its
        /// title is edited with the drawing.
        #[serde(default)]
        drawing: Option<String>,
    },
    Program {
        title: String,
        lessons: Vec<Link>,
    },
    Note {
        edition: String,
        #[serde(default)]
        note_id: Option<String>,
        title: String,
        revision: i32,
        body: String,
        csrf: String,
        draft_key: String,
        conflict: Option<String>,
        history: Vec<(i32, String)>,
    },
    Lesson {
        edition: String,
        program: Link,
        title: String,
        body: String,
        sources: Vec<String>,
        revision: i32,
        #[serde(default)]
        study: Option<lesson_page::StudyTime>,
        #[serde(default)]
        highlights: Option<String>,
        #[serde(default)]
        context: Box<lesson_page::LessonContext>,
    },
}

#[component]
fn Home(locale: Locale, page: Page) -> impl IntoView {
    let (expanded, set_expanded) = signal(false);
    let listing = format!("/{}", locale.code());
    let layout = shell::layout_of(&page);
    let section = shell::section_of(&page);
    let language_path = match &page {
        Page::LabAttempt(lab) => format!("/labs/{}", lab.id),
        #[cfg(feature = "ssr")]
        Page::ExamIndex(_) => "/exams".to_owned(),
        #[cfg(feature = "ssr")]
        Page::ExamSession(session) => match &session.question {
            Some(question) => format!("/exams/{}?question={}", session.id, question.ordinal),
            None => format!("/exams/{}", session.id),
        },
        Page::PracticalExam(exam) => format!("/exams/practical/{}", exam.id),
        #[cfg(feature = "ssr")]
        Page::ExamAccess { attempt, .. } => attempt
            .as_ref()
            .map_or_else(|| "/exams".to_owned(), |id| format!("/exams/{id}")),
        #[cfg(feature = "ssr")]
        Page::MistakeIndex(_) => "/mistakes".to_owned(),
        #[cfg(feature = "ssr")]
        Page::Highlights(_) => "/highlights".to_owned(),
        #[cfg(feature = "ssr")]
        Page::MistakeDetail(detail) => format!("/mistakes/{}", detail.id),
        #[cfg(feature = "ssr")]
        Page::MistakeCard(draft) => format!("/mistakes/{}/cards/new", draft.entry_id),
        #[cfg(feature = "ssr")]
        Page::LearnerDashboard(dashboard) => format!("/dashboard{}", dashboard.query),
        #[cfg(feature = "ssr")]
        Page::Tracks(_) => "/tracks".to_owned(),
        #[cfg(feature = "ssr")]
        Page::Topic(page) => format!("/topics/{}", page.track.id),
        #[cfg(feature = "ssr")]
        Page::QuestionPractice(page) => page.program.as_ref().map_or_else(
            || "/questions".to_owned(),
            |program| {
                format!(
                    "/questions?program={program}:{}",
                    page.version.clone().unwrap_or_default()
                )
            },
        ),
        #[cfg(feature = "ssr")]
        Page::QuestionNotebook(page) => format!("/questions/{}", page.notebook),
        #[cfg(feature = "ssr")]
        Page::EssayList(_) => "/essays".to_owned(),
        #[cfg(feature = "ssr")]
        Page::Essay(page) => format!("/essays/{}", page.prompt),
        #[cfg(feature = "ssr")]
        Page::Agents(_) => "/agents".to_owned(),
        #[cfg(feature = "ssr")]
        Page::Conversations(_) => "/conversation".to_owned(),
        #[cfg(feature = "ssr")]
        Page::Conversation(page) => format!("/conversation/{}", page.session),
        #[cfg(feature = "ssr")]
        Page::Speaking(_) => "/speaking".to_owned(),
        #[cfg(feature = "ssr")]
        Page::SpeakingRecording(page) => format!("/speaking/{}", page.recording),
        #[cfg(feature = "ssr")]
        Page::Readiness(readiness) => format!("/readiness{}", readiness.query),
        #[cfg(feature = "ssr")]
        Page::Library(_) => "/library".to_owned(),
        #[cfg(feature = "ssr")]
        Page::PersonalGraph(graph) => graph.focus.as_ref().map_or_else(
            || "/knowledge-map".to_owned(),
            |note| format!("/knowledge-map/{}", note.id),
        ),
        #[cfg(feature = "ssr")]
        Page::ConnectionsGraph(_) => "/notebook/graph".to_owned(),
        #[cfg(feature = "ssr")]
        Page::LibraryGeneration(_) => "/library".to_owned(),
        #[cfg(feature = "ssr")]
        Page::AgentMemory(page) => page.suffix(),
        #[cfg(feature = "ssr")]
        Page::McpConnections(_) => "/connections/mcp".to_owned(),
        #[cfg(feature = "ssr")]
        Page::GeneratedDiagram(draft) => format!(
            "/library/evidence/{}/generations/{}/diagrams/{}",
            draft.evidence_id, draft.receipt_id, draft.ordinal
        ),
        #[cfg(feature = "ssr")]
        Page::GeneratedFlashcard(draft) => format!(
            "/library/evidence/{}/generations/{}/cards/{}",
            draft.evidence_id, draft.receipt_id, draft.ordinal
        ),
        #[cfg(feature = "ssr")]
        Page::GeneratedLesson(draft) => format!(
            "/library/evidence/{}/generations/{}/lesson-drafts/{}",
            draft.evidence_id, draft.receipt_id, draft.ordinal
        ),
        #[cfg(feature = "ssr")]
        Page::StudyPlan(_) => "/study-plan".to_owned(),
        #[cfg(feature = "ssr")]
        Page::StudyCalendar(_) => "/study-plan/calendar".to_owned(),
        #[cfg(feature = "ssr")]
        Page::PlannedReviews(reviews) => {
            format!("/study-plan/{}/reviews", reviews.plan_id)
        }
        #[cfg(feature = "ssr")]
        Page::CatalogAdmin(_) => "/admin/programs".to_owned(),
        #[cfg(feature = "ssr")]
        Page::ContentStudio(studio) => format!("/admin/programs/{}", studio.program.public_id),
        #[cfg(feature = "ssr")]
        Page::AuthorCurriculum(form) => {
            format!("/admin/programs/{}/curricula/new", form.program.public_id)
        }
        #[cfg(feature = "ssr")]
        Page::AuthorLesson(form) => format!(
            "/admin/programs/{}/lessons/new{}",
            form.program.public_id, form.language_query
        ),
        #[cfg(feature = "ssr")]
        Page::PreviewLesson(preview) => format!(
            "/admin/programs/{}/lessons/{}",
            preview.program.public_id, preview.lesson.edition_id
        ),
        #[cfg(feature = "ssr")]
        Page::EditorialQueue(_) => "/review".to_owned(),
        #[cfg(feature = "ssr")]
        Page::ReviewEdition(review) => format!(
            "/review/programs/{}/lessons/{}",
            review.item.program_id, review.item.edition_id
        ),
        #[cfg(feature = "ssr")]
        Page::CatalogListing(listing) => format!("/admin/programs/{}/listing", listing.program_id),
        #[cfg(feature = "ssr")]
        Page::QuestionBank(bank) => format!("/admin/programs/{}/questions", bank.program.public_id),
        #[cfg(feature = "ssr")]
        Page::BlueprintStudio(screen) => screen.path(),
        #[cfg(feature = "ssr")]
        Page::PracticalBlueprintStudio(screen) => screen.path(),
        #[cfg(feature = "ssr")]
        Page::ScenarioStudio(screen) => screen.path(),
        #[cfg(feature = "ssr")]
        Page::GeneratedLaboratory(screen) => screen.path(),
        #[cfg(feature = "ssr")]
        Page::QuestionForm(form) => format!(
            "/admin/programs/{}/questions/new{}",
            form.program.public_id, form.language_query
        ),
        #[cfg(feature = "ssr")]
        Page::QuestionDetail(detail) => {
            let base = if detail.review.is_some() {
                "review"
            } else {
                "admin"
            };
            format!(
                "/{base}/programs/{}/questions/{}",
                detail.program_uuid, detail.question.item_uuid
            )
        }
        #[cfg(feature = "ssr")]
        Page::QuestionReviewQueue(_) => "/review/questions".to_owned(),
        #[cfg(feature = "ssr")]
        Page::CreateVisualCard { edition, .. } => {
            format!("/lessons/{edition}/cards/visual/new")
        }
        _ => String::new(),
    };
    let main = match page {
        Page::LabList {edition,title,labs,kubernetes,attempts} => view! {
            <a href=format!("/{}/lessons/{edition}",locale.code())>{title}</a><h1>{locale.text("Laboratories","Laboratórios")}</h1>
            {(labs.is_empty() && kubernetes.is_empty()).then(||view!{<p>{locale.text("No approved laboratories for this lesson.","Esta aula ainda não tem laboratórios aprovados.")}</p>})}
            {labs.into_iter().map(|l|{let anchor=format!("lab-{}",l.scenario); view!{<section id=anchor><h2>{l.title}</h2><p>{l.instructions}</p><form method="post">
                <input type="hidden" name="scenario" value=l.scenario/><input type="hidden" name="request" value=l.request/>
                <input type="hidden" name="csrf" value=l.csrf/><button>{locale.text("Launch laboratory","Iniciar laboratório")}</button></form></section>}}).collect_view()}
            {(!kubernetes.is_empty()).then(|| view! {
                <div class="lab-policy-list">
                    <h2>{locale.text("Kubernetes policy labs", "Laboratórios de políticas Kubernetes")}</h2>
                    <ul>{kubernetes.into_iter().map(|lab| view! {
                        <li><a href=format!("/{}/lessons/{edition}/labs/kubernetes/{}", locale.code(), lab.scenario)>
                            <span>{lab.title}</span><span aria-hidden="true">"↗"</span>
                        </a></li>
                    }).collect_view()}</ul>
                </div>
            })}
            <h2>{locale.text("Recent attempts","Tentativas recentes")}</h2><ul>{attempts.into_iter().map(|a|view!{
                <li><a href=format!("/{}/labs/{}",locale.code(),a.id)>{a.title}</a></li>}).collect_view()}</ul>
        }.into_any(),
        Page::LabAttempt(lab) => view! { <lab::Attempt locale lab=*lab/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::LabPolicy(form) => view! { <lab_policy::Screen locale form=*form/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::ExamIndex(index) => view! { <examination::ExamIndexScreen locale index/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::ExamSession(session) => view! { <examination::ExamSessionScreen locale session=*session/> }.into_any(),
        Page::PracticalExam(exam) => view! {
            <practical_examination::PracticalExamScreen locale exam=*exam/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::ExamAccess { reason, attempt } => view! { <examination::ExamAccessScreen locale reason attempt/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::MistakeIndex(index) => view! { <error_notebook::MistakeIndexScreen locale index/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::MistakeDetail(detail) => view! { <error_notebook::MistakeDetailScreen locale detail=*detail/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::MistakeCard(draft) => view! { <error_notebook::MistakeCardScreen locale draft/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::LearnerDashboard(dashboard) => view! {
            <learner_dashboard::DashboardScreen locale dashboard=*dashboard/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::Tracks(page) => tracks_page::tracks_screen(locale, *page),
        #[cfg(feature = "ssr")]
        Page::Topic(page) => topic_page::screen(locale, *page),
        #[cfg(feature = "ssr")]
        Page::QuestionPractice(page) => question_bank::question_bank_screen(locale, *page),
        #[cfg(feature = "ssr")]
        Page::QuestionNotebook(page) => question_bank::notebook_screen(locale, *page),
        #[cfg(feature = "ssr")]
        Page::EssayList(page) => essays_page::essay_list_screen(locale, *page),
        #[cfg(feature = "ssr")]
        Page::Essay(page) => essays_page::essay_screen(locale, *page),
        #[cfg(feature = "ssr")]
        Page::Agents(page) => agents_page::agents_screen(locale, *page),
        #[cfg(feature = "ssr")]
        Page::Conversations(page) => conversation_page::conversations_screen(locale, *page),
        #[cfg(feature = "ssr")]
        Page::Conversation(page) => conversation_page::conversation_screen(locale, *page),
        #[cfg(feature = "ssr")]
        Page::Speaking(page) => speaking_page::speaking_screen(locale, *page),
        #[cfg(feature = "ssr")]
        Page::SpeakingRecording(page) => speaking_page::recording_screen(locale, *page),
        #[cfg(feature = "ssr")]
        Page::Readiness(readiness) => view! {
            <readiness::ReadinessScreen locale readiness=*readiness/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::PersonalGraph(graph) => view! {
            <personal_graph::GraphScreen locale graph=*graph/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::ConnectionsGraph(graph) => view! {
            <connections_page::ConnectionsScreen locale graph=*graph/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::Library(library) => view! {
            <library::LibraryScreen locale library=*library/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::LibraryGeneration(generation) => view! {
            <library_generation::LibraryGenerationScreen locale generation=*generation/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::McpConnections(page) => view! {
            <mcp_connections::ConnectionsScreen locale page=*page/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::AgentMemory(page) => view! {
            <agent_memory::AgentMemoryScreen locale page=*page/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::GeneratedDiagram(draft) => view! {
            <generated_diagram::GeneratedDiagramScreen locale draft=*draft/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::GeneratedFlashcard(draft) => view! {
            <generated_flashcard::GeneratedFlashcardScreen locale draft=*draft/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::GeneratedLesson(draft) => view! {
            <generated_lesson::GeneratedLessonScreen locale draft=*draft/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::StudyPlan(plan) => view! {
            <study_plan::StudyPlanScreen locale plan=*plan/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::StudyCalendar(calendar) => view! {
            <study_plan::StudyCalendarScreen locale calendar=*calendar/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::PlannedReviews(reviews) => view! {
            <study_plan::PlannedReviewsScreen locale reviews=*reviews/>
        }.into_any(),
        Page::PracticeList(practice) => view! { <assessment::List locale practice/> }.into_any(),
        Page::PracticeAttempt(practice) => view! { <assessment::Attempt locale practice=*practice/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::CatalogAdmin(index) => view! { <catalog_admin::Programs locale index/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::ContentStudio(studio) => view! { <authoring::StudioScreen locale studio/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::AuthorCurriculum(form) => view! { <authoring::CurriculumScreen locale form/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::AuthorLesson(form) => view! { <authoring::LessonScreen locale form/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::PreviewLesson(preview) => view! { <authoring::PreviewScreen locale preview/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::EditorialQueue(queue) => view! { <editorial::ReviewQueueScreen locale queue/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::ReviewEdition(review) => view! { <editorial::ReviewScreen locale review/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::CatalogListing(listing) => view! { <editorial::ListingScreen locale listing/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::QuestionBank(bank) => view! { <question_studio::BankScreen locale bank/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::QuestionForm(form) => view! { <question_studio::QuestionFormScreen locale form=*form/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::QuestionDetail(detail) => view! { <question_studio::QuestionDetailScreen locale detail=*detail/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::QuestionReviewQueue(queue) => view! { <question_studio::QuestionReviewQueueScreen locale queue/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::BlueprintStudio(screen) => view! { <blueprint_studio::BlueprintStudioScreen locale screen=*screen/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::PracticalBlueprintStudio(screen) => view! {
            <practical_blueprint_studio::PracticalBlueprintStudioScreen locale screen=*screen/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::ScenarioStudio(screen) => view! {
            <scenario_studio::ScenarioStudioScreen locale screen=*screen/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::GeneratedLaboratory(screen) => view! {
            <generated_laboratory::GeneratedLaboratoryScreen locale screen=*screen/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::Highlights(library) => view! {
            <highlights_page::HighlightLibraryScreen locale library/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::Today(page) => today_page::today_screen(locale, *page),
        #[cfg(feature = "ssr")]
        Page::KnowledgeMap(page) => knowledge_map_page::knowledge_map_screen(locale, *page),
        #[cfg(feature = "ssr")]
        Page::Explanation(page) => explanation_page::explanation_screen(locale, *page),
        #[cfg(feature = "ssr")]
        Page::Session(page) => session_page::session_screen(locale, *page),
        #[cfg(feature = "ssr")]
        Page::Notebook(index) => view! { <notebook_page::NotebookScreen locale index=*index/> }.into_any(),
        Page::NoteEditor(editor) => view! { <notebook_page::NoteEditorScreen locale editor=*editor/> }.into_any(),
        #[cfg(feature = "ssr")]
        Page::CreateCard {edition,title,id,csrf,question,answer,highlight} => view! {
            <a href=format!("/{}/lessons/{edition}",locale.code())>{title}</a>
            <h1>{locale.text("Create flashcard","Criar cartão")}</h1>
            <form method="post"><input type="hidden" name="id" value=id/><input type="hidden" name="csrf" value=csrf/>
            {highlight.map(|highlight| view! { <input type="hidden" name="highlight" value=highlight/> })}
            <label for="question">{locale.text("Question","Pergunta")}</label><textarea id="question" name="question" required maxlength=8000>{textarea_text(&question)}</textarea>
            <label for="answer">{locale.text("Answer","Resposta")}</label><textarea id="answer" name="answer" required maxlength=32000>{textarea_text(&answer)}</textarea>
            <label class="card-kind"><input type="checkbox" name="kind" value="command"/>
                {locale.text("The answer is a command to type during review","A resposta é um comando para digitar na revisão")}</label>
            <label for="target">{locale.text("Desired retention (%)","Retenção desejada (%)")}</label>
            <input type="number" id="target" name="target" min="70" max="99" value="90" required/>
            <button>{locale.text("Create flashcard","Criar cartão")}</button></form>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::CreateVisualCard { edition, title, id, csrf, draft, notice } => view! {
            <visual_recall::CreateVisualCardScreen locale edition title id csrf draft notice/>
        }.into_any(),
        #[cfg(feature = "ssr")]
        Page::ReviewHistory(records) => view!{
            <a href=format!("/{}/reviews",locale.code())>{locale.text("Daily reviews","Revisões diárias")}</a>
            <h1>{locale.text("Review history","Histórico de revisões")}</h1>
            {if records.is_empty() {
                view!{<p>{locale.text("No reviews recorded.","Nenhuma revisão registrada.")}</p>}.into_any()
            } else {
                view!{<div class="table-scroll"><table><caption>{locale.text("Latest 50 reviews · UTC","Últimas 50 revisões · UTC")}</caption>
                <thead><tr>{[locale.text("Reviewed","Revisado em"),locale.text("Question","Pergunta"),locale.text("Self-rating","Autoavaliação"),locale.text("Estimated recall before review","Recordação estimada antes da revisão"),locale.text("Days until next review","Dias até a próxima revisão"),locale.text("Due","Agendado para")].into_iter().map(|h|view!{<th scope="col">{h}</th>}).collect_view()}</tr></thead>
                <tbody>{records.into_iter().map(|r|view!{<tr><td>{r.reviewed}</td><td><div class="review-question-cell">
                    <span>{r.question}</span>{r.mistake_entry.map(|id|view!{
                        <a class="mistake-origin-link" href=format!("/{}/mistakes/{id}",locale.code())>
                            {locale.text("View original mistake","Ver erro de origem")}
                        </a>})}</div></td>
                    <td>{match r.rating {1=>locale.text("Again","Errei"),2=>locale.text("Hard","Difícil"),3=>locale.text("Good","Bom"),_=>locale.text("Easy","Fácil")}}</td>
                    <td>{r.predicted.map(|p|format!("{:.0}%",p*100.)).unwrap_or_else(||locale.text("First review","Primeira revisão").to_owned())}</td>
                    <td>{r.interval}</td><td>{r.due}</td></tr>}).collect_view()}</tbody></table></div>}.into_any()
            }}
        }.into_any(),
        #[cfg(feature = "ssr")]
        #[cfg(feature = "ssr")]
        Page::ReviewQueue {card,due_count,new_count,review_count,next_due,reveal,decks,deck,techniques} =>
            review_page::review_screen(locale, review_page::Session { card, due_count, new_count, review_count, next_due, reveal, decks, deck, techniques }),
        Page::Catalog { programs, can_manage, can_review } => view! {
            <h1>{locale.text("Learning programs", "Programas de estudo")}</h1>
            <section>
                <h2>{locale.text("Catalog", "Catálogo")}</h2>
                <button aria-expanded=move || expanded.get().to_string() aria-controls="program-details"
                    on:click=move |_| set_expanded.update(|value| *value = !*value)>
                    {locale.text("Explore programs", "Explorar programas")}
                </button>
                <div id="program-details" hidden=move || !expanded.get()>
                    {if programs.is_empty() {
                        view! { <p>{locale.text("No programs listed yet.", "Nenhum programa disponível.")}</p> }.into_any()
                    } else {
                        view! { <ul>{programs.into_iter().map(|p| view! {
                            <li><a href=format!("/{}/programs/{}", locale.code(), p.id)>{p.title}</a></li>
                        }).collect_view()}</ul> }.into_any()
                    }}
                </div>
            </section><a href=format!("/{}/reviews",locale.code())>{locale.text("Daily reviews","Revisões diárias")}</a>
            <p><a href=format!("/{}/exams", locale.code())>{locale.text("Timed practice", "Simulados")}</a></p>
            <p><a href=format!("/{}/mistakes", locale.code())>{locale.text("Error notebook", "Caderno de erros")}</a></p>
            <p><a href=format!("/{}/highlights", locale.code())>{locale.text("My highlights", "Minhas marcações")}</a></p>
            <p><a href=format!("/{}/dashboard", locale.code())>{locale.text("Performance", "Desempenho")}</a></p>
            <p><a href=format!("/{}/study-plan", locale.code())>{locale.text("Study plan", "Plano de estudos")}</a></p>
            <p><a href=format!("/{}/library", locale.code())>{locale.text("Knowledge library", "Biblioteca de conhecimento")}</a></p>
            <p><a href=format!("/{}/knowledge-map", locale.code())>{locale.text("Knowledge map", "Mapa de conhecimento")}</a></p>
            {can_manage.then(|| view! {
                <p><a href=format!("/{}/admin/programs", locale.code())>
                    {locale.text("Manage programs", "Gerenciar programas")}
                </a></p>
            })}
            {can_review.then(|| view! {
                <p><a href=format!("/{}/review", locale.code())>
                    {locale.text("Editorial review", "Revisão editorial")}
                </a></p>
            })}
        }.into_any(),
        Page::Program { title, lessons } => view! {
            <a href=listing>{locale.text("All programs","Todos os programas")}</a>
            <h1>{title}</h1>
            <section><h2>{locale.text("Lessons","Aulas")}</h2>
            {if lessons.is_empty() {
                view! { <p>{locale.text("No published lessons in this language yet.","Ainda não há aulas publicadas neste idioma.")}</p> }.into_any()
            } else {
                view! { <ul>{lessons.into_iter().map(|lesson| view! {
                    <li><a href=format!("/{}/lessons/{}",locale.code(),lesson.id)>{lesson.title}</a></li>
                }).collect_view()}</ul> }.into_any()
            }}
            </section>
        }.into_any(),
        Page::Diagram {edition,title,provider,editor,csrf,revision,document,conflict,drawing} => {
            let code = locale.code();
            let (back, back_label, action) = match &drawing {
                Some(id) => (
                    format!("/{code}/notebook"),
                    locale.text("Notebook","Caderno").to_owned(),
                    format!("/{code}/notebook/drawings/{id}"),
                ),
                None => (
                    format!("/{code}/lessons/{edition}"),
                    title.clone(),
                    format!("/{code}/lessons/{edition}/diagrams/{provider}"),
                ),
            };
            let heading = match (drawing.is_some(), provider.as_str()) {
                (false, "drawio") => "Draw.io",
                (false, "bpmn") => locale.text("BPMN process","Processo BPMN"),
                (false, _) => "Excalidraw",
                (true, "drawio") => locale.text("Diagram · Draw.io","Diagrama · Draw.io"),
                (true, "bpmn") => locale.text("Process · BPMN","Processo · BPMN"),
                (true, _) => locale.text("Sketch · Excalidraw","Esboço · Excalidraw"),
            };
            let named = drawing.is_some().then(|| view! {
                <input type="hidden" name="provider" value=provider.clone()/>
                <label class="visually-hidden" for="drawing-title">{locale.text("Title","Título")}</label>
                <input type="text" id="drawing-title" name="title" maxlength="160" value=title.clone()
                    placeholder=locale.text("Untitled drawing","Desenho sem título")/>
            });
            let extension = match provider.as_str() {
                "drawio" => ".drawio",
                "bpmn" => ".bpmn",
                _ => ".excalidraw",
            };
            // The workspace: a bar with the title, save, download and full
            // screen, and the editor filling the rest of the window. The bridge
            // script enables saving and full screen once the editor loads.
            view! {
                <div class="drawing-page">
                    <header class="drawing-head">
                        <a class="drawing-back" href=back>{back_label}</a>
                        <h1>{heading}</h1>
                    </header>
                    {conflict.then(||view! {<p class="drawing-conflict" role="alert">{locale.text("Another revision was saved. Your drawing is open. Save again to make it the next revision.","Outra revisão foi salva. Seu desenho está aberto. Salve novamente para torná-lo a próxima revisão.")}</p>})}
                    <section id="drawing-workspace" class="drawing-workspace" data-expanded="false"
                        aria-label=locale.text("Drawing workspace","Área de desenho")>
                        <div class="drawing-bar">
                            <span class="drawing-kind" aria-hidden="true">{heading}</span>
                            <form id="diagram-form" class="drawing-form" method="post" action=action.clone()>
                                <input type="hidden" name="csrf" value=csrf/>
                                <input type="hidden" name="revision" value=revision/>
                                {named}
                                <textarea hidden name="document">{textarea_text(&serde_json::to_string(&document).expect("serializable document text"))}</textarea>
                            </form>
                            <div class="drawing-actions">
                                <button id="serialize-diagram" class="button primary" type="button" disabled>{locale.text("Save drawing","Salvar desenho")}</button>
                                {(revision>0).then(||view! {
                                    <a class="button drawing-download" download href=format!("{action}/native")
                                        title=locale.text("Download saved document","Baixar documento salvo")>
                                        {locale.text("Download","Baixar")}<small>{extension}</small></a>
                                })}
                                <button id="drawing-expand" class="button drawing-expand" type="button" hidden aria-pressed="false"
                                    data-enter=locale.text("Full screen","Tela cheia") data-exit=locale.text("Exit full screen","Sair da tela cheia")
                                    title=locale.text("Full screen (Esc exits)","Tela cheia (Esc para sair)")>
                                    <svg viewBox="0 0 24 24" aria-hidden="true"><path class="icon-enter" d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/><path class="icon-exit" d="M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5"/></svg>
                                    <span>{locale.text("Full screen","Tela cheia")}</span>
                                </button>
                            </div>
                        </div>
                        <iframe id="diagram-editor" referrerpolicy="origin" title=locale.text("Diagram editor","Editor de diagramas") sandbox="allow-scripts allow-same-origin allow-downloads" data-provider=provider data-editor=editor></iframe>
                    </section>
                </div>
            }.into_any()
        }
        Page::Note {edition,note_id,title,revision,body,csrf,draft_key,conflict,history} => view! {
            <a href=format!("/{}/lessons/{edition}",locale.code())>{title}</a>
            <h1>{locale.text("Personal note","Nota pessoal")}</h1>
            {note_id.map(|id| view! {
                <p><a href=format!("/{}/knowledge-map/{id}",locale.code())>
                    {locale.text("Knowledge map", "Mapa de conhecimento")}
                </a></p>
            })}
            {conflict.map(|saved| view! {
                <aside role="alert"><h2>{locale.text("Another edit was saved","Outra edição foi salva")}</h2>
                    <p>{locale.text("Compare the saved text below with your draft before saving again.","Compare o texto salvo abaixo com seu rascunho antes de salvar novamente.")}</p><pre>{saved}</pre>
                </aside>
            })}
            <note::Editor locale revision body csrf draft_key history/>
        }.into_any(),
        Page::Lesson {edition,program,title,body,sources,revision,study,highlights,context} => view! {
            <lesson_page::LessonScreen locale edition program title body sources revision study highlights context=*context/>
        }.into_any(),
    };
    let class = match layout {
        shell::Layout::Full => "app",
        shell::Layout::Focus => "app app-focus",
    };
    view! {
        <div class=class>
            {shell::top_bar(locale, section, layout, &language_path)}
            <main id="main" tabindex="-1">{main}</main>
        </div>
    }
}

#[cfg(feature = "ssr")]
pub fn render(locale: Locale, page: Page) -> String {
    view! { <Home locale page/> }.to_html()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    #[test]
    fn lesson_preserves_fenced_example_indentation_and_escapes_content() {
        let page = Page::Lesson {
            edition: "fixture".into(),
            program: Link { id: "program".into(), title: "Program".into() },
            title: "Study the configuration".into(),
            body: "Read the example.\n\n```yaml\nmetadata:\n  name: <fixture>&\n\n  label: test\n```\n\nCheck the result.".into(),
            sources: vec![],
            revision: 1,
            study: None,
            highlights: None,
            context: Box::default(),
        };
        let html = render(Locale::English, page);
        assert!(html.contains("<p>Read the example."));
        assert_eq!(
            lesson_code::code_text(&html).as_deref(),
            Some("metadata:\n  name: &lt;fixture&gt;&amp;\n\n  label: test")
        );
        assert!(html.contains("<span class=\"tok-k\">metadata</span>"));
        assert!(html.contains("<p>Check the result."));
        assert!(!html.contains("<fixture>"));
    }

    #[test]
    fn diagram_form_encodes_native_document_as_text() {
        let document = "<mxGraphModel>&lt;diagram&gt;</mxGraphModel></textarea><fixture>";
        let page = Page::Diagram {
            edition: "lesson".into(),
            title: "Diagram".into(),
            provider: "drawio".into(),
            editor: "https://example.invalid".into(),
            csrf: "csrf".into(),
            revision: 1,
            document: document.into(),
            conflict: false,
            drawing: None,
        };
        let html = render(Locale::English, page);
        assert!(html.contains("action=\"/en-US/lessons/lesson/diagrams/drawio\""));
        assert!(html.contains("href=\"/en-US/lessons/lesson/diagrams/drawio/native\""));
        assert!(html.contains("Download<small>.drawio</small>"));
        assert!(!html.contains("name=\"title\""));
        // The workspace: the editor and its bar expand together; the full
        // screen button waits for the bridge script.
        assert!(html.contains("id=\"drawing-workspace\""));
        assert!(html.contains("data-expanded=\"false\""));
        assert!(html.contains("id=\"drawing-expand\""));
        assert!(html.contains("hidden aria-pressed=\"false\" data-enter=\"Full screen\" data-exit=\"Exit full screen\""));
        assert!(html.contains(concat!(
            "&lt;mxGraphModel&gt;&amp;lt;diagram&amp;gt;&lt;/mxGraphModel&gt;",
            "&lt;/textarea&gt;&lt;fixture&gt;"
        )));
        assert!(!html.contains("</textarea><fixture>"));
        assert_eq!(textarea_text("\nA&B"), "\n\nA&amp;B");
    }

    #[test]
    fn a_notebook_drawing_posts_its_title_and_provider_to_the_notebook() {
        let page = Page::Diagram {
            edition: String::new(),
            title: "Fluxo <checkout>".into(),
            provider: "excalidraw".into(),
            editor: "https://example.invalid".into(),
            csrf: "csrf".into(),
            revision: 0,
            document: "{}".into(),
            conflict: false,
            drawing: Some("d1".into()),
        };
        let html = render(Locale::Portuguese, page);
        let back_link = html
            .split("<a ")
            .filter_map(|tag| tag.split_once("</a>"))
            .any(|(anchor, _)| {
                anchor.contains("href=\"/pt-BR/notebook\"") && anchor.ends_with(">Caderno")
            });
        assert!(
            back_link,
            "expected a Caderno link to the notebook in {html}"
        );
        assert!(html.contains("<h1>Esboço · Excalidraw</h1>"));
        assert!(html.contains("action=\"/pt-BR/notebook/drawings/d1\""));
        assert!(html.contains("name=\"provider\" value=\"excalidraw\""));
        assert!(html.contains("name=\"title\" maxlength=\"160\" value=\"Fluxo &lt;checkout&gt;\""));
        assert!(
            !html.contains("/native"),
            "nothing is saved to download yet"
        );
    }

    /// Tachys writes textarea children verbatim in SSR, so text that reaches a
    /// textarea without `textarea_text` could close it and add markup to the
    /// page. Every textarea with initial text in this crate must escape it,
    /// inline or in a `let` binding of the same name.
    #[test]
    fn every_textarea_escapes_its_initial_text() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut raw = Vec::new();
        for entry in std::fs::read_dir(&dir).expect("the source folder is readable") {
            let path = entry.expect("a source entry").path();
            if path.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).expect("a readable source file");
            // Test modules spell out textarea markup on purpose.
            let mut rest = ["\n#[cfg(all(test", "\n#[cfg(test)]"]
                .iter()
                .filter_map(|marker| source.find(marker))
                .min()
                .map_or(source.as_str(), |end| &source[..end]);
            while let Some(close) = rest.find("</textarea>") {
                let element = &rest[rest[..close].rfind("<textarea").unwrap_or(0)..close];
                // The children follow the last `>` of the opening tag.
                let children = element.rsplit('>').next().unwrap_or_default().trim();
                // A variable may hold text escaped earlier in the same file.
                let escaped_earlier = children
                    .strip_prefix('{')
                    .and_then(|child| child.strip_suffix('}'))
                    .is_some_and(|name| {
                        source.lines().any(|line| {
                            line.trim_start().starts_with(&format!("let {name} = "))
                                && line.contains("textarea_text(")
                        })
                    });
                if !children.is_empty() && !children.contains("textarea_text(") && !escaped_earlier
                {
                    raw.push(format!("{}: {children}", path.display()));
                }
                rest = &rest[close + "</textarea>".len()..];
            }
        }
        assert!(raw.is_empty(), "textareas with unescaped text: {raw:#?}");
    }

    #[test]
    fn library_is_server_rendered_and_escapes_private_source_text() {
        let html = render(
            Locale::English,
            Page::Library(Box::new(library::LibraryView {
                csrf: "csrf-token".into(),
                request_id: "request-uuid".into(),
                question: "<script>question</script>".into(),
                result: Some(library::LibraryResult {
                    evidence_id: "evidence-uuid".into(),
                    source_preview: false,
                    can_generate: true,
                    passages: vec![library::LibraryPassage {
                        citation: "S1".into(),
                        title: "Private note".into(),
                        text: "first line\n<script>private</script>".into(),
                        is_note: true,
                        href: Some("/en-US/lessons/edition-uuid".into()),
                    }],
                }),
                invalid_question: true,
            })),
        );

        assert!(html.contains("name=\"request_id\" value=\"request-uuid\""));
        assert!(html.contains("aria-invalid=\"true\""));
        assert!(html.contains("Review saved sources"));
        assert!(html.contains("href=\"/en-US/library/evidence/evidence-uuid\""));
        assert!(html.contains("href=\"/en-US/library/evidence/evidence-uuid/generate\""));
        assert!(html.contains("&lt;script&gt;private&lt;/script&gt;"));
        assert!(!html.contains("<script>private</script>"));
        assert!(html.contains("href=\"/pt-BR/library\""));
    }

    #[test]
    fn library_empty_result_explains_abstention() {
        let html = render(
            Locale::Portuguese,
            Page::Library(Box::new(library::LibraryView {
                csrf: "csrf-token".into(),
                request_id: "request-uuid".into(),
                question: "Pergunta".into(),
                result: Some(library::LibraryResult {
                    evidence_id: "evidence-uuid".into(),
                    passages: vec![],
                    source_preview: false,
                    can_generate: false,
                }),
                invalid_question: false,
            })),
        );

        assert!(html.contains("Evidências insuficientes"));
        assert!(html.contains("library-saved-link"));
        assert!(html.contains("href=\"/pt-BR/library/evidence/evidence-uuid\""));

        let saved = render(
            Locale::English,
            Page::Library(Box::new(library::LibraryView {
                csrf: "csrf-token".into(),
                request_id: "request-uuid".into(),
                question: String::new(),
                result: Some(library::LibraryResult {
                    evidence_id: "evidence-uuid".into(),
                    passages: vec![],
                    source_preview: true,
                    can_generate: false,
                }),
                invalid_question: false,
            })),
        );
        assert!(saved.contains("Saved sources"));
        assert!(saved.contains("No sources were saved in this set."));
        assert!(!saved.contains("library-saved-link"));
    }

    #[test]
    fn library_generation_compose_is_native_and_keeps_private_state_out_of_scripts() {
        let html = render(
            Locale::English,
            Page::LibraryGeneration(Box::new(library_generation::GenerationView {
                evidence_id: "evidence-uuid".into(),
                screen: library_generation::GenerationScreen::Compose {
                    form: Some(library_generation::GenerationForm {
                        request_id: "request-uuid".into(),
                        csrf: "csrf-token".into(),
                        question: "</textarea><script>question</script>".into(),
                        memory: None,
                    }),
                    recent: vec![library_generation::GenerationSummary {
                        id: "receipt-uuid".into(),
                        state: library_generation::GenerationPhase::Queued,
                        created_at: "2026-11-30T12:00:00Z".into(),
                    }],
                    problem: Some(library_generation::GenerationProblem::ConsentRequired),
                },
            })),
        );

        assert!(html.contains("class=\"generation-form\""));
        assert!(html.contains("name=\"consent\" value=\"yes\" required"));
        assert!(html.contains("name=\"request_id\" value=\"request-uuid\""));
        assert!(
            html.contains("&lt;/textarea&gt;&lt;script&gt;question&lt;/script&gt;"),
            "{html}"
        );
        assert!(!html.contains("</textarea><script>"));
        assert!(!html.contains("<script>question</script>"));
        assert!(
            html.contains(
                "href=\"/en-US/library/evidence/evidence-uuid/generations/receipt-uuid\""
            )
        );
        assert!(html.contains("Nov 30, 2026 · 12:00 UTC"));
        assert!(html.contains("href=\"/pt-BR/library\""));
    }

    #[test]
    fn library_generation_answer_escapes_claims_and_links_verified_lessons() {
        let html = render(
            Locale::Portuguese,
            Page::LibraryGeneration(Box::new(library_generation::GenerationView {
                evidence_id: "evidence-uuid".into(),
                screen: library_generation::GenerationScreen::Receipt(
                    library_generation::GenerationReceipt {
                        id: "receipt-uuid".into(),
                        model_id: "local-model".into(),
                        can_create_lesson: true,
                        state: library_generation::GenerationState::Answered(vec![
                            library_generation::GenerationClaim {
                                text: "<b>Afirmação</b>".into(),
                                citation: "S2".into(),
                                quote: "<script>trecho</script>".into(),
                                source_id: "edition-uuid".into(),
                                revision: 3,
                            },
                        ]),
                    },
                ),
            })),
        );

        assert!(html.contains("Rascunho gerado"));
        assert!(html.contains("&lt;b&gt;Afirmação&lt;/b&gt;"));
        assert!(html.contains("&lt;script&gt;trecho&lt;/script&gt;"));
        assert!(html.contains("href=\"/pt-BR/lessons/edition-uuid\""));
        assert!(!html.contains("<script>trecho</script>"));
    }

    #[test]
    fn mistake_flashcards_link_back_from_queue_and_history() {
        let queue = render(
            Locale::Portuguese,
            Page::ReviewQueue {
                card: Some(Recall {
                    id: "card-uuid".into(),
                    question: "Qual valor verificar?".into(),
                    answer: "O valor publicado.".into(),
                    sequence: 1,
                    csrf: "review-csrf".into(),
                    mistake_entry: Some("mistake-uuid".into()),
                    visual: None,
                    kind: String::new(),
                    intervals: Vec::new(),
                    source: None,
                    typed: None,
                    typed_matches: None,
                }),
                due_count: 1,
                new_count: 0,
                review_count: 1,
                decks: Vec::new(),
                deck: None,
                next_due: None,
                reveal: false,
                techniques: Default::default(),
            },
        );
        assert!(queue.contains("href=\"/pt-BR/mistakes/mistake-uuid\""));
        assert!(queue.contains("Ver erro de origem"));

        let history = render(
            Locale::English,
            Page::ReviewHistory(vec![ReviewRecord {
                question: "Which value should be checked?".into(),
                rating: 3,
                predicted: Some(0.9),
                reviewed: "2026-11-30 12:00".into(),
                due: "2026-12-02 12:00".into(),
                interval: 2,
                mistake_entry: Some("mistake-uuid".into()),
            }]),
        );
        assert!(history.contains("href=\"/en-US/mistakes/mistake-uuid\""));
        assert!(history.contains("View original mistake"));
    }

    #[test]
    fn mistake_card_locale_switch_preserves_exact_route() {
        let html = render(
            Locale::English,
            Page::MistakeCard(error_notebook::MistakeCardDraft {
                entry_id: "mistake-uuid".into(),
                card_id: "card-uuid".into(),
                title: "Reviewed question".into(),
                question: "Question".into(),
                answer: "Answer".into(),
                csrf: "card-csrf".into(),
                target: 90,
                invalid: false,
                practical: false,
            }),
        );
        assert!(html.contains("href=\"/en-US/mistakes/mistake-uuid/cards/new\""));
        assert!(html.contains("href=\"/pt-BR/mistakes/mistake-uuid/cards/new\""));
    }

    #[test]
    fn dashboard_locale_switch_reuses_server_encoded_query() {
        let html = render(
            Locale::English,
            Page::LearnerDashboard(Box::new(learner_dashboard::Dashboard {
                scope: Some("program-uuid:2026 revisão".into()),
                days: 90,
                query: "?days=90&scope=program-uuid%3A2026+revis%C3%A3o".into(),
                statistics: None,
                data: learner_dashboard::Evidence {
                    scopes: vec![],
                    practice: learner_dashboard::Scores {
                        attempts: 0,
                        earned: 0,
                        possible: 0,
                    },
                    exam: learner_dashboard::Scores {
                        attempts: 0,
                        earned: 0,
                        possible: 0,
                    },
                    practical: learner_dashboard::Scores {
                        attempts: 0,
                        earned: 0,
                        possible: 0,
                    },
                    recall: learner_dashboard::RecallStats {
                        reviews: 0,
                        again: 0,
                        due: 0,
                    },
                    recall_calibration:
                        learning_domain::recall_calibration::RecallCalibration::default(),
                    daily: vec![],
                    objectives: learner_dashboard::ObjectiveComparisons::default(),
                    recent: vec![],
                    recurring: vec![],
                },
            })),
        );

        assert!(html.contains(
            "href=\"/en-US/dashboard?days=90&amp;scope=program-uuid%3A2026+revis%C3%A3o\""
        ));
        assert!(html.contains(
            "href=\"/pt-BR/dashboard?days=90&amp;scope=program-uuid%3A2026+revis%C3%A3o\""
        ));
    }

    #[test]
    fn readiness_without_profiles_explains_the_empty_state() {
        let html = render(
            Locale::English,
            Page::Readiness(Box::new(readiness::Readiness {
                targets: vec![],
                selected: None,
                query: String::new(),
                as_of: "2026-11-30T12:00:00Z".into(),
            })),
        );
        assert!(html.contains("No readiness profiles are available"));
        assert!(!html.contains("<select"));
        assert!(html.contains("href=\"/pt-BR/readiness\""));
    }

    #[test]
    fn study_plan_locale_switch_preserves_plan_and_batch_paths() {
        let plan = render(
            Locale::English,
            Page::StudyPlan(Box::new(study_plan::StudyPlan {
                data: study_plan::PlanData {
                    today: "2026-11-30".into(),
                    options: vec![],
                    preferences: None,
                    plan: None,
                    upcoming: None,
                    calendar: study_plan::CalendarDay::default(),
                },
                csrf: "csrf".into(),
                activity_csrf: None,
                request_id: "request".into(),
                notice: None,
                draft: None,
            })),
        );
        assert!(plan.contains("href=\"/en-US/study-plan\""));
        assert!(plan.contains("href=\"/pt-BR/study-plan\""));

        let batch = render(
            Locale::Portuguese,
            Page::PlannedReviews(Box::new(study_plan::PlannedReviews {
                plan_id: "plan-uuid".into(),
                remaining: 0,
                completed: 2,
                card: None,
                reveal: false,
            })),
        );
        assert!(batch.contains("href=\"/en-US/study-plan/plan-uuid/reviews\""));
        assert!(batch.contains("href=\"/pt-BR/study-plan/plan-uuid/reviews\""));

        let calendar = render(
            Locale::English,
            Page::StudyCalendar(Box::new(study_plan::StudyCalendar {
                data: study_plan::CalendarSettings {
                    revision: 2,
                    time_zone: "America/Sao_Paulo".into(),
                    availability: [30, 30, 30, 30, 30, 0, 0],
                    today: "2026-11-30".into(),
                },
                csrf: "csrf".into(),
                notice: None,
                draft: None,
            })),
        );
        assert!(calendar.contains("href=\"/en-US/study-plan/calendar\""));
        assert!(calendar.contains("href=\"/pt-BR/study-plan/calendar\""));
    }

    #[test]
    fn visual_review_prompt_does_not_render_answer_or_original_image() {
        let html = render(
            Locale::English,
            Page::ReviewQueue {
                card: Some(Recall {
                    id: "visual-card".into(),
                    question: "Name this component".into(),
                    answer: "SECRET ANSWER".into(),
                    sequence: 2,
                    csrf: "review-csrf".into(),
                    mistake_entry: None,
                    visual: Some(visual_recall::VisualRecall {
                        width: 800,
                        height: 500,
                        description: "A labeled network diagram".into(),
                    }),
                    kind: String::new(),
                    intervals: Vec::new(),
                    source: None,
                    typed: None,
                    typed_matches: None,
                }),
                due_count: 1,
                new_count: 0,
                review_count: 1,
                decks: Vec::new(),
                deck: None,
                next_due: None,
                reveal: false,
                techniques: Default::default(),
            },
        );

        assert!(html.contains("/en-US/reviews/visual-card/image/prompt"));
        assert!(html.contains("width=\"800\" height=\"500\""));
        assert!(html.contains("href=\"/en-US/reviews?reveal=visual-card\""));
        assert!(!html.contains("SECRET ANSWER"));
        assert!(!html.contains("/image/answer"));
        assert!(!html.contains("name=\"rating\""));
    }

    #[test]
    fn ordinary_text_review_keeps_native_details_reveal() {
        let html = render(
            Locale::English,
            Page::ReviewQueue {
                card: Some(Recall {
                    id: "text-card".into(),
                    question: "Question".into(),
                    answer: "Text answer".into(),
                    sequence: 3,
                    csrf: "review-csrf".into(),
                    mistake_entry: None,
                    visual: None,
                    kind: String::new(),
                    intervals: Vec::new(),
                    source: None,
                    typed: None,
                    typed_matches: None,
                }),
                due_count: 1,
                new_count: 0,
                review_count: 1,
                decks: Vec::new(),
                deck: None,
                next_due: None,
                reveal: false,
                techniques: Default::default(),
            },
        );

        assert!(html.contains("<details class=\"review-answer\">"));
        assert!(html.contains("<summary>Reveal answer</summary>"));
        assert!(html.contains("Text answer"));
        assert!(html.contains("name=\"rating\" value=\"4\" data-rating=\"4\">Easy"));
    }
}

#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    let document = web_sys::window().unwrap().document().unwrap();
    let language = document
        .document_element()
        .unwrap()
        .get_attribute("lang")
        .unwrap();
    let locale = Locale::parse(&language).unwrap();
    if let Some(state) = document
        .get_element_by_id("catalog-data")
        .and_then(|state| state.text_content())
    {
        let page = serde_json::from_str(&state).unwrap();
        leptos::mount::hydrate_body(move || view! { <Home locale page/> });
        exam_countdown::mount(&document);
        exam_autosave::mount(&document, locale);
        return;
    }
    if exam_countdown::mount(&document) {
        exam_autosave::mount(&document, locale);
        return;
    }
    let reading = lesson_reader::mount(&document, locale);
    let timed = study_timer::mount(&document);
    let marked = highlight_marks::mount(&document, locale.code());
    if reading || timed || marked {
        return;
    }
    visual_preview::mount(&document, locale);
}
