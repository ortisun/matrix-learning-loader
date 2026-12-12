//! The statistics of one program on the performance page: period counts,
//! weekly study time and results, readiness, the domain matrix, mistakes by
//! category and the review forecast. Charts are inline SVG with the same
//! numbers in text, so the page needs no script.

use crate::Locale;
use learning_domain::statistics::{DomainStatus, domain_status, retention_bps};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TaskCount {
    pub solved: u64,
    pub accuracy_bps: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TaskWindow {
    pub current: TaskCount,
    pub previous: TaskCount,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ExamCounts {
    pub theory: u64,
    pub practical: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReviewStats {
    pub reviews: u64,
    pub again: u64,
    pub mature: u64,
    pub average_interval_tenths: Option<u64>,
    /// Cards due today (including overdue), then on each of the next 13 days.
    pub forecast: Vec<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Writing {
    pub highlights: u64,
    pub highlight_cards: u64,
    pub notes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Week {
    /// Monday of the week, `YYYY-MM-DD`.
    pub week: String,
    pub seconds: u64,
    pub tasks: u64,
    pub accuracy_bps: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DomainRow {
    pub domain: String,
    pub title: String,
    pub weight: Option<u32>,
    pub tasks: u64,
    pub accuracy_bps: Option<u32>,
    pub weeks: Vec<Option<u32>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MistakeCount {
    pub category: String,
    pub count: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadinessSignal {
    /// `practice`, `exam`, `practical` or `recall`.
    pub kind: String,
    pub weight: u8,
    pub score_percent: Option<u8>,
    pub contribution_percent: Option<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Readiness {
    pub percent: Option<u8>,
    pub assessed: u32,
    pub total: u32,
    pub signals: Vec<ReadinessSignal>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Statistics {
    pub window_days: i32,
    pub tasks: TaskWindow,
    pub exams: ExamCounts,
    pub reviews: ReviewStats,
    pub writing: Writing,
    pub weeks: Vec<Week>,
    pub domains: Vec<DomainRow>,
    pub mistakes: Vec<MistakeCount>,
    #[serde(default)]
    pub readiness: Option<Readiness>,
}

pub fn percent(bps: Option<u32>) -> Option<u32> {
    bps.map(|bps| (bps + 50) / 100)
}

pub fn status_label(locale: Locale, status: DomainStatus) -> &'static str {
    match status {
        DomainStatus::Ready => locale.text("Ready", "Pronto"),
        DomainStatus::InProgress => locale.text("In progress", "Em progresso"),
        DomainStatus::Priority => locale.text("Priority", "Prioridade"),
        DomainStatus::NoData => locale.text("No data", "Sem dados"),
    }
}

pub fn category_label(locale: Locale, category: &str) -> String {
    match category {
        "concept" => locale.text("Concept", "Conceito").to_owned(),
        "interpretation" => locale.text("Interpretation", "Interpretação").to_owned(),
        "procedure" => locale.text("Procedure", "Procedimento").to_owned(),
        "attention" => locale.text("Attention", "Atenção").to_owned(),
        "unclassified" => locale
            .text("Not classified", "Sem classificação")
            .to_owned(),
        "other" => locale.text("Other", "Outro").to_owned(),
        other => other.to_owned(),
    }
}

fn signal_label(locale: Locale, kind: &str) -> &'static str {
    match kind {
        "practice" => locale.text("Theoretical practice", "Prática teórica"),
        "exam" => locale.text("Practice exams", "Simulados"),
        "practical" => locale.text("Laboratories", "Laboratórios"),
        _ => locale.text("Flashcard recall", "Recordação nos cartões"),
    }
}

fn hours(seconds: u64) -> String {
    let tenths = (seconds + 180) / 360;
    format!("{}.{} h", tenths / 10, tenths % 10)
}

fn tile(label: &'static str, value: String, detail: String) -> AnyView {
    view! {
        <div class="stat-tile">
            <dt>{label}</dt>
            <dd><strong>{value}</strong><small>{detail}</small></dd>
        </div>
    }
    .into_any()
}

/// Hours as bars and accuracy as a line, one point per week.
fn weekly_chart(locale: Locale, weeks: &[Week]) -> AnyView {
    let width = 640.0_f64;
    let height = 180.0_f64;
    let count = weeks.len().max(1) as f64;
    let slot = width / count;
    let most = weeks
        .iter()
        .map(|week| week.seconds)
        .max()
        .unwrap_or(0)
        .max(3600) as f64;
    let bars = weeks
        .iter()
        .enumerate()
        .map(|(index, week)| {
            let bar = (week.seconds as f64 / most) * (height - 20.0);
            let x = index as f64 * slot + slot * 0.2;
            view! {
                <rect class="stat-bar" x=format!("{x:.1}") y=format!("{:.1}", height - bar)
                    width=format!("{:.1}", slot * 0.6) height=format!("{bar:.1}") rx="3"/>
            }
        })
        .collect_view();
    let points = weeks
        .iter()
        .enumerate()
        .filter_map(|(index, week)| {
            week.accuracy_bps.map(|bps| {
                let x = index as f64 * slot + slot / 2.0;
                let y = height - (f64::from(bps) / 10_000.0) * (height - 20.0);
                format!("{x:.1},{y:.1}")
            })
        })
        .collect::<Vec<_>>()
        .join(" ");
    view! {
        <figure class="stat-chart">
            <svg viewBox=format!("0 0 {width} {height}") role="img"
                aria-label=locale.text("Study hours and accuracy per week", "Horas de estudo e acerto por semana")>
                {bars}
                <polyline class="stat-line" points=points fill="none"/>
            </svg>
            <table class="stat-table">
                <caption>{locale.text("Study hours and accuracy per week", "Horas de estudo e acerto por semana")}</caption>
                <thead><tr>
                    <th scope="col">{locale.text("Week of", "Semana de")}</th>
                    <th scope="col">{locale.text("Hours", "Horas")}</th>
                    <th scope="col">{locale.text("Tasks", "Tarefas")}</th>
                    <th scope="col">{locale.text("Accuracy", "Acerto")}</th>
                </tr></thead>
                <tbody>{weeks.iter().map(|week| view! {
                    <tr>
                        <th scope="row">{week.week.clone()}</th>
                        <td>{hours(week.seconds)}</td>
                        <td>{week.tasks}</td>
                        <td>{percent(week.accuracy_bps).map_or("—".to_owned(), |value| format!("{value}%"))}</td>
                    </tr>
                }).collect_view()}</tbody>
            </table>
        </figure>
    }
    .into_any()
}

fn sparkline(weeks: &[Option<u32>]) -> AnyView {
    let slot = 80.0 / weeks.len().max(1) as f64;
    let points = weeks
        .iter()
        .enumerate()
        .filter_map(|(index, value)| {
            value.map(|bps| {
                format!(
                    "{:.1},{:.1}",
                    index as f64 * slot + slot / 2.0,
                    22.0 - f64::from(bps) / 10_000.0 * 20.0
                )
            })
        })
        .collect::<Vec<_>>()
        .join(" ");
    view! {
        <svg class="stat-spark" viewBox="0 0 80 24" aria-hidden="true">
            <polyline points=points fill="none"/>
        </svg>
    }
    .into_any()
}

pub fn statistics_view(locale: Locale, statistics: Statistics, export: String) -> AnyView {
    let Statistics {
        window_days: _,
        tasks,
        exams,
        reviews,
        writing,
        weeks,
        domains,
        mistakes,
        readiness,
    } = statistics;
    let code = locale.code();
    let accuracy = percent(tasks.current.accuracy_bps);
    let accuracy_delta = match (tasks.current.accuracy_bps, tasks.previous.accuracy_bps) {
        (Some(now), Some(before)) => {
            let delta =
                (i64::from(now) - i64::from(before) + if now >= before { 50 } else { -50 }) / 100;
            format!("{delta:+} {}", locale.text("points", "pontos"))
        }
        _ => locale
            .text("no earlier results", "sem resultados anteriores")
            .to_owned(),
    };
    let solved_delta = tasks.current.solved as i64 - tasks.previous.solved as i64;
    let retention = percent(retention_bps(reviews.reviews, reviews.again));
    let tiles = view! {
        <dl class="stat-tiles">
            {tile(locale.text("Tasks solved", "Tarefas resolvidas"), tasks.current.solved.to_string(),
                format!("{solved_delta:+} {}", locale.text("vs. previous period", "vs. período anterior")))}
            {tile(locale.text("Accuracy", "Taxa de acerto"),
                accuracy.map_or("—".to_owned(), |value| format!("{value}%")), accuracy_delta)}
            {tile(locale.text("Practice exams", "Simulados concluídos"), (exams.theory + exams.practical).to_string(),
                format!("{} {} · {} {}", exams.practical, locale.text("practical", "práticos"),
                    exams.theory, locale.text("theoretical", "teóricos")))}
            {tile(locale.text("Cards reviewed", "Cartões revisados"), reviews.reviews.to_string(),
                retention.map_or(locale.text("no reviews yet", "sem revisões ainda").to_owned(),
                    |value| format!("{} {value}%", locale.text("retention", "retenção"))))}
            {tile(locale.text("Highlights and notes", "Destaques e notas"),
                (writing.highlights + writing.notes).to_string(),
                format!("{} {}", writing.highlight_cards, locale.text("became flashcards", "viraram flashcards")))}
        </dl>
    };
    let readiness = readiness.map(|readiness| {
        view! {
            <section class="stat-panel stat-readiness" aria-labelledby="stat-readiness">
                <h3 id="stat-readiness">{locale.text("Readiness forecast", "Previsão de aprovação")}</h3>
                <div class="stat-readiness-head">
                    <p class="stat-big stat-ring" style=format!("--value:{}", readiness.percent.unwrap_or(0))>
                        {readiness.percent.map_or("—".to_owned(), |value| format!("{value}%"))}</p>
                    <p class="stat-note">{format!("{} {} {} {}",
                    locale.text("Objectives assessed:", "Objetivos avaliados:"), readiness.assessed,
                    locale.text("of", "de"), readiness.total)}</p>
                </div>
                <ul class="stat-factors">{readiness.signals.into_iter().map(|signal| view! {
                    <li>
                        <span>{signal_label(locale, &signal.kind)}</span>
                        <span>{signal.score_percent.map_or(locale.text("not enough data", "dados insuficientes").to_owned(),
                            |value| format!("{value}%"))}</span>
                        <small>{format!("{} {}%", locale.text("weight", "peso"), signal.weight)}</small>
                    </li>
                }).collect_view()}</ul>
                <a href=format!("/{code}/readiness")>{locale.text("How readiness is estimated", "Como a previsão é calculada")}</a>
            </section>
        }
    });
    let matrix = view! {
        <section class="stat-panel stat-wide" aria-labelledby="stat-domains">
            <h3 id="stat-domains">{locale.text("Domain matrix", "Matriz de domínios")}</h3>
            <table class="stat-table stat-matrix">
                <thead><tr>
                    <th scope="col">{locale.text("Domain", "Domínio")}</th>
                    <th scope="col">{locale.text("Weight", "Peso")}</th>
                    <th scope="col">{locale.text("Tasks", "Tarefas")}</th>
                    <th scope="col">{locale.text("Accuracy", "Acerto")}</th>
                    <th scope="col">{locale.text("Recent weeks", "Últimas semanas")}</th>
                    <th scope="col">{locale.text("Status", "Situação")}</th>
                </tr></thead>
                <tbody>{domains.into_iter().map(|row| {
                    let status = domain_status(row.tasks, row.accuracy_bps);
                    let class = match status {
                        DomainStatus::Ready => "ready",
                        DomainStatus::InProgress => "progress",
                        DomainStatus::Priority => "priority",
                        DomainStatus::NoData => "none",
                    };
                    view! {
                        <tr>
                            <th scope="row">{row.title}</th>
                            <td>{row.weight.map_or("—".to_owned(), |weight| format!("{weight}%"))}</td>
                            <td>{row.tasks}</td>
                            <td>{percent(row.accuracy_bps).map_or("—".to_owned(), |value| format!("{value}%"))}</td>
                            <td>{sparkline(&row.weeks)}</td>
                            <td><span class="stat-status" data-status=class>{status_label(locale, status)}</span></td>
                        </tr>
                    }
                }).collect_view()}</tbody>
            </table>
        </section>
    };
    let mistakes = view! {
        <section class="stat-panel" aria-labelledby="stat-mistakes">
            <h3 id="stat-mistakes">{locale.text("Most frequent mistakes", "Erros mais frequentes")}</h3>
            {if mistakes.is_empty() {
                view! { <p class="stat-note">{locale.text("No mistakes saved in this period.", "Nenhum erro registrado no período.")}</p> }.into_any()
            } else {
                view! { <ol class="stat-mistakes">{mistakes.into_iter().map(|mistake| view! {
                    <li><span>{category_label(locale, &mistake.category)}</span><strong>{mistake.count}</strong></li>
                }).collect_view()}</ol> }.into_any()
            }}
            <a href=format!("/{code}/mistakes")>{locale.text("Open the error notebook", "Abrir o caderno de erros")}</a>
        </section>
    };
    let most_due = reviews.forecast.iter().copied().max().unwrap_or(0).max(1) as f64;
    let forecast = view! {
        <section class="stat-panel" aria-labelledby="stat-forecast">
            <h3 id="stat-forecast">{locale.text("Reviews due · 14 days", "Revisões previstas · 14 dias")}</h3>
            <ol class="stat-forecast" aria-label=locale.text("Cards due per day", "Cartões por dia")>
                {reviews.forecast.iter().enumerate().map(|(day, due)| {
                    let label = match day {
                        0 => locale.text("today", "hoje").to_owned(),
                        day => format!("+{day} {}", locale.text("d", "d")),
                    };
                    view! {
                        <li style=format!("--due:{:.2}", *due as f64 / most_due)>
                            <span class="stat-due-bar" aria-hidden="true"></span>
                            <span class="stat-due-count">{*due}</span>
                            <small>{label}</small>
                        </li>
                    }
                }).collect_view()}
            </ol>
            <dl class="stat-review-facts">
                <div><dt>{locale.text("Retention", "Retenção")}</dt>
                    <dd>{retention.map_or("—".to_owned(), |value| format!("{value}%"))}</dd></div>
                <div><dt>{locale.text("Average interval", "Intervalo médio")}</dt>
                    <dd>{reviews.average_interval_tenths.map_or("—".to_owned(), |tenths| format!("{}.{} {}",
                        tenths / 10, tenths % 10, locale.text("days", "dias")))}</dd></div>
                <div><dt>{locale.text("Mature cards", "Cartões maduros")}</dt><dd>{reviews.mature}</dd></div>
            </dl>
            <a href=format!("/{code}/reviews")>{locale.text("Open reviews", "Abrir revisão")}</a>
        </section>
    };
    view! {
        <section class="statistics" aria-labelledby="statistics-title">
            <div class="dashboard-section-heading">
                <h2 id="statistics-title">{locale.text("Program indicators", "Indicadores do programa")}</h2>
                <a class="stat-export" href=export download="">{locale.text("Export CSV", "Exportar CSV")}</a>
            </div>
            {tiles}
            <section class="stat-panel stat-weekly" aria-labelledby="stat-weekly">
                <h3 id="stat-weekly">{locale.text("Study hours and accuracy per week", "Horas de estudo e acerto por semana")}</h3>
                {weekly_chart(locale, &weeks)}
            </section>
            {readiness}
            {matrix}
            {mistakes}
            {forecast}
        </section>
    }
    .into_any()
}

/// One CSV field: quoted when needed, and never read as a spreadsheet formula.
fn csv_field(value: &str) -> String {
    let value = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value.to_owned()
    };
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value
    }
}

/// The statistics as `section,item,metric,value` rows.
pub fn export_csv(locale: Locale, statistics: &Statistics) -> String {
    let mut rows: Vec<[String; 4]> = Vec::new();
    let mut push = |section: &str, item: &str, metric: &str, value: String| {
        rows.push([
            section.to_owned(),
            item.to_owned(),
            metric.to_owned(),
            value,
        ]);
    };
    let optional = |value: Option<u32>| value.map_or(String::new(), |value| value.to_string());
    let days = statistics.window_days.to_string();
    push(
        "summary",
        &days,
        "tasks_solved",
        statistics.tasks.current.solved.to_string(),
    );
    push(
        "summary",
        &days,
        "accuracy_percent",
        optional(percent(statistics.tasks.current.accuracy_bps)),
    );
    push(
        "summary",
        &days,
        "previous_tasks_solved",
        statistics.tasks.previous.solved.to_string(),
    );
    push(
        "summary",
        &days,
        "previous_accuracy_percent",
        optional(percent(statistics.tasks.previous.accuracy_bps)),
    );
    push(
        "summary",
        &days,
        "theoretical_exams",
        statistics.exams.theory.to_string(),
    );
    push(
        "summary",
        &days,
        "practical_exams",
        statistics.exams.practical.to_string(),
    );
    push(
        "summary",
        &days,
        "cards_reviewed",
        statistics.reviews.reviews.to_string(),
    );
    push(
        "summary",
        &days,
        "retention_percent",
        optional(percent(retention_bps(
            statistics.reviews.reviews,
            statistics.reviews.again,
        ))),
    );
    push(
        "summary",
        &days,
        "mature_cards",
        statistics.reviews.mature.to_string(),
    );
    push(
        "summary",
        &days,
        "highlights",
        statistics.writing.highlights.to_string(),
    );
    push(
        "summary",
        &days,
        "highlights_as_flashcards",
        statistics.writing.highlight_cards.to_string(),
    );
    push(
        "summary",
        &days,
        "notes",
        statistics.writing.notes.to_string(),
    );
    if let Some(readiness) = &statistics.readiness {
        push(
            "readiness",
            "index",
            "percent",
            readiness
                .percent
                .map_or(String::new(), |value| value.to_string()),
        );
    }
    for week in &statistics.weeks {
        push(
            "week",
            &week.week,
            "study_seconds",
            week.seconds.to_string(),
        );
        push("week", &week.week, "tasks", week.tasks.to_string());
        push(
            "week",
            &week.week,
            "accuracy_percent",
            optional(percent(week.accuracy_bps)),
        );
    }
    for domain in &statistics.domains {
        let status = domain_status(domain.tasks, domain.accuracy_bps);
        push(
            "domain",
            &domain.title,
            "weight_percent",
            optional(domain.weight),
        );
        push("domain", &domain.title, "tasks", domain.tasks.to_string());
        push(
            "domain",
            &domain.title,
            "accuracy_percent",
            optional(percent(domain.accuracy_bps)),
        );
        push(
            "domain",
            &domain.title,
            "status",
            status_label(locale, status).to_owned(),
        );
    }
    for mistake in &statistics.mistakes {
        push(
            "mistakes",
            &category_label(locale, &mistake.category),
            "count",
            mistake.count.to_string(),
        );
    }
    for (day, due) in statistics.reviews.forecast.iter().enumerate() {
        push(
            "forecast",
            &day.to_string(),
            "cards_due_in_days",
            due.to_string(),
        );
    }
    let mut csv = String::from("section,item,metric,value\r\n");
    for row in rows {
        csv.push_str(
            &row.iter()
                .map(|field| csv_field(field))
                .collect::<Vec<_>>()
                .join(","),
        );
        csv.push_str("\r\n");
    }
    csv
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    pub(crate) fn sample() -> Statistics {
        Statistics {
            window_days: 30,
            tasks: TaskWindow {
                current: TaskCount {
                    solved: 12,
                    accuracy_bps: Some(7_400),
                },
                previous: TaskCount {
                    solved: 8,
                    accuracy_bps: Some(6_800),
                },
            },
            exams: ExamCounts {
                theory: 3,
                practical: 2,
            },
            reviews: ReviewStats {
                reviews: 100,
                again: 9,
                mature: 21,
                average_interval_tenths: Some(94),
                forecast: vec![5, 3, 0, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 4],
            },
            writing: Writing {
                highlights: 10,
                highlight_cards: 4,
                notes: 2,
            },
            weeks: vec![
                Week {
                    week: "2026-11-23".into(),
                    seconds: 7_200,
                    tasks: 4,
                    accuracy_bps: Some(7_000),
                },
                Week {
                    week: "2026-11-30".into(),
                    seconds: 3_600,
                    tasks: 8,
                    accuracy_bps: None,
                },
            ],
            domains: vec![
                DomainRow {
                    domain: "storage".into(),
                    title: "Armazenamento".into(),
                    weight: Some(10),
                    tasks: 5,
                    accuracy_bps: Some(5_400),
                    weeks: vec![None, Some(5_000)],
                },
                DomainRow {
                    domain: "workloads".into(),
                    title: "Workloads".into(),
                    weight: Some(15),
                    tasks: 0,
                    accuracy_bps: None,
                    weeks: vec![None, None],
                },
            ],
            mistakes: vec![MistakeCount {
                category: "procedure".into(),
                count: 4,
            }],
            readiness: Some(Readiness {
                percent: Some(67),
                assessed: 9,
                total: 27,
                signals: vec![ReadinessSignal {
                    kind: "practice".into(),
                    weight: 40,
                    score_percent: Some(74),
                    contribution_percent: Some(30),
                }],
            }),
        }
    }

    #[test]
    fn csv_lists_every_section_and_neutralises_formulas() {
        let mut statistics = sample();
        statistics.domains[0].title = "=HYPERLINK(\"x\")".into();
        let csv = export_csv(Locale::English, &statistics);
        assert!(csv.starts_with("section,item,metric,value\r\n"));
        assert!(csv.contains("summary,30,tasks_solved,12\r\n"));
        assert!(csv.contains("summary,30,retention_percent,91\r\n"));
        assert!(csv.contains("readiness,index,percent,67\r\n"));
        assert!(csv.contains("week,2026-11-23,study_seconds,7200\r\n"));
        assert!(csv.contains("domain,\"'=HYPERLINK(\"\"x\"\")\",status,Priority\r\n"));
        assert!(csv.contains("mistakes,Procedure,count,4\r\n"));
        assert!(csv.contains("forecast,13,cards_due_in_days,4\r\n"));
    }

    #[test]
    fn statistics_show_counts_deltas_matrix_and_forecast() {
        let html = statistics_view(
            Locale::Portuguese,
            sample(),
            "/pt-BR/dashboard/export.csv?days=30".into(),
        )
        .to_html();
        assert!(!html.contains("<script"));
        assert!(html.contains("Tarefas resolvidas") && html.contains("<strong>12</strong>"));
        assert!(html.contains("+4 vs. período anterior"));
        assert!(html.contains("+6 pontos"));
        assert!(html.contains("2 práticos · 3 teóricos"));
        assert!(html.contains("retenção 91%"));
        assert!(html.contains("4 viraram flashcards"));
        assert!(html.contains("2.0 h") && html.contains("1.0 h"));
        assert!(html.contains("data-status=\"priority\"") && html.contains(">Prioridade</span>"));
        assert!(html.contains("data-status=\"none\"") && html.contains(">Sem dados</span>"));
        assert!(html.contains("Procedimento"));
        assert!(html.contains("9.4 dias"));
        assert!(html.contains("67%") && html.contains("Objetivos avaliados: 9 de 27"));
        assert!(html.contains("href=\"/pt-BR/dashboard/export.csv?days=30\""));
    }
}
