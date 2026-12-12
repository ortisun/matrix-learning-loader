//! The question bank (ADR 0021): notebooks (cadernos) of approved practice
//! items answered one at a time with a confidence mark, the learner's net
//! score, whether guessing pays off at each confidence level, and accuracy
//! per syllabus topic. Server-rendered forms only.

use crate::Locale;
use learning_domain::assessment::SingleChoiceOption;
use learning_domain::net_scoring::{
    Advice, Confidence, Outcome, Tally, break_even_bps, calibrate, is_true_false,
};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BankProgram {
    pub program: String,
    pub title: String,
    pub version: String,
    pub items: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Topic {
    pub objective: String,
    pub title: String,
    pub items: i64,
    pub right: u32,
    pub wrong: u32,
    pub blank: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Discipline {
    pub domain: String,
    pub title: String,
    pub topics: Vec<Topic>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NotebookSummary {
    pub notebook: String,
    pub title: String,
    pub items: u32,
    pub right: u32,
    pub wrong: u32,
    pub blank: u32,
    pub penalty_percent: u16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConfidenceCount {
    pub confidence: Confidence,
    pub answered: u32,
    pub right: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct QuestionBankPage {
    pub programs: Vec<BankProgram>,
    /// The chosen program, absent when no program has approved items.
    pub program: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub board: Option<String>,
    #[serde(default)]
    pub penalty_percent: u16,
    #[serde(default)]
    pub tally: Tally,
    #[serde(default)]
    pub confidence: Vec<ConfidenceCount>,
    #[serde(default)]
    pub disciplines: Vec<Discipline>,
    #[serde(default)]
    pub notebooks: Vec<NotebookSummary>,
    #[serde(default)]
    pub request: String,
    #[serde(default)]
    pub csrf: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NotebookItem {
    pub ordinal: u16,
    pub topic: String,
    pub discipline: String,
    pub stem: String,
    pub options: Vec<SingleChoiceOption>,
    pub outcome: Option<Outcome>,
    pub selected: Option<String>,
    pub confidence: Option<Confidence>,
    pub correct: Option<String>,
    pub feedback: Option<String>,
    #[serde(default)]
    pub references: Vec<String>,
    /// The error notebook entry saved from this item.
    #[serde(default)]
    pub mistake: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NotebookPage {
    pub notebook: String,
    pub title: String,
    pub program: String,
    pub program_title: String,
    pub version: String,
    pub board: Option<String>,
    pub penalty_percent: u16,
    pub items: Vec<NotebookItem>,
    /// Index of the item on screen.
    #[serde(default)]
    pub current: usize,
    /// Form key of the item on screen.
    #[serde(default)]
    pub csrf: String,
    /// Form key that saves the item on screen to the error notebook.
    #[serde(default)]
    pub mistake_csrf: String,
}

impl NotebookPage {
    pub fn tally(&self) -> Tally {
        let mut tally = Tally::default();
        for outcome in self.items.iter().filter_map(|item| item.outcome) {
            tally.add(outcome);
        }
        tally
    }
}

/// "+12", "-3" or "4,5" in Portuguese: the net score from hundredths.
pub fn format_net(locale: Locale, hundredths: i64) -> String {
    let sign = if hundredths < 0 { "-" } else { "" };
    let magnitude = hundredths.unsigned_abs();
    let (whole, fraction) = (magnitude / 100, magnitude % 100);
    if fraction == 0 {
        return format!("{sign}{whole}");
    }
    let separator = match locale {
        Locale::English => ".",
        Locale::Portuguese => ",",
    };
    let digits = format!("{fraction:02}");
    format!("{sign}{whole}{separator}{}", digits.trim_end_matches('0'))
}

fn percent(bps: u16) -> String {
    format!("{}%", (u32::from(bps) + 50) / 100)
}

fn penalty_rule(locale: Locale, penalty_percent: u16) -> String {
    match penalty_percent {
        0 => locale
            .text(
                "Wrong answers cost nothing; answer every item.",
                "Respostas erradas não descontam; responda todos os itens.",
            )
            .to_owned(),
        100 => locale
            .text(
                "Each wrong answer cancels a right one. A blank item neither scores nor costs.",
                "Cada item errado anula um certo. Em branco não pontua nem desconta.",
            )
            .to_owned(),
        penalty => format!(
            "{} {penalty}% {}",
            locale.text("Each wrong answer costs", "Cada item errado desconta"),
            locale.text(
                "of a right one. A blank item neither scores nor costs.",
                "de um certo. Em branco não pontua nem desconta."
            )
        ),
    }
}

fn confidence_label(locale: Locale, confidence: Confidence) -> &'static str {
    match confidence {
        Confidence::Sure => locale.text("Sure", "Tenho certeza"),
        Confidence::Doubt => locale.text("In doubt", "Com dúvida"),
        Confidence::Guess => locale.text("Guess", "Chute"),
    }
}

fn net_panel(locale: Locale, tally: Tally, penalty_percent: u16) -> AnyView {
    view! {
        <section class="qb-net card" aria-labelledby="qb-net-title">
            <h2 id="qb-net-title" class="eyebrow">{locale.text("Net score", "Nota líquida")}</h2>
            <p class="qb-net-value">{format_net(locale, tally.net_hundredths(penalty_percent))}</p>
            <dl>
                <div data-tone="right"><dt>{locale.text("Right", "Certos")}</dt><dd>{tally.right}</dd></div>
                <div data-tone="wrong"><dt>{locale.text("Wrong", "Errados")}</dt><dd>{tally.wrong}</dd></div>
                <div><dt>{locale.text("Blank", "Em branco")}</dt><dd>{tally.blank}</dd></div>
            </dl>
            <p class="qb-rule">{penalty_rule(locale, penalty_percent)}</p>
        </section>
    }
    .into_any()
}

fn calibration_panel(
    locale: Locale,
    counts: Vec<ConfidenceCount>,
    penalty_percent: u16,
) -> AnyView {
    let threshold = percent(break_even_bps(penalty_percent));
    let levels = counts
        .into_iter()
        .map(|count| {
            calibrate(
                count.confidence,
                count.right,
                count.answered,
                penalty_percent,
            )
        })
        .collect::<Vec<_>>();
    let doubt = levels
        .iter()
        .find(|level| level.confidence == Confidence::Doubt)
        .copied();
    let summary = match doubt {
        Some(level) if level.advice != Advice::NotEnoughData => format!(
            "{} {}. {} {threshold}, {}",
            locale.text(
                "When you mark “in doubt”, you get right",
                "Quando você marca “com dúvida”, acerta"
            ),
            level.accuracy_bps.map_or("—".to_owned(), percent),
            locale.text("Above", "Acima de"),
            locale.text(
                "answering raises the expected net score.",
                "arriscar aumenta a nota líquida esperada."
            )
        ),
        _ => format!(
            "{} {threshold}{}",
            locale.text(
                "Mark your confidence on each item. Answering pays off when your accuracy at that level is above",
                "Marque a confiança em cada item. Arriscar compensa quando o seu acerto nesse nível passa de"
            ),
            locale.text(
                "; the advice appears after 10 answers per level.",
                "; o conselho aparece depois de 10 respostas por nível."
            )
        ),
    };
    view! {
        <section class="qb-calibration card" aria-labelledby="qb-calibration-title">
            <h2 id="qb-calibration-title">{locale.text("Is it worth guessing?", "Vale arriscar?")}</h2>
            <p>{summary}</p>
            <ul>
                {levels.into_iter().map(|level| {
                    let advice = match level.advice {
                        Advice::Answer => locale.text("answer", "responda"),
                        Advice::LeaveBlank => locale.text("leave blank", "deixe em branco"),
                        Advice::NotEnoughData => locale.text("too few answers", "poucas respostas"),
                    };
                    let tone = match level.confidence {
                        Confidence::Sure => "accent",
                        Confidence::Doubt => "teal",
                        Confidence::Guess => "orange",
                    };
                    let width = level.accuracy_bps.map_or(0, |bps| u32::from(bps) / 100);
                    view! {
                        <li data-advice=format!("{:?}", level.advice).to_lowercase()>
                            <span>{confidence_label(locale, level.confidence)}</span>
                            <span class="meter" data-tone=tone aria-hidden="true"><span style=format!("width:{width}%")></span></span>
                            <strong>{level.accuracy_bps.map_or("—".to_owned(), percent)}</strong>
                            <small>{format!("{} · {} {}", advice, level.answered, locale.text("answered", "respondidas"))}</small>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
    }
    .into_any()
}

fn coverage_panel(locale: Locale, disciplines: &[Discipline]) -> AnyView {
    view! {
        <section class="qb-coverage card" aria-labelledby="qb-coverage-title">
            <h2 id="qb-coverage-title">{locale.text("Syllabus coverage", "Edital verticalizado")}</h2>
            {disciplines.iter().map(|discipline| view! {
                <h3>{discipline.title.clone()}</h3>
                <ul>
                    {discipline.topics.iter().map(|topic| {
                        let answered = topic.right + topic.wrong;
                        let bps = (answered > 0)
                            .then(|| (u64::from(topic.right) * 10_000 / u64::from(answered)) as u16);
                        let band = match bps {
                            Some(bps) if bps >= 7_000 => "high",
                            Some(bps) if bps >= 5_000 => "mid",
                            Some(_) => "low",
                            None => "none",
                        };
                        let accuracy = bps.map(percent);
                        view! {
                            <li data-band=band>
                                <span>{topic.title.clone()}</span>
                                <strong>{accuracy.unwrap_or_else(|| "—".to_owned())}</strong>
                                <small>{format!("{} {} · {} {}", answered + topic.blank,
                                    locale.text("answered", "respondidas"), topic.items,
                                    locale.text("in the bank", "no banco"))}</small>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }).collect_view()}
        </section>
    }
    .into_any()
}

pub fn question_bank_screen(locale: Locale, page: QuestionBankPage) -> AnyView {
    let code = locale.code();
    let QuestionBankPage {
        programs,
        program,
        title,
        version,
        board,
        penalty_percent,
        tally,
        confidence,
        disciplines,
        notebooks,
        request,
        csrf,
    } = page;
    let heading = view! {
        <header class="page-heading">
            <h1>{locale.text("Question bank", "Questões")}</h1>
            <p>{locale.text(
                "Build a notebook of questions, mark your confidence and follow your net score.",
                "Monte um caderno de questões, marque a sua confiança e acompanhe a nota líquida.")}</p>
        </header>
    };
    let (Some(program), Some(version)) = (program, version) else {
        return view! {
            <article class="question-bank page">
                {heading}
                <p class="qb-empty muted">{locale.text(
                    "No approved questions in this language yet.",
                    "Ainda não há questões aprovadas neste idioma.")}</p>
            </article>
        }
        .into_any();
    };
    let chosen = format!("{program}:{version}");
    view! {
        <article class="question-bank page">
            {heading}
            <div class="qb-layout">
            {view! { <div class="qb-main">
            <form class="qb-program" method="get" action=format!("/{code}/questions")>
                <div class="field">
                <label for="qb-program">{locale.text("Exam", "Prova")}</label>
                <select id="qb-program" name="program">
                    {programs.into_iter().map(|choice| {
                        let value = format!("{}:{}", choice.program, choice.version);
                        let selected = value == chosen;
                        view! {
                            <option value=value selected=selected>
                                {format!("{} — {} ({} {})", choice.title, choice.version, choice.items,
                                    locale.text("questions", "questões"))}
                            </option>
                        }
                    }).collect_view()}
                </select>
                </div>
                <button type="submit">{locale.text("Open", "Abrir")}</button>
            </form>
            <p class="qb-board muted">{format!("{}{}",
                title.unwrap_or_default(),
                board.map(|board| format!(" · {} {board}", locale.text("board", "banca"))).unwrap_or_default())}</p>
            <section class="qb-new card" aria-labelledby="qb-new-title">
                <h2 id="qb-new-title">{locale.text("New notebook", "Novo caderno")}</h2>
                <form method="post" action=format!("/{code}/questions")>
                    <input type="hidden" name="csrf" value=csrf/>
                    <input type="hidden" name="request" value=request/>
                    <input type="hidden" name="program" value=chosen.clone()/>
                    <div class="field qb-scope">
                    <label for="qb-scope">{locale.text("Subject", "Assunto")}</label>
                    <select id="qb-scope" name="scope">
                        <option value="">{locale.text("Whole syllabus", "Todo o edital")}</option>
                        {disciplines.iter().map(|discipline| view! {
                            <optgroup label=discipline.title.clone()>
                                <option value=format!("domain:{}", discipline.domain)>
                                    {format!("{} — {}", discipline.title, locale.text("all topics", "todos os assuntos"))}
                                </option>
                                {discipline.topics.iter().map(|topic| view! {
                                    <option value=format!("objective:{}", topic.objective)>{topic.title.clone()}</option>
                                }).collect_view()}
                            </optgroup>
                        }).collect_view()}
                    </select>
                    </div>
                    <div class="field">
                    <label for="qb-size">{locale.text("Questions", "Questões")}</label>
                    <select id="qb-size" name="size">
                        <option value="10">"10"</option>
                        <option value="20" selected>"20"</option>
                        <option value="30">"30"</option>
                    </select>
                    </div>
                    <label class="qb-toggle">
                        <input type="checkbox" name="only_mistakes" value="1"/>
                        {locale.text("Only the ones I got wrong", "Só as que eu errei")}
                    </label>
                    <button type="submit" class="primary">{locale.text("Build notebook", "Gerar caderno")}</button>
                </form>
            </section>
            {coverage_panel(locale, &disciplines)}
            <section class="qb-notebooks card" aria-labelledby="qb-notebooks-title">
                <h2 id="qb-notebooks-title">{locale.text("Recent notebooks", "Cadernos recentes")}</h2>
                {if notebooks.is_empty() {
                    view! { <p>{locale.text("No notebooks yet.", "Nenhum caderno ainda.")}</p> }.into_any()
                } else {
                    view! { <ul>{notebooks.into_iter().map(|notebook| {
                        let tally = Tally { right: notebook.right, wrong: notebook.wrong, blank: notebook.blank };
                        let answered = tally.right + tally.wrong + tally.blank;
                        view! {
                            <li>
                                <a href=format!("/{code}/questions/{}", notebook.notebook)>{notebook.title}</a>
                                <small>{format!("{answered} / {} · {} {}", notebook.items,
                                    locale.text("net", "nota líquida"),
                                    format_net(locale, tally.net_hundredths(notebook.penalty_percent)))}</small>
                            </li>
                        }
                    }).collect_view()}</ul> }.into_any()
                }}
            </section>
            </div> }.into_any()}
            {view! { <aside class="qb-side">
                {net_panel(locale, tally, penalty_percent)}
                {calibration_panel(locale, confidence, penalty_percent)}
            </aside> }.into_any()}
            </div>
        </article>
    }
    .into_any()
}

fn option_text(item: &NotebookItem, id: &str) -> String {
    item.options
        .iter()
        .find(|option| option.id == id)
        .map_or_else(|| id.to_owned(), |option| option.text.clone())
}

fn answer_form(locale: Locale, code: &str, page: &NotebookPage, item: &NotebookItem) -> AnyView {
    let action = format!("/{code}/questions/{}/items/{}", page.notebook, item.ordinal);
    let true_false = is_true_false(item.options.iter().map(|option| option.id.as_str()));
    let confidence = view! {
        <fieldset class="qb-confidence">
            <legend>{locale.text("Your confidence", "Sua confiança")}</legend>
            {Confidence::ALL.into_iter().map(|level| view! {
                <label>
                    <input type="radio" name="confidence" value=level.as_str() required/>
                    {confidence_label(locale, level)}
                </label>
            }).collect_view()}
        </fieldset>
    };
    let choices = if true_false {
        view! {
            <div class="qb-judgment">
                {item.options.iter().map(|option| view! {
                    <button type="submit" name="choice" value=option.id.clone() class="qb-choice">{crate::lesson_text::rich_text(&option.text)}</button>
                }).collect_view()}
                <button type="submit" name="blank" value="1" formnovalidate class="qb-blank">
                    {locale.text("Leave blank", "Deixar em branco")}
                </button>
            </div>
        }
        .into_any()
    } else {
        view! {
            <fieldset class="qb-options">
                <legend class="visually-hidden">{locale.text("Options", "Alternativas")}</legend>
                {item.options.iter().enumerate().map(|(index, option)| {
                    let letter = char::from(b'A' + index as u8);
                    let strike = format!("{} {letter}", locale.text("Strike out option", "Riscar alternativa"));
                    view! {
                        <div class="qb-option">
                            <label>
                                <input type="radio" name="choice" value=option.id.clone() required/>
                                <span class="qb-letter">{letter.to_string()}</span>
                                <span class="qb-option-text">{crate::lesson_text::rich_text(&option.text)}</span>
                            </label>
                            // No name: striking out is a reading aid and is never submitted.
                            <label class="qb-strike">
                                <input type="checkbox" aria-label=strike/>
                                <span aria-hidden="true">{locale.text("Strike", "Riscar")}</span>
                            </label>
                        </div>
                    }
                }).collect_view()}
            </fieldset>
            <div class="qb-judgment">
                <button type="submit" class="primary">{locale.text("Answer", "Responder")}</button>
                <button type="submit" name="blank" value="1" formnovalidate class="qb-blank">
                    {locale.text("Leave blank", "Deixar em branco")}
                </button>
            </div>
        }
        .into_any()
    };
    view! {
        <form method="post" action=action class="qb-answer">
            <input type="hidden" name="csrf" value=page.csrf.clone()/>
            {confidence}
            {choices}
        </form>
    }
    .into_any()
}

fn save_mistake(locale: Locale, page: &NotebookPage, item: &NotebookItem) -> AnyView {
    let code = locale.code();
    match (&item.outcome, &item.mistake) {
        (Some(Outcome::Wrong), Some(entry)) => view! {
            <p class="qb-mistake"><a href=format!("/{code}/mistakes/{entry}")>
                {locale.text("Saved in the error notebook", "Salva no caderno de erros")}</a></p>
        }
        .into_any(),
        (Some(Outcome::Wrong), None) => view! {
            <form method="post" class="qb-mistake"
                action=format!("/{code}/questions/{}/items/{}/mistake", page.notebook, item.ordinal)>
                <input type="hidden" name="csrf" value=page.mistake_csrf.clone()/>
                <button type="submit">{locale.text("Save to the error notebook", "Salvar no caderno de erros")}</button>
            </form>
        }
        .into_any(),
        _ => ().into_any(),
    }
}

fn feedback(locale: Locale, item: &NotebookItem) -> AnyView {
    let (title, class) = match item.outcome {
        Some(Outcome::Right) => (locale.text("You got it right", "Você acertou"), "right"),
        Some(Outcome::Wrong) => (locale.text("You got it wrong", "Você errou"), "wrong"),
        _ => (
            locale.text(
                "Blank: net score unchanged",
                "Em branco: nota líquida inalterada",
            ),
            "blank",
        ),
    };
    let key = item
        .correct
        .as_deref()
        .map(|id| option_text(item, id))
        .unwrap_or_default();
    let yours = item.selected.as_deref().map(|id| {
        format!(
            "{} {}{}",
            locale.text("Your answer:", "Sua resposta:"),
            option_text(item, id),
            item.confidence
                .map(|level| format!(" ({})", confidence_label(locale, level).to_lowercase()))
                .unwrap_or_default()
        )
    });
    view! {
        <section class="qb-feedback" data-outcome=class>
            <h2>{title}</h2>
            <p class="qb-key">{format!("{} {key}", locale.text("Answer key:", "Gabarito:"))}</p>
            {yours.map(|text| view! { <p>{text}</p> })}
            {item.feedback.clone().map(|text| view! { <p class="qb-explanation">{crate::lesson_text::rich_text(&text)}</p> })}
            {(!item.references.is_empty()).then(|| view! {
                <ul class="qb-references">
                    {item.references.iter().map(|reference| view! {
                        <li><a href=reference.clone() rel="noreferrer">{reference.clone()}</a></li>
                    }).collect_view()}
                </ul>
            })}
        </section>
    }
    .into_any()
}

pub fn notebook_screen(locale: Locale, page: NotebookPage) -> AnyView {
    let code = locale.code();
    let tally = page.tally();
    let total = page.items.len();
    let Some(item) = page.items.get(page.current).cloned() else {
        return view! { <p>{locale.text("Empty notebook.", "Caderno vazio.")}</p> }.into_any();
    };
    let next = page
        .items
        .iter()
        .skip(page.current + 1)
        .chain(page.items.iter().take(page.current))
        .find(|candidate| candidate.outcome.is_none())
        .map(|candidate| candidate.ordinal);
    let finished = page
        .items
        .iter()
        .all(|candidate| candidate.outcome.is_some());
    let notebook = page.notebook.clone();
    let meta = format!("{} › {}", item.discipline, item.topic);
    view! {
        <article class="question-notebook page">
            <header class="page-heading">
                <p class="eyebrow"><a href=format!("/{code}/questions?program={}:{}", page.program, page.version)>
                    {format!("{} — {}", page.program_title, page.version)}</a></p>
                <h1>{format!("{} {}", locale.text("Notebook:", "Caderno:"), page.title)}</h1>
                <p>{format!("{} {} {} {total}", locale.text("Question", "Questão"), item.ordinal, locale.text("of", "de"))}</p>
            </header>
            <div class="qb-layout">
            {view! { <div class="qb-main">
            <nav class="qb-dots" aria-label=locale.text("Questions in this notebook", "Questões do caderno")>
                {page.items.iter().map(|candidate| {
                    let state = candidate.outcome.map_or("open", |outcome| match outcome {
                        Outcome::Right => "right",
                        Outcome::Wrong => "wrong",
                        Outcome::Blank => "blank",
                    });
                    let current = (candidate.ordinal == item.ordinal).then_some("page");
                    let label = format!("{} {}", locale.text("Question", "Questão"), candidate.ordinal);
                    view! {
                        <a href=format!("/{code}/questions/{notebook}?item={}", candidate.ordinal)
                            data-state=state aria-current=current aria-label=label></a>
                    }
                }).collect_view()}
            </nav>
            <section class="qb-item card">
                <p class="qb-meta">
                    {page.board.clone().map(|board| view! { <span class="qb-board-chip">{board}</span> })}
                    <span>{meta}</span>
                </p>
                {if crate::lesson_text::stem_has_blocks(&item.stem) {
                    crate::lesson_text::stem_blocks(&item.stem, locale)
                } else {
                    view! { <p class="qb-stem">{crate::lesson_text::rich_text(&item.stem)}</p> }.into_any()
                }}
                {if item.outcome.is_some() {
                    view! { {feedback(locale, &item)}{save_mistake(locale, &page, &item)} }.into_any()
                } else {
                    answer_form(locale, code, &page, &item)
                }}
                {match (item.outcome.is_some(), next, finished) {
                    (true, Some(ordinal), _) => view! {
                        <a class="qb-next" href=format!("/{code}/questions/{notebook}?item={ordinal}")>
                            {locale.text("Next question", "Próxima questão")}</a>
                    }.into_any(),
                    (_, _, true) => view! {
                        <p class="qb-done">{locale.text("Notebook finished.", "Caderno concluído.")}" "
                            <a href=format!("/{code}/questions?program={}:{}", page.program, page.version)>
                                {locale.text("Back to the question bank", "Voltar ao banco de questões")}</a></p>
                    }.into_any(),
                    _ => ().into_any(),
                }}
            </section>
            </div> }.into_any()}
            {view! { <aside class="qb-side">{net_panel(locale, tally, page.penalty_percent)}</aside> }.into_any()}
            </div>
        </article>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn options(ids: &[(&str, &str)]) -> Vec<SingleChoiceOption> {
        ids.iter()
            .map(|(id, text)| SingleChoiceOption {
                id: (*id).into(),
                text: (*text).into(),
            })
            .collect()
    }

    fn item(ordinal: u16, outcome: Option<Outcome>) -> NotebookItem {
        NotebookItem {
            ordinal,
            topic: "Atos administrativos".into(),
            discipline: "Direito Administrativo".into(),
            stem: format!("Assertiva {ordinal} sobre a `Lei 14.133`"),
            options: options(&[("certo", "Certo"), ("errado", "Errado")]),
            outcome,
            selected: outcome
                .filter(|outcome| *outcome != Outcome::Blank)
                .map(|_| "certo".into()),
            confidence: outcome
                .filter(|outcome| *outcome != Outcome::Blank)
                .map(|_| Confidence::Doubt),
            correct: outcome.map(|outcome| {
                if outcome == Outcome::Wrong {
                    "errado"
                } else {
                    "certo"
                }
                .into()
            }),
            feedback: outcome
                .filter(|outcome| *outcome != Outcome::Blank)
                .map(|_| "Art. 53 da Lei 9.784/1999.".into()),
            references: Vec::new(),
            mistake: None,
        }
    }

    fn notebook(items: Vec<NotebookItem>, current: usize) -> NotebookPage {
        NotebookPage {
            notebook: "n1".into(),
            title: "Atos administrativos".into(),
            program: "p1".into(),
            program_title: "Analista de TI".into(),
            version: "2026.1".into(),
            board: Some("Cebraspe".into()),
            penalty_percent: 100,
            items,
            current,
            csrf: "key".into(),
            mistake_csrf: "mistake-key".into(),
        }
    }

    #[test]
    fn net_scores_format_per_locale() {
        assert_eq!(format_net(Locale::Portuguese, 1_200), "12");
        assert_eq!(format_net(Locale::Portuguese, -300), "-3");
        assert_eq!(format_net(Locale::Portuguese, 450), "4,5");
        assert_eq!(format_net(Locale::English, 275), "2.75");
        assert_eq!(format_net(Locale::English, -25), "-0.25");
    }

    #[test]
    fn an_open_true_false_item_offers_certo_errado_blank_and_confidence() {
        let html = notebook_screen(
            Locale::Portuguese,
            notebook(
                vec![
                    item(1, Some(Outcome::Right)),
                    item(2, Some(Outcome::Wrong)),
                    item(3, None),
                ],
                2,
            ),
        )
        .to_html();
        assert!(!html.contains("<script"));
        assert!(html.contains("Questão 3 de 3"));
        assert!(html.contains("qb-board-chip\">Cebraspe<"));
        assert!(html.contains("Direito Administrativo › Atos administrativos"));
        assert!(html.contains("action=\"/pt-BR/questions/n1/items/3\""));
        assert!(html.contains("value=\"certo\"") && html.contains("value=\"errado\""));
        assert!(html.contains("Deixar em branco") && html.contains("formnovalidate"));
        assert!(html.contains("value=\"doubt\"") && html.contains("Com dúvida"));
        assert!(html.contains("data-state=\"right\"") && html.contains("data-state=\"wrong\""));
        assert!(html.contains("<p class=\"qb-net-value\">0</p>"));
        assert!(html.contains("Cada item errado anula um certo"));
        assert!(html.contains("Assertiva 3 sobre a <code>Lei 14.133</code>"));
    }

    #[test]
    fn an_answered_item_shows_the_key_explanation_and_next_open_item() {
        let mut first = item(1, Some(Outcome::Wrong));
        first.references = vec!["https://www.planalto.gov.br/ccivil_03/leis/l9784.htm".into()];
        let html = notebook_screen(
            Locale::Portuguese,
            notebook(vec![first, item(2, Some(Outcome::Right)), item(3, None)], 0),
        )
        .to_html();
        assert!(html.contains("Você errou"));
        assert!(html.contains("Gabarito: Errado"));
        assert!(html.contains("Sua resposta: Certo (com dúvida)"));
        assert!(html.contains("Art. 53 da Lei 9.784/1999."));
        assert!(html.contains("href=\"/pt-BR/questions/n1?item=3\""));
        assert!(!html.contains("qb-answer"));
        assert!(html.contains("action=\"/pt-BR/questions/n1/items/1/mistake\""));
        assert!(html.contains("Salvar no caderno de erros"));
    }

    #[test]
    fn a_saved_mistake_links_to_its_error_notebook_entry() {
        let mut wrong = item(1, Some(Outcome::Wrong));
        wrong.mistake = Some("m1".into());
        let html = notebook_screen(
            Locale::Portuguese,
            notebook(vec![wrong, item(2, Some(Outcome::Right))], 0),
        )
        .to_html();
        assert!(html.contains("href=\"/pt-BR/mistakes/m1\""));
        assert!(!html.contains("/mistake\""));
        let right = notebook_screen(
            Locale::Portuguese,
            notebook(vec![item(1, Some(Outcome::Right))], 0),
        )
        .to_html();
        assert!(
            !right.contains("qb-mistake"),
            "only wrong answers are saved"
        );
    }

    #[test]
    fn multiple_choice_items_use_lettered_options() {
        let mut choice = item(1, None);
        choice.options = options(&[("a", "Duas horas."), ("b", "Oito horas.")]);
        let html = notebook_screen(Locale::English, notebook(vec![choice], 0)).to_html();
        assert!(html.contains("type=\"radio\" name=\"choice\" value=\"a\""));
        assert!(html.contains(">A<") && html.contains(">B<"));
        assert!(html.contains("aria-label=\"Strike out option B\""));
        assert!(
            !html.contains("type=\"checkbox\" name="),
            "strike-outs are never submitted"
        );
        assert!(html.contains("Answer"));
    }

    #[test]
    fn the_bank_advises_guessing_from_doubt_accuracy() {
        let html = question_bank_screen(
            Locale::Portuguese,
            QuestionBankPage {
                programs: vec![BankProgram {
                    program: "p1".into(),
                    title: "Analista de TI".into(),
                    version: "2026.1".into(),
                    items: 23,
                }],
                program: Some("p1".into()),
                title: Some("Analista de TI".into()),
                version: Some("2026.1".into()),
                board: Some("Cebraspe".into()),
                penalty_percent: 100,
                tally: Tally {
                    right: 18,
                    wrong: 5,
                    blank: 1,
                },
                confidence: vec![
                    ConfidenceCount {
                        confidence: Confidence::Sure,
                        answered: 11,
                        right: 10,
                    },
                    ConfidenceCount {
                        confidence: Confidence::Doubt,
                        answered: 25,
                        right: 16,
                    },
                    ConfidenceCount {
                        confidence: Confidence::Guess,
                        answered: 4,
                        right: 2,
                    },
                ],
                disciplines: vec![Discipline {
                    domain: "direito-administrativo".into(),
                    title: "Direito Administrativo".into(),
                    topics: vec![Topic {
                        objective: "atos-administrativos".into(),
                        title: "Atos administrativos".into(),
                        items: 4,
                        right: 9,
                        wrong: 2,
                        blank: 1,
                    }],
                }],
                notebooks: Vec::new(),
                request: "r1".into(),
                csrf: "c1".into(),
            },
        )
        .to_html();
        assert!(!html.contains("<script"));
        assert!(html.contains("<p class=\"qb-net-value\">13</p>"));
        assert!(html.contains("Quando você marca “com dúvida”, acerta 64%. Acima de 50%"));
        assert!(html.contains("data-advice=\"answer\""));
        assert!(html.contains("data-advice=\"notenoughdata\""));
        assert!(html.contains("value=\"objective:atos-administrativos\""));
        assert!(html.contains("value=\"domain:direito-administrativo\""));
        assert!(html.contains("Edital verticalizado") && html.contains(">82%<"));
        assert!(html.contains("Analista de TI · banca Cebraspe"));
    }
}
