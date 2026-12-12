use super::Locale;
use learning_domain::recall_calibration::{
    BandCalibration, CohortCalibration, MIN_BAND_CARDS, MIN_BAND_REVIEWS, MIN_CARDS, MIN_REVIEWS,
    RecallCalibration,
};
use leptos::prelude::*;
use serde::Deserialize;

#[derive(Clone)]
pub struct Dashboard {
    pub scope: Option<String>,
    pub days: i32,
    pub query: String,
    pub data: Evidence,
    /// Statistics of the selected program; absent for all programs.
    pub statistics: Option<crate::statistics_view::Statistics>,
}

#[derive(Clone, Deserialize)]
pub struct Evidence {
    pub scopes: Vec<Scope>,
    pub practice: Scores,
    pub exam: Scores,
    pub practical: Scores,
    pub recall: RecallStats,
    #[serde(default)]
    pub recall_calibration: RecallCalibration,
    #[serde(default)]
    pub daily: Vec<DailyEvidence>,
    #[serde(default)]
    pub objectives: ObjectiveComparisons,
    pub recent: Vec<Recent>,
    pub recurring: Vec<Recurring>,
}

#[derive(Clone, Deserialize)]
pub struct Scope {
    pub program_id: String,
    pub version: String,
    pub title: String,
}

#[derive(Clone, Default, Deserialize)]
pub struct Scores {
    pub attempts: i64,
    pub earned: i64,
    pub possible: i64,
}

#[derive(Clone, Deserialize)]
pub struct DailyEvidence {
    pub date: String,
    pub practice: Scores,
    pub exam: Scores,
    pub practical: Scores,
    pub reviews: i64,
    pub again: i64,
}

#[derive(Clone, Default, Deserialize)]
pub struct ObjectiveComparisons {
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub rows: Vec<ObjectiveComparison>,
}

#[derive(Clone, Deserialize)]
pub struct ObjectiveComparison {
    pub program_id: String,
    pub version: String,
    pub program_title: String,
    pub objective_id: String,
    #[serde(default)]
    pub objective_title: Option<String>,
    pub kind: String,
    pub earlier: Scores,
    pub recent: Scores,
}

#[derive(Clone, Deserialize)]
pub struct RecallStats {
    pub reviews: i64,
    pub again: i64,
    pub due: i64,
}

#[derive(Clone, Deserialize)]
pub struct Recent {
    pub kind: String,
    pub id: String,
    pub locale: String,
    pub title: String,
    pub date: String,
    pub earned: i64,
    pub possible: i64,
}

#[derive(Clone, Deserialize)]
pub struct Recurring {
    pub kind: String,
    pub id: String,
    pub locale: String,
    pub title: String,
    pub date: String,
    pub objective: String,
    pub detail: Option<String>,
    pub ordinal: Option<i32>,
    pub misses: i64,
    pub attempts: i64,
}

fn source_href(kind: &str, id: &str, source_locale: &str) -> Option<String> {
    let locale = match source_locale {
        "en-US" => "en-US",
        "pt-BR" => "pt-BR",
        _ => return None,
    };
    let collection = match kind {
        "practice" => "assessments",
        "exam" => "exams",
        "lab" | "practical" => "labs",
        _ => return None,
    };
    Some(format!("/{locale}/{collection}/{id}"))
}

fn kind_label(locale: Locale, kind: &str) -> &'static str {
    match kind {
        "practice" => locale.text("Practice", "Prática"),
        "exam" => locale.text("Exam", "Simulado"),
        "lab" | "practical" => locale.text("Laboratory", "Laboratório"),
        "recall" => locale.text("Review", "Revisão"),
        _ => locale.text("Evidence", "Evidência"),
    }
}

fn score_block(locale: Locale, kind: &'static str, title: &'static str, scores: Scores) -> AnyView {
    let has_data = scores.attempts > 0 && scores.possible > 0 && scores.earned >= 0;
    view! {
        <article class="dashboard-metric" data-kind=kind>
            <h3>{title}</h3>
            {if has_data {
                view! { <>
                    <p class="dashboard-ratio"><strong>{scores.earned}</strong><span>{format!("/{}", scores.possible)}</span></p>
                    <label>{locale.text("Points earned", "Pontos obtidos")}
                        <progress value=scores.earned.min(scores.possible) max=scores.possible></progress>
                    </label>
                    <p class="dashboard-count">{format!("{}: {}", locale.text("Attempts", "Tentativas"), scores.attempts)}</p>
                </> }.into_any()
            } else {
                view! { <p class="dashboard-no-data">{locale.text(
                    "No data in this period.",
                    "Sem dados neste período.",
                )}</p> }.into_any()
            }}
        </article>
    }
    .into_any()
}

fn recall_block(locale: Locale, recall: RecallStats) -> AnyView {
    let has_data = recall.reviews > 0 || recall.due > 0;
    let retained = recall.reviews.saturating_sub(recall.again).max(0);
    view! {
        <article class="dashboard-metric" data-kind="recall">
            <h3>{locale.text("Recall", "Memorização")}</h3>
            {if has_data {
                view! { <>
                    <p class="dashboard-ratio"><strong>{recall.reviews}</strong><span>{locale.text(" reviews", " revisões")}</span></p>
                    {(recall.reviews > 0).then(|| view! {
                        <label>{locale.text("Reviews with recall", "Revisões com recordação")}
                            <progress value=retained max=recall.reviews></progress>
                        </label>
                    })}
                    <dl class="dashboard-recall-details">
                        <div><dt>{locale.text("Again", "Errei")}</dt><dd>{recall.again.max(0)}</dd></div>
                        <div><dt>{locale.text("Due", "Pendentes")}</dt><dd>{recall.due.max(0)}</dd></div>
                    </dl>
                    <a class="dashboard-metric-link" href=format!("/{}/reviews", locale.code())>
                        {locale.text("Daily reviews", "Revisões diárias")}
                    </a>
                </> }.into_any()
            } else {
                view! { <p class="dashboard-no-data">{locale.text(
                    "No data in this period.",
                    "Sem dados neste período.",
                )}</p> }.into_any()
            }}
        </article>
    }
    .into_any()
}

fn daily_points(locale: Locale, scores: &Scores) -> String {
    if scores.attempts <= 0 {
        return "—".into();
    }
    if scores.possible <= 0 || scores.earned < 0 {
        return locale.text("Unavailable", "Indisponível").into();
    }
    format!("{}/{}", scores.earned, scores.possible)
}

fn daily_signal(
    kind: &'static str,
    short_label: &'static str,
    accessible_label: &'static str,
    count: i64,
) -> AnyView {
    let count = count.max(0);
    let active = if count > 0 { "true" } else { "false" };
    view! {
        <span class="dashboard-day-signal" data-kind=kind data-attempts=count
            data-active=active>
            <span aria-hidden="true">{short_label}<b>{count}</b></span>
            <span class="dashboard-sr-only">{format!("{accessible_label}: {count}")}</span>
        </span>
    }
    .into_any()
}

fn daily_view(locale: Locale, daily: Vec<DailyEvidence>) -> AnyView {
    let has_activity = daily.iter().any(|day| {
        day.practice.attempts > 0
            || day.exam.attempts > 0
            || day.practical.attempts > 0
            || day.reviews > 0
            || day.again > 0
    });
    let exact_days = daily.clone();
    view! {
        <section class="dashboard-longitudinal dashboard-daily" data-testid="dashboard-daily"
            aria-labelledby="dashboard-daily-title">
            <div class="dashboard-section-heading">
                <div>
                    <h2 id="dashboard-daily-title">{locale.text(
                        "Daily observed activity",
                        "Atividade diária observada",
                    )}</h2>
                </div>
                <p>{locale.text(
                    "Dates use UTC. The first and last dates can contain partial days.",
                    "As datas usam UTC. A primeira e a última data podem conter dias parciais.",
                )}</p>
            </div>
            {if !has_activity {
                view! { <p class="dashboard-empty" role="status">{locale.text(
                    "No daily activity for these filters.",
                    "Nenhuma atividade diária para estes filtros.",
                )}</p> }.into_any()
            } else {
                view! { <>
                    <div class="dashboard-timeline-legend" aria-hidden="true">
                        <span data-kind="practice">{locale.text("Practice", "Prática")}</span>
                        <span data-kind="exam">{locale.text("Exam", "Simulado")}</span>
                        <span data-kind="lab">{locale.text("Lab", "Laboratório")}</span>
                        <span data-kind="review">{locale.text("Reviews", "Revisões")}</span>
                        <span data-kind="again">{locale.text("Again", "Errei")}</span>
                    </div>
                    <p class="dashboard-timeline-hint">{locale.text(
                        "Newest dates are at the right.",
                        "As datas mais recentes estão à direita.",
                    )}</p>
                    <div class="dashboard-timeline-scroll" role="region" tabindex="0"
                        aria-label=locale.text(
                            "Scrollable daily activity timeline. Newest dates are at the right.",
                            "Linha do tempo rolável da atividade diária. As datas mais recentes estão à direita.",
                        )>
                        <ol class="dashboard-timeline" aria-label=locale.text(
                            "Daily observed activity timeline",
                            "Linha do tempo da atividade diária observada",
                        )>
                            {daily.into_iter().map(|day| {
                                let short_date = day.date.get(5..).unwrap_or(&day.date).to_owned();
                                let datetime = day.date.clone();
                                view! { <li data-date=day.date>
                                    <time datetime=datetime>{short_date}</time>
                                    <div class="dashboard-day-signals">
                                        {daily_signal("practice", "P", locale.text("Practice attempts", "Tentativas de prática"), day.practice.attempts)}
                                        {daily_signal("exam", "E", locale.text("Exam attempts", "Tentativas de simulado"), day.exam.attempts)}
                                        {daily_signal("lab", "L", locale.text("Laboratory attempts", "Tentativas de laboratório"), day.practical.attempts)}
                                        {daily_signal("review", "R", locale.text("Reviews", "Revisões"), day.reviews)}
                                        {daily_signal("again", "A", locale.text("Again ratings", "Avaliações Errei"), day.again)}
                                    </div>
                                </li> }
                            }).collect_view()}
                        </ol>
                    </div>
                    <details class="dashboard-daily-details">
                        <summary>{locale.text("View exact daily results", "Ver resultados diários exatos")}</summary>
                        <div class="dashboard-table-scroll" role="region" tabindex="0"
                            aria-label=locale.text(
                                "Scrollable exact daily results table",
                                "Tabela rolável de resultados diários exatos",
                            )>
                            <table data-testid="dashboard-daily-table">
                                <caption>{locale.text(
                                    "Exact attempts, points, and review ratings by UTC date",
                                    "Tentativas, pontos e avaliações de revisão exatas por data UTC",
                                )}</caption>
                                <thead><tr>
                                    <th scope="col">{locale.text("UTC date", "Data UTC")}</th>
                                    <th scope="col">{locale.text("Practice attempts", "Tentativas de prática")}</th>
                                    <th scope="col">{locale.text("Practice points", "Pontos de prática")}</th>
                                    <th scope="col">{locale.text("Exam attempts", "Tentativas de simulado")}</th>
                                    <th scope="col">{locale.text("Exam points", "Pontos de simulado")}</th>
                                    <th scope="col">{locale.text("Lab attempts", "Tentativas de laboratório")}</th>
                                    <th scope="col">{locale.text("Lab points", "Pontos de laboratório")}</th>
                                    <th scope="col">{locale.text("Reviews", "Revisões")}</th>
                                    <th scope="col">{locale.text("Again ratings", "Avaliações Errei")}</th>
                                </tr></thead>
                                <tbody>{exact_days.into_iter().map(|day| {
                                    let date = day.date.clone();
                                    let datetime = date.clone();
                                    let practice_points = daily_points(locale, &day.practice);
                                    let exam_points = daily_points(locale, &day.exam);
                                    let practical_points = daily_points(locale, &day.practical);
                                    view! { <tr data-date=day.date>
                                        <th scope="row"><time datetime=datetime>{date}</time></th>
                                        <td>{day.practice.attempts.max(0)}</td><td>{practice_points}</td>
                                        <td>{day.exam.attempts.max(0)}</td><td>{exam_points}</td>
                                        <td>{day.practical.attempts.max(0)}</td><td>{practical_points}</td>
                                        <td>{day.reviews.max(0)}</td><td>{day.again.max(0)}</td>
                                    </tr> }
                                }).collect_view()}</tbody>
                            </table>
                        </div>
                    </details>
                </> }.into_any()
            }}
        </section>
    }
    .into_any()
}

fn objective_score(locale: Locale, scores: Scores) -> AnyView {
    let attempts = scores.attempts.max(0);
    let attempts_label = if attempts == 1 {
        locale
            .text("1 observed result", "1 resultado observado")
            .to_owned()
    } else {
        format!(
            "{} {}",
            attempts,
            locale.text("observed results", "resultados observados")
        )
    };
    let score = if attempts == 0 {
        view! { <span class="dashboard-objective-missing">{locale.text(
            "No observed results",
            "Sem resultados observados",
        )}</span> }
        .into_any()
    } else if scores.possible == 0 {
        view! { <span class="dashboard-objective-missing">{locale.text(
            "Score unavailable — no possible points",
            "Pontuação indisponível — sem pontos possíveis",
        )}</span> }
        .into_any()
    } else if scores.possible < 0 || scores.earned < 0 {
        view! { <span class="dashboard-objective-missing">{locale.text(
            "Score unavailable",
            "Pontuação indisponível",
        )}</span> }
        .into_any()
    } else {
        let percentage = ((i128::from(scores.earned) * 100) + i128::from(scores.possible / 2))
            / i128::from(scores.possible);
        view! { <strong>{format!(
            "{}/{} ({}%)",
            scores.earned, scores.possible, percentage,
        )}</strong> }
        .into_any()
    };
    view! {
        <div class="dashboard-objective-score">
            {score}
            <span>{attempts_label}</span>
        </div>
    }
    .into_any()
}

fn objectives_view(locale: Locale, objectives: ObjectiveComparisons) -> AnyView {
    let shown = objectives.rows.len() as i64;
    let total = objectives.total.max(shown).max(0);
    let count_label = format!(
        "{} {} {} {} {}",
        locale.text("Showing", "Mostrando"),
        shown,
        locale.text("of", "de"),
        total,
        locale.text("comparisons", "comparações"),
    );
    view! {
        <section class="dashboard-longitudinal dashboard-objectives"
            data-testid="dashboard-objectives" aria-labelledby="dashboard-objectives-title">
            <div class="dashboard-section-heading">
                <div>
                    <h2 id="dashboard-objectives-title">{locale.text(
                        "Observed objective results",
                        "Resultados observados por objetivo",
                    )}</h2>
                    <p class="dashboard-section-kicker">{count_label}</p>
                </div>
                <p>{locale.text(
                    "Compare earned and possible points and the number of results in both halves of the selected period.",
                    "Compare os pontos obtidos, os pontos possíveis e o número de resultados nas duas metades do período selecionado.",
                )}</p>
            </div>
            {if objectives.rows.is_empty() {
                view! { <p class="dashboard-empty" role="status">{locale.text(
                    "No objective results for these filters.",
                    "Nenhum resultado por objetivo para estes filtros.",
                )}</p> }.into_any()
            } else {
                view! {
                    <ol class="dashboard-objective-list" data-testid="dashboard-objective-list">
                        {objectives.rows.into_iter().map(|item| {
                            let title = item.objective_title.as_deref()
                                .map(str::trim)
                                .filter(|title| !title.is_empty())
                                .unwrap_or(&item.objective_id)
                                .to_owned();
                            let show_id = title != item.objective_id;
                            let kind = item.kind.clone();
                            let program_id = item.program_id.clone();
                            let version = item.version.clone();
                            let version_label = version.clone();
                            let objective_id = item.objective_id.clone();
                            let objective_id_label = show_id.then(|| objective_id.clone());
                            let kind_text = kind_label(locale, &item.kind);
                            view! { <li data-objective-id=objective_id
                                data-kind=kind data-program-id=program_id data-version=version>
                                <div class="dashboard-objective-identity">
                                    <span class="dashboard-kind-label">{kind_text}</span>
                                    <h3>{title}</h3>
                                    {objective_id_label.map(|id| view! { <code>{id}</code> })}
                                    <p>{item.program_title}<span aria-hidden="true">" · "</span><span>{version_label}</span></p>
                                </div>
                                <div class="dashboard-objective-periods">
                                    <div>
                                        <h4>{locale.text("Earlier half", "Metade anterior")}</h4>
                                        {objective_score(locale, item.earlier)}
                                    </div>
                                    <div>
                                        <h4>{locale.text("Recent half", "Metade recente")}</h4>
                                        {objective_score(locale, item.recent)}
                                    </div>
                                </div>
                            </li> }
                        }).collect_view()}
                    </ol>
                }.into_any()
            }}
        </section>
    }
    .into_any()
}

fn format_bps(locale: Locale, bps: u16) -> String {
    let whole = bps / 100;
    let fraction = bps % 100;
    let decimal = locale.text(".", ",");
    match fraction {
        0 => format!("{whole}%"),
        value if value % 10 == 0 => format!("{whole}{decimal}{}%", value / 10),
        value => format!("{whole}{decimal}{value:02}%"),
    }
}

fn format_brier(locale: Locale, milli: u16) -> String {
    format!(
        "{}{}{:03}",
        milli / 1_000,
        locale.text(".", ","),
        milli % 1_000
    )
}

fn band_label(locale: Locale, decile: u8) -> String {
    let start = u16::from(decile) * 10;
    let range = if decile == 9 {
        "90%–100%".to_owned()
    } else {
        format!("{start}%–<{}%", start + 10)
    };
    format!("{range} {}", locale.text("predicted", "previsto"))
}

fn localized_count(
    locale: Locale,
    count: u64,
    singular_en: &'static str,
    plural_en: &'static str,
    singular_pt: &'static str,
    plural_pt: &'static str,
) -> String {
    let noun = if count == 1 {
        locale.text(singular_en, singular_pt)
    } else {
        locale.text(plural_en, plural_pt)
    };
    format!("{count} {noun}")
}

fn calibration_value(locale: Locale, value: Option<u16>) -> AnyView {
    value.map_or_else(
        || {
            view! { <span class="dashboard-calibration-missing">{locale.text(
                "Not enough data",
                "Dados insuficientes",
            )}</span> }
            .into_any()
        },
        |bps| format_bps(locale, bps).into_any(),
    )
}

fn calibration_band_table(
    locale: Locale,
    cohort_index: usize,
    bands: Vec<BandCalibration>,
) -> Option<AnyView> {
    let bands = bands
        .into_iter()
        .filter(|band| band.reviews > 0 || band.cards > 0)
        .collect::<Vec<_>>();
    if bands.is_empty() {
        return None;
    }
    let guidance_id = format!("dashboard-calibration-band-guidance-{}", cohort_index + 1);
    let table_description = guidance_id.clone();
    let guidance = format!(
        "{} {} {} {} {} {} {} {} {}.",
        locale.text(
            "After a model revision reaches",
            "Depois que uma revisão do modelo atingir",
        ),
        MIN_REVIEWS,
        locale.text("reviews across", "revisões em"),
        MIN_CARDS,
        locale.text(
            "cards, band means appear with at least",
            "cartões, as médias da faixa aparecem com pelo menos",
        ),
        MIN_BAND_REVIEWS,
        locale.text("reviews across", "revisões em"),
        MIN_BAND_CARDS,
        locale.text("cards", "cartões"),
    );

    Some(
        view! {
            <>
                <p id=guidance_id class="dashboard-calibration-band-guidance">{guidance}</p>
                <div class="dashboard-calibration-table-scroll" role="region" tabindex="0"
                    aria-label=locale.text(
                        "Recall calibration by prediction band",
                        "Calibração da recordação por faixa de previsão",
                    )>
                    <table data-testid="dashboard-calibration-band-table"
                        aria-describedby=table_description>
                        <caption class="dashboard-sr-only">{locale.text(
                            "Recall calibration by prediction band",
                            "Calibração da recordação por faixa de previsão",
                        )}</caption>
                        <thead>
                            <tr>
                                <th scope="col">{locale.text("Prediction band", "Faixa de previsão")}</th>
                                <th scope="col">{locale.text("Reviews", "Revisões")}</th>
                                <th scope="col">{locale.text("Cards", "Cartões")}</th>
                                <th scope="col">{locale.text("Recalled", "Recordadas")}</th>
                                <th scope="col">{locale.text("Mean prediction", "Previsão média")}</th>
                                <th scope="col">{locale.text("Observed recall", "Recordação observada")}</th>
                            </tr>
                        </thead>
                        <tbody>
                            {bands.into_iter().map(|band| {
                                let predicted_bps = band.predicted_bps;
                                let observed_bps = band.observed_bps;
                                view! {
                                    <tr data-decile=band.decile data-reviews=band.reviews
                                        data-cards=band.cards data-predicted-bps=predicted_bps
                                        data-observed-bps=observed_bps>
                                        <th scope="row">{band_label(locale, band.decile)}</th>
                                        <td>{band.reviews}</td>
                                        <td>{band.cards}</td>
                                        <td>{band.recalled}</td>
                                        <td>{calibration_value(locale, predicted_bps)}</td>
                                        <td>{calibration_value(locale, observed_bps)}</td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table>
                </div>
            </>
        }
        .into_any(),
    )
}

fn calibration_cohort_view(locale: Locale, index: usize, cohort: CohortCalibration) -> AnyView {
    let CohortCalibration {
        scheduler,
        parameters_sha256,
        reviews,
        cards,
        observed_bps,
        predicted_bps,
        brier_milli,
        bands,
    } = cohort;
    let scheduler_attr = scheduler.clone();
    let parameters_attr = parameters_sha256.clone();
    let parameters_title = parameters_sha256.clone();
    let short_hash = parameters_sha256
        .get(..8)
        .unwrap_or(&parameters_sha256)
        .to_owned();
    let revision_label = format!(
        "{} {:02}",
        locale.text("Model revision", "Revisão do modelo"),
        index + 1
    );
    let band_table = calibration_band_table(locale, index, bands);
    let has_means = observed_bps.is_some() && predicted_bps.is_some() && brier_milli.is_some();

    view! {
        <li class="dashboard-calibration-cohort"
            data-testid="dashboard-calibration-cohort"
            data-scheduler=scheduler_attr
            data-parameters-sha256=parameters_attr
            data-reviews=reviews
            data-cards=cards
            data-predicted-bps=predicted_bps
            data-observed-bps=observed_bps
            data-brier-milli=brier_milli>
            <header>
                <div>
                    <p>"FSRS"</p>
                    <h3>{revision_label}</h3>
                </div>
                <p class="dashboard-calibration-provenance">
                    <span>{scheduler}</span><span aria-hidden="true">" · "</span>
                    {locale.text("Parameters", "Parâmetros")}" "
                    <code title=parameters_title>{short_hash}"…"</code>
                </p>
            </header>
            <dl class="dashboard-calibration-means">
                <div>
                    <dt>{locale.text("Observed recall", "Recordação observada")}</dt>
                    <dd>{calibration_value(locale, observed_bps)}</dd>
                </div>
                <div>
                    <dt>{locale.text("Predicted recall", "Recordação prevista")}</dt>
                    <dd>{calibration_value(locale, predicted_bps)}</dd>
                </div>
                <div>
                    <dt>{locale.text("Brier error", "Erro de Brier")}</dt>
                    <dd>{brier_milli.map_or_else(
                        || view! { <span class="dashboard-calibration-missing">{locale.text(
                            "Not enough data",
                            "Dados insuficientes",
                        )}</span> }.into_any(),
                        |value| format_brier(locale, value).into_any(),
                    )}</dd>
                </div>
            </dl>
            <p class="dashboard-calibration-counts">{format!(
                "{} · {}",
                localized_count(locale, reviews, "review", "reviews", "revisão", "revisões"),
                localized_count(locale, cards, "card", "cards", "cartão", "cartões"),
            )}</p>
            {(!has_means).then(|| view! {
                <p class="dashboard-calibration-limited" role="status">{format!(
                    "{} {} {} {} {}.",
                    locale.text(
                        "Cohort means need at least",
                        "As médias do grupo exigem pelo menos",
                    ),
                    MIN_REVIEWS,
                    locale.text("reviews across", "revisões em"),
                    MIN_CARDS,
                    locale.text("cards", "cartões"),
                )}</p>
            })}
            {band_table}
        </li>
    }
    .into_any()
}

fn recall_calibration_view(locale: Locale, calibration: RecallCalibration) -> AnyView {
    let RecallCalibration {
        total_reviews,
        total_cohorts,
        cohorts,
    } = calibration;
    let has_data = total_reviews > 0 && !cohorts.is_empty();
    let visible_cohorts = cohorts.len() as u64;
    let has_hidden_cohorts = visible_cohorts < total_cohorts;
    let total_review_count = localized_count(
        locale,
        total_reviews,
        "review",
        "reviews",
        "revisão",
        "revisões",
    );
    let total_cohort_count = localized_count(
        locale,
        total_cohorts,
        "model revision",
        "model revisions",
        "revisão do modelo",
        "revisões do modelo",
    );
    let visible_cohort_count = localized_count(
        locale,
        visible_cohorts,
        "model revision",
        "model revisions",
        "revisão do modelo",
        "revisões do modelo",
    );
    let latest_label = if visible_cohorts == 1 {
        locale.text("the latest of", "a mais recente de")
    } else {
        locale.text("the latest of", "as mais recentes de")
    };

    view! {
        <section class="dashboard-longitudinal dashboard-recall-calibration"
            data-testid="dashboard-recall-calibration"
            aria-labelledby="dashboard-recall-calibration-title">
            <div class="dashboard-section-heading">
                <div>
                    <h2 id="dashboard-recall-calibration-title">{locale.text(
                        "Recall calibration",
                        "Calibração da recordação",
                    )}</h2>
                    <p class="dashboard-section-kicker">{format!(
                        "{total_review_count} · {total_cohort_count}",
                    )}</p>
                </div>
                <p>{locale.text(
                    "Compare each FSRS prediction made before a review with the learner’s self-rated recall afterward.",
                    "Compare cada previsão do FSRS feita antes da revisão com a recordação autoavaliada depois dela.",
                )}</p>
            </div>
            {if has_data {
                view! {
                    <>
                        <p class="dashboard-calibration-guide">{locale.text(
                            "Band rows compare predicted and observed recall among similar predictions. Brier error runs from 0 to 1; lower means smaller prediction errors.",
                            "As faixas comparam a recordação prevista e observada entre previsões semelhantes. O erro de Brier vai de 0 a 1; quanto menor, menores os erros de previsão.",
                        )}</p>
                        {has_hidden_cohorts.then(|| view! {
                            <p class="dashboard-calibration-truncated" role="note">{format!(
                                "{} {}, {} {}.",
                                locale.text("Showing", "Mostrando"),
                                visible_cohort_count,
                                latest_label,
                                total_cohort_count,
                            )}</p>
                        })}
                        <ol class="dashboard-calibration-cohorts">
                            {cohorts.into_iter().enumerate().map(|(index, cohort)| {
                                calibration_cohort_view(locale, index, cohort)
                            }).collect_view()}
                        </ol>
                    </>
                }
                .into_any()
            } else {
                view! {
                    <p class="dashboard-calibration-empty" role="status">{locale.text(
                        "No reviews with a pre-review prediction are available for these filters yet.",
                        "Ainda não há revisões com previsão anterior à revisão para estes filtros.",
                    )}</p>
                }
                .into_any()
            }}
        </section>
    }
    .into_any()
}

fn recent_view(locale: Locale, recent: Vec<Recent>) -> AnyView {
    view! {
        <section class="dashboard-ledger" aria-labelledby="dashboard-recent-title">
            <div class="dashboard-section-heading">
                <h2 id="dashboard-recent-title">{locale.text("Recent results", "Resultados recentes")}</h2>
                <p>{locale.text("Newest assessed activity first.", "Atividades avaliadas mais recentes primeiro.")}</p>
            </div>
            {if recent.is_empty() {
                view! { <p class="dashboard-empty" role="status">{locale.text(
                    "No recent results for these filters.",
                    "Nenhum resultado recente para estes filtros.",
                )}</p> }.into_any()
            } else {
                view! { <ol class="dashboard-result-list">{recent.into_iter().map(|item| {
                    let href = source_href(&item.kind, &item.id, &item.locale);
                    let label = kind_label(locale, &item.kind);
                    let score = (item.possible > 0 && item.earned >= 0)
                        .then(|| format!("{}/{}", item.earned, item.possible));
                    let datetime = item.date.clone();
                    let date = item.date;
                    view! { <li>
                        <div class="dashboard-result-title">
                            <span>{label}</span>
                            <h3>{href.map(|href| view! { <a href=href>{item.title.clone()}</a> }.into_any())
                                .unwrap_or_else(|| view! { <span>{item.title}</span> }.into_any())}</h3>
                        </div>
                        <div class="dashboard-result-meta">
                            <time datetime=datetime>{date}</time>
                            {score.map(|score| view! { <strong>{score}</strong> }.into_any())
                                .unwrap_or_else(|| view! { <span>{locale.text("No data", "Sem dados")}</span> }.into_any())}
                        </div>
                    </li> }
                }).collect_view()}</ol> }.into_any()
            }}
        </section>
    }
    .into_any()
}

fn recurring_view(locale: Locale, recurring: Vec<Recurring>) -> AnyView {
    view! {
        <section class="dashboard-ledger recurring" aria-labelledby="dashboard-recurring-title">
            <div class="dashboard-section-heading">
                <h2 id="dashboard-recurring-title">{locale.text("Recurring mistakes", "Erros recorrentes")}</h2>
                <p>{locale.text(
                    "Questions and criteria missed more than once in this period.",
                    "Questões e critérios com erros repetidos neste período.",
                )}</p>
            </div>
            {if recurring.is_empty() {
                view! { <p class="dashboard-empty" role="status">{locale.text(
                    "No recurring mistakes for these filters.",
                    "Nenhum erro recorrente para estes filtros.",
                )}</p> }.into_any()
            } else {
                view! { <ol class="dashboard-recurring-list">{recurring.into_iter().map(|item| {
                    let href = source_href(&item.kind, &item.id, &item.locale);
                    let label = kind_label(locale, &item.kind);
                    let measured = item.attempts > 0 && item.misses >= 0;
                    let marker = item.ordinal.map(|ordinal| {
                        let noun = if matches!(item.kind.as_str(), "lab" | "practical") {
                            locale.text("Criterion", "Critério")
                        } else {
                            locale.text("Question", "Questão")
                        };
                        format!("{noun} {ordinal}")
                    });
                    let datetime = item.date.clone();
                    let date = item.date;
                    view! { <li>
                        <div class="dashboard-recurring-copy">
                            <span>{label}</span>
                            <h3>{href.map(|href| view! { <a href=href>{item.title.clone()}</a> }.into_any())
                                .unwrap_or_else(|| view! { <span>{item.title}</span> }.into_any())}</h3>
                            <p>{item.objective}</p>
                            {item.detail.filter(|detail| !detail.is_empty()).map(|detail| view! {
                                <code>{detail}</code>
                            })}
                        </div>
                        <div class="dashboard-recurring-measure">
                            {marker.map(|marker| view! { <span>{marker}</span> })}
                            {if measured {
                                view! { <>
                                    <strong>{format!("{} {} {}", item.misses, locale.text("of", "de"), item.attempts)}</strong>
                                    <progress aria-label=locale.text("Misses across attempts", "Erros entre tentativas")
                                        value=item.misses.min(item.attempts) max=item.attempts></progress>
                                </> }.into_any()
                            } else {
                                view! { <span>{locale.text("No data", "Sem dados")}</span> }.into_any()
                            }}
                            <time datetime=datetime>{date}</time>
                        </div>
                    </li> }
                }).collect_view()}</ol> }.into_any()
            }}
        </section>
    }
    .into_any()
}

#[component]
pub fn DashboardScreen(locale: Locale, dashboard: Dashboard) -> AnyView {
    let Dashboard {
        scope,
        days,
        query,
        data,
        statistics,
    } = dashboard;
    let statistics = statistics.map(|statistics| {
        crate::statistics_view::statistics_view(
            locale,
            statistics,
            format!("/{}/dashboard/export.csv{query}", locale.code()),
        )
    });
    let Evidence {
        scopes,
        practice,
        exam,
        practical,
        recall,
        recall_calibration,
        daily,
        objectives,
        recent,
        recurring,
    } = data;
    let selected_scope = scope.clone();
    let period_label = match days {
        7 => locale.text("Last 7 days", "Últimos 7 dias"),
        90 => locale.text("Last 90 days", "Últimos 90 dias"),
        _ => locale.text("Last 30 days", "Últimos 30 dias"),
    };
    let practice_block = score_block(
        locale,
        "practice",
        locale.text("Theoretical practice", "Prática teórica"),
        practice,
    );
    let exam_block = score_block(
        locale,
        "exam",
        locale.text("Practice exams", "Simulados"),
        exam,
    );
    let practical_block = score_block(
        locale,
        "practical",
        locale.text("Laboratories", "Laboratórios"),
        practical,
    );
    let recall_metric = recall_block(locale, recall);
    let recall_calibration = recall_calibration_view(locale, recall_calibration);
    let daily = daily_view(locale, daily);
    let objectives = objectives_view(locale, objectives);
    let recent = recent_view(locale, recent);
    let recurring = recurring_view(locale, recurring);

    let code = locale.code();
    let encode = |value: &str| {
        let mut out = String::new();
        for byte in value.bytes() {
            if byte.is_ascii_alphanumeric() || b"-_.".contains(&byte) {
                out.push(byte as char);
            } else {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
        out
    };
    let address = |scope: Option<&str>, days: i32| match scope {
        Some(scope) => format!("/{code}/dashboard?days={days}&scope={}", encode(scope)),
        None => format!("/{code}/dashboard?days={days}&scope="),
    };
    let scope_title = scopes
        .iter()
        .find(|item| {
            selected_scope.as_deref()
                == Some(format!("{}:{}", item.program_id, item.version).as_str())
        })
        .map(|item| item.title.clone());
    let subtitle = format!(
        "{} · {}",
        scope_title
            .clone()
            .unwrap_or_else(|| locale.text("All programs", "Todos os programas").to_owned()),
        period_label.to_lowercase()
    );
    let program_chips = std::iter::once((None, locale.text("All", "Todos").to_owned()))
        .chain(scopes.iter().map(|item| {
            (
                Some(format!("{}:{}", item.program_id, item.version)),
                format!("{} {}", item.title, item.version),
            )
        }))
        .map(|(value, label)| {
            let current = value == selected_scope;
            view! {
                <a class="chip" href=address(value.as_deref(), days) aria-current=current.then_some("true")>{label}</a>
            }
        })
        .collect_view();
    let period_chips = [
        (7, locale.text("7 days", "7 dias")),
        (30, locale.text("30 days", "30 dias")),
        (90, locale.text("90 days", "90 dias")),
    ]
    .into_iter()
    .map(|(value, label)| {
        view! {
            <a class="chip" href=address(selected_scope.as_deref(), value) aria-current=(value == days).then_some("true")>{label}</a>
        }
    })
    .collect_view();

    view! {
        <article class="dashboard-sheet page">
            <header class="dashboard-heading page-heading">
                <div>
                    <h1>{locale.text("Statistics", "Estatísticas")}</h1>
                    <p>{subtitle}" · "<a href=format!("/{code}/study-plan")>
                        {locale.text("Study plan", "Plano de estudos")}</a>" · "
                        <a href=format!("/{code}/readiness")>
                            {locale.text("Examination readiness", "Preparo para a prova")}
                        </a>
                    </p>
                </div>
            </header>
            <div class="dashboard-filters">
                <nav class="chips" aria-label=locale.text("Program and curriculum", "Programa e currículo")>{program_chips}</nav>
                <nav class="chips" aria-label=locale.text("Period", "Período")>{period_chips}</nav>
            </div>
            {statistics}
            <section class="dashboard-evidence" aria-labelledby="dashboard-evidence-title">
                <div class="dashboard-section-heading">
                    <h2 id="dashboard-evidence-title">{locale.text("Evidence summary", "Resumo de evidências")}</h2>
                    <p>{locale.text("Points and review activity in the selected period.", "Pontos e revisões no período selecionado.")}</p>
                </div>
                <div class="dashboard-metrics">{practice_block}{exam_block}{practical_block}{recall_metric}</div>
            </section>
            {recall_calibration}
            {daily}
            {objectives}
            <div class="dashboard-ledger-layout">{recent}{recurring}</div>
        </article>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn evidence() -> Evidence {
        Evidence {
            scopes: vec![Scope {
                program_id: "90000000-0000-4000-8000-000000000001".into(),
                version: "2026:rev A".into(),
                title: "CKS 2026".into(),
            }],
            practice: Scores {
                attempts: 2,
                earned: 1,
                possible: 2,
            },
            exam: Scores {
                attempts: 0,
                earned: 0,
                possible: 0,
            },
            practical: Scores {
                attempts: 1,
                earned: 70,
                possible: 100,
            },
            recall: RecallStats {
                reviews: 4,
                again: 1,
                due: 2,
            },
            recall_calibration: RecallCalibration::default(),
            daily: vec![DailyEvidence {
                date: "2026-11-30".into(),
                practice: Scores {
                    attempts: 2,
                    earned: 1,
                    possible: 2,
                },
                exam: Scores {
                    attempts: 1,
                    earned: 7,
                    possible: 10,
                },
                practical: Scores {
                    attempts: 1,
                    earned: 70,
                    possible: 100,
                },
                reviews: 4,
                again: 1,
            }],
            objectives: ObjectiveComparisons {
                total: 25,
                rows: vec![ObjectiveComparison {
                    program_id: "90000000-0000-4000-8000-000000000001".into(),
                    version: "2026:rev A".into(),
                    program_title: "CKS 2026".into(),
                    objective_id: "setup-5".into(),
                    objective_title: Some("Verify installation integrity".into()),
                    kind: "lab".into(),
                    earlier: Scores {
                        attempts: 2,
                        earned: 3,
                        possible: 4,
                    },
                    recent: Scores {
                        attempts: 1,
                        earned: 0,
                        possible: 0,
                    },
                }],
            },
            recent: vec![Recent {
                kind: "practice".into(),
                id: "attempt-uuid".into(),
                locale: "pt-BR".into(),
                title: "Verificação de resumo".into(),
                date: "2026-11-30".into(),
                earned: 0,
                possible: 1,
            }],
            recurring: vec![Recurring {
                kind: "lab".into(),
                id: "lab-uuid".into(),
                locale: "en-US".into(),
                title: "Binary integrity".into(),
                date: "2026-11-29".into(),
                objective: "setup-5".into(),
                detail: Some("checksum".into()),
                ordinal: Some(2),
                misses: 2,
                attempts: 3,
            }],
        }
    }

    #[test]
    fn dashboard_links_filters_and_owned_results() {
        let scope = "90000000-0000-4000-8000-000000000001:2026:rev A";
        let html = view! { <DashboardScreen locale=Locale::Portuguese dashboard=Dashboard { statistics: None,
            scope: Some(scope.into()), days: 30,
            query: "?days=30&scope=encoded".into(), data: evidence(),
        }/> }
        .to_html();

        for expected in [
            "<h1>Estatísticas</h1>",
            "CKS 2026 · últimos 30 dias",
            "aria-label=\"Programa e currículo\"",
            "aria-label=\"Período\"",
            "href=\"/pt-BR/dashboard?days=30&amp;scope=\" class=\"chip\">Todos",
            "href=\"/pt-BR/dashboard?days=7&amp;scope=90000000-0000-4000-8000-000000000001%3A2026%3Arev%20A\"",
            "Resultados recentes",
            "href=\"/pt-BR/assessments/attempt-uuid\"",
            "Erros recorrentes",
            "href=\"/en-US/labs/lab-uuid\"",
            "checksum",
            "Sem dados neste período.",
            "data-testid=\"dashboard-daily\"",
            "data-date=\"2026-11-30\"",
            "data-kind=\"practice\" data-attempts=\"2\"",
            "Atividade diária observada",
            "data-testid=\"dashboard-objectives\"",
            "data-objective-id=\"setup-5\"",
            "data-program-id=\"90000000-0000-4000-8000-000000000001\"",
            "data-version=\"2026:rev A\"",
            "Verify installation integrity",
            "Mostrando 1 de 25 comparações",
            "3/4 (75%)",
            "Pontuação indisponível",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        assert!(html.contains(
            "scope=90000000-0000-4000-8000-000000000001%3A2026%3Arev%20A\" aria-current=\"true\" class=\"chip\">CKS 2026 2026:rev A"
        ));
        assert!(!html.contains("href=\"checksum"));
    }

    #[test]
    fn empty_dashboard_has_clear_no_data_states() {
        let data = Evidence {
            scopes: vec![],
            practice: Scores {
                attempts: 0,
                earned: 0,
                possible: 0,
            },
            exam: Scores {
                attempts: 0,
                earned: 0,
                possible: 0,
            },
            practical: Scores {
                attempts: 0,
                earned: 0,
                possible: 0,
            },
            recall: RecallStats {
                reviews: 0,
                again: 0,
                due: 0,
            },
            recall_calibration: RecallCalibration::default(),
            daily: vec![],
            objectives: ObjectiveComparisons::default(),
            recent: vec![],
            recurring: vec![],
        };
        let html =
            view! { <DashboardScreen locale=Locale::English dashboard=Dashboard { statistics: None,
                scope: None, days: 7, query: "?days=7".into(), data,
            }/> }
            .to_html();

        assert_eq!(html.matches("No data in this period.").count(), 4);
        assert!(html.contains("No recent results for these filters."));
        assert!(html.contains("No recurring mistakes for these filters."));
        assert!(html.contains("No daily activity for these filters."));
        assert!(html.contains("No objective results for these filters."));
    }

    #[test]
    fn legacy_dashboard_payload_defaults_longitudinal_sections() {
        let json = r#"{
            "scopes": [],
            "practice": {"attempts": 0, "earned": 0, "possible": 0},
            "exam": {"attempts": 0, "earned": 0, "possible": 0},
            "practical": {"attempts": 0, "earned": 0, "possible": 0},
            "recall": {"reviews": 0, "again": 0, "due": 0},
            "recent": [],
            "recurring": []
        }"#;

        let evidence: Evidence = serde_json::from_str(json).expect("legacy payload");

        assert!(evidence.daily.is_empty());
        assert_eq!(evidence.objectives.total, 0);
        assert!(evidence.objectives.rows.is_empty());
        assert_eq!(evidence.recall_calibration, RecallCalibration::default());
    }

    #[test]
    fn objective_id_is_the_title_fallback_and_zero_score_is_observed() {
        let html = objectives_view(
            Locale::English,
            ObjectiveComparisons {
                total: 1,
                rows: vec![ObjectiveComparison {
                    program_id: "program-uuid".into(),
                    version: "1.0".into(),
                    program_title: "Platform operations".into(),
                    objective_id: "objective-stable-id".into(),
                    objective_title: Some("   ".into()),
                    kind: "practice".into(),
                    earlier: Scores {
                        attempts: 0,
                        earned: 0,
                        possible: 0,
                    },
                    recent: Scores {
                        attempts: 1,
                        earned: 0,
                        possible: 4,
                    },
                }],
            },
        )
        .to_html();

        assert!(html.contains("<h3>objective-stable-id</h3>"));
        assert!(html.contains("No observed results"));
        assert!(html.contains("0/4 (0%)"));
        assert!(html.contains("1 observed result"));
        assert!(!html.contains("<code>objective-stable-id</code>"));
    }

    #[test]
    fn zero_filled_daily_buckets_render_as_an_empty_state() {
        let html = daily_view(
            Locale::English,
            vec![DailyEvidence {
                date: "2026-11-30".into(),
                practice: Scores::default(),
                exam: Scores::default(),
                practical: Scores::default(),
                reviews: 0,
                again: 0,
            }],
        )
        .to_html();

        assert!(html.contains("No daily activity for these filters."));
        assert!(!html.contains("dashboard-timeline-scroll"));
        assert!(!html.contains("dashboard-daily-table"));
    }

    #[test]
    fn recall_calibration_compares_model_revisions_without_hiding_zero_recall() {
        let json = r#"{
            "scopes": [],
            "practice": {"attempts": 0, "earned": 0, "possible": 0},
            "exam": {"attempts": 0, "earned": 0, "possible": 0},
            "practical": {"attempts": 0, "earned": 0, "possible": 0},
            "recall": {"reviews": 42, "again": 12, "due": 0},
            "recall_calibration": {
                "total_reviews": 72,
                "total_cohorts": 5,
                "cohorts": [
                    {
                        "scheduler": "fsrs-6",
                        "parameters_sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                        "reviews": 42,
                        "cards": 14,
                        "observed_bps": 0,
                        "predicted_bps": 7425,
                        "brier_milli": 551,
                        "bands": [
                            {"decile": 7, "reviews": 12, "cards": 8, "recalled": 0,
                             "predicted_bps": 7425, "observed_bps": 0}
                        ]
                    },
                    {
                        "scheduler": "fsrs-6",
                        "parameters_sha256": "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210",
                        "reviews": 30,
                        "cards": 10,
                        "observed_bps": null,
                        "predicted_bps": null,
                        "brier_milli": null,
                        "bands": []
                    }
                ]
            },
            "recent": [],
            "recurring": []
        }"#;
        let data: Evidence = serde_json::from_str(json).expect("calibration evidence");

        let html =
            view! { <DashboardScreen locale=Locale::English dashboard=Dashboard { statistics: None,
                scope: None, days: 30, query: String::new(), data,
            }/> }
            .to_html();

        for expected in [
            "data-testid=\"dashboard-recall-calibration\"",
            "Recall calibration",
            "data-testid=\"dashboard-calibration-cohort\"",
            "data-scheduler=\"fsrs-6\"",
            "data-parameters-sha256=\"0123456789abcdef",
            "Observed recall</dt><dd>0%",
            "Predicted recall</dt><dd>74.25%",
            "Brier error</dt><dd>0.551",
            "Showing 2 model revisions, the latest of 5 model revisions.",
            "id=\"dashboard-calibration-band-guidance-1\"",
            "aria-describedby=\"dashboard-calibration-band-guidance-1\"",
            "data-testid=\"dashboard-calibration-band-table\"",
            "data-decile=\"7\" data-reviews=\"12\" data-cards=\"8\" data-predicted-bps=\"7425\" data-observed-bps=\"0\"",
            "Not enough data",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        let limited = html
            .split("data-parameters-sha256=\"fedcba9876543210")
            .nth(1)
            .expect("limited cohort")
            .split("</li>")
            .next()
            .expect("limited cohort body");
        assert!(!limited.contains("data-predicted-bps"));
        assert!(!limited.contains("data-observed-bps"));
        assert!(!limited.contains("data-brier-milli"));
    }

    #[test]
    fn recall_calibration_uses_singular_counts_in_both_locales() {
        let calibration = || RecallCalibration {
            total_reviews: 1,
            total_cohorts: 1,
            cohorts: vec![CohortCalibration {
                scheduler: "fsrs-6".into(),
                parameters_sha256:
                    "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".into(),
                reviews: 1,
                cards: 1,
                ..CohortCalibration::default()
            }],
        };

        let english = recall_calibration_view(Locale::English, calibration()).to_html();
        assert!(english.contains("1 review · 1 model revision"));
        assert!(english.contains("1 review · 1 card"));

        let portuguese = recall_calibration_view(Locale::Portuguese, calibration()).to_html();
        assert!(portuguese.contains("1 revisão · 1 revisão do modelo"));
        assert!(portuguese.contains("1 revisão · 1 cartão"));
    }

    #[test]
    fn recall_calibration_localizes_percentages_and_explains_empty_evidence() {
        assert_eq!(format_bps(Locale::English, 6_667), "66.67%");
        assert_eq!(format_bps(Locale::Portuguese, 6_667), "66,67%");
        assert_eq!(format_bps(Locale::Portuguese, 0), "0%");
        assert_eq!(format_brier(Locale::English, 233), "0.233");
        assert_eq!(format_brier(Locale::Portuguese, 233), "0,233");
        assert_eq!(band_label(Locale::English, 6), "60%–<70% predicted");
        assert_eq!(band_label(Locale::Portuguese, 9), "90%–100% previsto");

        let json = r#"{
            "scopes": [],
            "practice": {"attempts": 0, "earned": 0, "possible": 0},
            "exam": {"attempts": 0, "earned": 0, "possible": 0},
            "practical": {"attempts": 0, "earned": 0, "possible": 0},
            "recall": {"reviews": 0, "again": 0, "due": 0},
            "recall_calibration": {"total_reviews": 0, "total_cohorts": 0, "cohorts": []},
            "recent": [],
            "recurring": []
        }"#;
        let data: Evidence = serde_json::from_str(json).expect("empty calibration evidence");
        let empty_html = view! { <DashboardScreen locale=Locale::Portuguese dashboard=Dashboard { statistics: None,
            scope: None, days: 30, query: String::new(), data,
        }/> }
        .to_html();

        assert!(empty_html.contains("Calibração da recordação"));
        assert!(empty_html.contains("Ainda não há revisões com previsão"));
        assert!(empty_html.contains("class=\"dashboard-calibration-empty\""));
    }
}
