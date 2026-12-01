use crate::Locale;
use learning_domain::readiness::{
    EvaluatedItemGroup, EvaluatedProfile, EvaluatedSignal, EvaluatedStrictItemHistory, SignalKind,
    Target,
};
use leptos::prelude::*;

#[derive(Clone)]
pub struct Readiness {
    pub targets: Vec<Target>,
    pub selected: Option<EvaluatedProfile>,
    pub query: String,
    pub as_of: String,
}

fn format_bps(locale: Locale, value: u16) -> String {
    let whole = value / 100;
    let decimal = value % 100;
    if decimal == 0 {
        whole.to_string()
    } else if decimal.is_multiple_of(10) {
        format!("{whole}{}{}", locale.text(".", ","), decimal / 10)
    } else {
        format!("{whole}{}{decimal:02}", locale.text(".", ","))
    }
}

fn coverage_percent(locale: Locale, assessed: u32, total: u32) -> String {
    if total == 0 {
        return "0".to_owned();
    }
    let tenths = u64::from(assessed)
        .saturating_mul(1_000)
        .checked_div(u64::from(total))
        .unwrap_or(0);
    let whole = tenths / 10;
    let decimal = tenths % 10;
    if decimal == 0 {
        whole.to_string()
    } else {
        format!("{whole}{}{decimal}", locale.text(".", ","))
    }
}

fn signal_identity(
    locale: Locale,
    kind: &SignalKind,
) -> (&'static str, &'static str, &'static str) {
    match kind {
        SignalKind::Practice => (
            "practice",
            locale.text("Theoretical practice", "Prática teórica"),
            locale.text(
                "Scores use the first recorded attempt for each practice item, including items previously seen or completed with help.",
                "As pontuações usam a primeira tentativa registrada de cada item de prática, inclusive itens já vistos ou concluídos com ajuda.",
            ),
        ),
        SignalKind::Exams => (
            "exams",
            locale.text(
                "Closed-book simulations",
                "Simulados com restrição de consulta",
            ),
            locale.text(
                "Scores use exams submitted under the platform's closed-book restrictions. Overlap with previously seen items can make results less representative of unseen questions.",
                "As pontuações usam provas enviadas sob as restrições de consulta da plataforma. A repetição de itens já vistos pode tornar os resultados menos representativos de questões inéditas.",
            ),
        ),
        SignalKind::Practical => (
            "practical",
            locale.text("Practical assignments", "Atividades práticas"),
            locale.text(
                "Scores come from the first recorded attempt for each lab with a sealed grade. That attempt may include guidance.",
                "As notas vêm da primeira tentativa registrada de cada laboratório com avaliação finalizada. A tentativa pode incluir orientação.",
            ),
        ),
        SignalKind::Recall => (
            "recall",
            locale.text("Self-rated recall", "Revisões autoavaliadas"),
            locale.text(
                "The score shows the share of cards whose latest self-rating was Hard, Good, or Easy.",
                "A pontuação mostra a proporção de cartões cuja última autoavaliação foi Difícil, Bom ou Fácil.",
            ),
        ),
    }
}

fn signal_view(locale: Locale, signal: EvaluatedSignal) -> AnyView {
    let (key, title, explanation) = signal_identity(locale, &signal.input.kind);
    let score = signal.score_bps.map(|value| format_bps(locale, value));
    let contribution = signal
        .contribution_bps
        .map(|value| format_bps(locale, value));
    let observed_range = signal
        .input
        .low_bps
        .zip(signal.input.high_bps)
        .map(|(low, high)| {
            format!(
                "{}–{}/100",
                format_bps(locale, low),
                format_bps(locale, high)
            )
        });
    let points = (signal.input.possible > 0)
        .then(|| format!("{}/{}", signal.input.earned, signal.input.possible));
    let evidence_state = if signal.input.weight == 0 {
        locale.text("Not weighted", "Sem peso")
    } else if signal.minimum_met {
        locale.text("Threshold met", "Limite atingido")
    } else {
        locale.text("More samples needed", "Mais amostras necessárias")
    };
    let state_class = if signal.input.weight == 0 {
        "informational"
    } else if signal.minimum_met {
        "met"
    } else {
        "pending"
    };
    let threshold_class = format!("readiness-threshold {state_class}");

    view! {
        <li class="readiness-signal" data-readiness-signal=key>
            <div class="readiness-signal-heading">
                <div>
                    <h3>{title}</h3>
                </div>
                <span class=threshold_class>{evidence_state}</span>
            </div>
            <p class="readiness-signal-explanation">{explanation}</p>
            <dl class="readiness-signal-measures">
                <div>
                    <dt>{locale.text("Samples", "Amostras")}</dt>
                    <dd>{signal.input.samples}</dd>
                </div>
                <div>
                    <dt>{locale.text("Minimum", "Mínimo")}</dt>
                    <dd>{signal.input.minimum}</dd>
                </div>
                <div>
                    <dt>{locale.text("Weight", "Peso")}</dt>
                    <dd>{format!("{}%", signal.input.weight)}</dd>
                </div>
                <div>
                    <dt>{locale.text("Recorded points", "Pontos registrados")}</dt>
                    <dd>{points.unwrap_or_else(|| locale.text("Not available", "Indisponível").to_owned())}</dd>
                </div>
                <div>
                    <dt>{locale.text("Signal score", "Pontuação do sinal")}</dt>
                    <dd>{score.map(|value| format!("{value}/100")).unwrap_or_else(|| "—".to_owned())}</dd>
                </div>
                <div>
                    <dt>{locale.text("Index contribution", "Contribuição ao índice")}</dt>
                    <dd>{contribution.map(|value| format!("{value} {}", locale.text("points", "pontos"))).unwrap_or_else(|| "—".to_owned())}</dd>
                </div>
            </dl>
            {observed_range.map(|range| view! {
                <p class="readiness-observed-range">
                    <span>{locale.text("Observed sample score range", "Faixa observada das pontuações das amostras")}</span>
                    <strong>{range}</strong>
                </p>
            })}
        </li>
    }
    .into_any()
}

fn item_group_view(
    locale: Locale,
    key: &'static str,
    title: &'static str,
    group: EvaluatedItemGroup,
) -> AnyView {
    let blank = group.assigned.saturating_sub(group.answered);
    let blank_label = match (locale, blank) {
        (Locale::English, 1) => "1 blank".to_owned(),
        (Locale::English, count) => format!("{count} blanks"),
        (Locale::Portuguese, 1) => "1 em branco".to_owned(),
        (Locale::Portuguese, count) => format!("{count} em branco"),
    };
    let accuracy = group.accuracy_bps.map(|value| format_bps(locale, value));
    let accuracy_attribute = group.accuracy_bps.map(|value| value.to_string());

    view! {
        <article
            class="readiness-item-group"
            data-readiness-item-group=key
            data-assigned=group.assigned
            data-answered=group.answered
            data-correct=group.correct
            data-accuracy-bps=accuracy_attribute
        >
            <h3>{title}</h3>
            <dl>
                <div>
                    <dt>{locale.text("Answered / assigned", "Respondidas / atribuídas")}</dt>
                    <dd>{format!("{} / {}", group.answered, group.assigned)}</dd>
                    <small>{blank_label}</small>
                </div>
                <div>
                    <dt>{locale.text("Correct", "Corretas")}</dt>
                    <dd>{group.correct}</dd>
                </div>
                <div>
                    <dt>{locale.text("Accuracy of answers", "Acerto nas respostas")}</dt>
                    <dd>{accuracy.map(|value| format!("{value}%")).unwrap_or_else(|| locale.text(
                        "No answered questions",
                        "Nenhuma questão respondida",
                    ).to_owned())}</dd>
                </div>
            </dl>
        </article>
    }
    .into_any()
}

fn item_history_view(locale: Locale, history: Option<EvaluatedStrictItemHistory>) -> AnyView {
    let content = history.map(|history| {
        let duplicate_note = (history.duplicate_excluded > 0).then(|| {
            let count = history.duplicate_excluded;
            let copy = match (locale, count) {
                (Locale::English, 1) => {
                    "1 duplicate question was omitted from both groups.".to_owned()
                }
                (Locale::English, count) => {
                    format!("{count} duplicate questions were omitted from both groups.")
                }
                (Locale::Portuguese, 1) => {
                    "1 questão duplicada foi omitida dos dois grupos.".to_owned()
                }
                (Locale::Portuguese, count) => {
                    format!("{count} questões duplicadas foram omitidas dos dois grupos.")
                }
            };
            view! { <p class="readiness-item-history-duplicate">{copy}</p> }
        });

        view! {
            <div class="readiness-item-history-groups">
                {item_group_view(
                    locale,
                    "no-earlier",
                    locale.text(
                        "No earlier recorded assignment",
                        "Sem atribuição anterior registrada",
                    ),
                    history.no_earlier,
                )}
                {item_group_view(
                    locale,
                    "earlier",
                    locale.text(
                        "Earlier assignment recorded",
                        "Com atribuição anterior registrada",
                    ),
                    history.earlier,
                )}
            </div>
            {duplicate_note}
            <p class="readiness-item-history-note">{locale.text(
                "The rate uses answered questions. Platform history includes assigned questions in earlier practice and examinations, including unfinished attempts. Reading before an assignment and external study fall outside this history.",
                "A taxa usa as questões respondidas. O histórico da plataforma inclui questões atribuídas em práticas e provas anteriores, inclusive tentativas incompletas. Leituras antes de uma atribuição e estudo externo ficam fora desse histórico.",
            )}</p>
        }
        .into_any()
    }).unwrap_or_else(|| view! {
        <div class="readiness-item-history-empty" role="status">
            <h3>{locale.text(
                "Question-history comparison unavailable",
                "Comparação do histórico indisponível",
            )}</h3>
            <p>{locale.text(
                "Platform assignment history is unavailable for this report.",
                "O histórico de atribuições da plataforma está indisponível neste relatório.",
            )}</p>
        </div>
    }.into_any());

    view! {
        <section
            class="readiness-item-history"
            data-testid="readiness-item-history"
            aria-labelledby="readiness-item-history-title"
        >
            <div class="readiness-section-heading">
                <div>
                    <p class="readiness-eyebrow">{locale.text("Supplemental evidence", "Evidência complementar")}</p>
                    <h2 id="readiness-item-history-title">{locale.text(
                        "Question history in closed-book simulations",
                        "Histórico de questões em simulados",
                    )}</h2>
                </div>
                <p>{locale.text(
                    "The comparison covers closed-book simulations in the report period.",
                    "A comparação considera os simulados com restrição de consulta no período do relatório.",
                )}</p>
            </div>
            {content}
        </section>
    }
    .into_any()
}

fn profile_view(locale: Locale, profile: EvaluatedProfile, as_of: String) -> AnyView {
    let coverage = profile.coverage;
    let coverage_percent = coverage_percent(locale, coverage.assessed, coverage.total);
    let coverage_state = if profile.coverage_met {
        locale.text("Coverage threshold met", "Limite de cobertura atingido")
    } else {
        locale.text("Coverage below threshold", "Cobertura abaixo do limite")
    };
    let coverage_class = if profile.coverage_met {
        "met"
    } else {
        "pending"
    };
    let coverage_threshold_class = format!("readiness-threshold {coverage_class}");
    let index = profile.index_bps.map(|value| format_bps(locale, value));
    let target_title = profile.target.title;
    let target_version = profile.target.version;
    let as_of_label = as_of.get(..10).unwrap_or(as_of.as_str()).to_owned();
    let strict_item_history = profile.strict_item_history;
    let signals = profile
        .signals
        .into_iter()
        .map(|signal| signal_view(locale, signal))
        .collect_view();

    view! {
        <div class="readiness-profile">
            <section class="readiness-score" aria-labelledby="readiness-score-title">
                <div class="readiness-score-copy">
                    <p class="readiness-eyebrow">{locale.text("Current target", "Objetivo atual")}</p>
                    <h2 id="readiness-score-title">{target_title}</h2>
                    <p>{format!("{} · {}: {} {} · {} {}", target_version,
                        locale.text("Evidence window", "Janela de evidências"), profile.window_days,
                        locale.text("days", "dias"), locale.text("revision", "revisão"), profile.revision)}</p>
                    <small>{locale.text("Evidence read", "Evidências consultadas")}" "
                        <time datetime=as_of>{as_of_label}" UTC"</time>
                    </small>
                </div>
                <div class="readiness-index" aria-live="polite">
                    <span>{locale.text("Readiness index", "Índice de preparo")}</span>
                    {index.map(|value| view! {
                        <p class="readiness-index-value"><strong>{value}</strong><span>"/100"</span></p>
                    }.into_any()).unwrap_or_else(|| view! {
                        <p class="readiness-index-pending">{locale.text(
                            "More evidence needed",
                            "Mais evidências necessárias",
                        )}</p>
                    }.into_any())}
                    <small>{locale.text(
                        "The index summarizes recorded performance. Estimating the chance of passing requires verified exam outcomes.",
                        "O índice resume o desempenho registrado. Estimar a chance de aprovação exige resultados verificados de provas.",
                    )}</small>
                </div>
            </section>

            {item_history_view(locale, strict_item_history)}

            <section class="readiness-coverage" aria-labelledby="readiness-coverage-title">
                <div class="readiness-section-heading">
                    <div>
                        <h2 id="readiness-coverage-title">{locale.text("Assessed curriculum coverage", "Cobertura avaliada")}</h2>
                    </div>
                    <span class=coverage_threshold_class>{coverage_state}</span>
                </div>
                <div class="readiness-coverage-measure">
                    <p><strong>{format!("{coverage_percent}%")}</strong><span>{format!("{} / {}", coverage.assessed, coverage.total)}</span></p>
                    <p>{format!("{}: {}%", locale.text("Required", "Exigido"), coverage.minimum_percent)}</p>
                </div>
                <p class="readiness-coverage-note">{locale.text(
                    "Assessed objectives across all qualifying graded modalities, including zero-weight signals.",
                    "Objetivos avaliados em todas as modalidades qualificadas com nota, inclusive sinais com peso zero.",
                )}</p>
                {(coverage.total > 0).then(|| view! {
                    <progress
                        value=coverage.assessed.min(coverage.total)
                        max=coverage.total
                        aria-label=locale.text("Assessed curriculum coverage", "Cobertura avaliada")
                    ></progress>
                })}
            </section>

            <section class="readiness-evidence" aria-labelledby="readiness-evidence-title">
                <div class="readiness-section-heading">
                    <div>
                        <h2 id="readiness-evidence-title">{locale.text("Signals in this index", "Sinais neste índice")}</h2>
                    </div>
                    <p>{locale.text(
                        "Each weighted signal must reach its own sample threshold before the index is shown.",
                        "Cada sinal com peso deve atingir seu próprio limite de amostras antes que o índice seja exibido.",
                    )}</p>
                </div>
                <ol class="readiness-signal-list">{signals}</ol>
            </section>

            <aside class="readiness-method" aria-labelledby="readiness-method-title">
                <h2 id="readiness-method-title">{locale.text("How to read this", "Como interpretar")}</h2>
                <p>{locale.text(
                    "The range shows the lowest and highest observed scores in each group. Use the sample count and coverage to see how much evidence the index draws on.",
                    "A faixa mostra a menor e a maior pontuação observadas em cada grupo. Consulte a quantidade de amostras e a cobertura para ver quanta evidência sustenta o índice.",
                )}</p>
            </aside>
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_history_renders_counts_blanks_and_distinct_zero_accuracy() {
        let html = item_history_view(
            Locale::English,
            Some(EvaluatedStrictItemHistory {
                no_earlier: EvaluatedItemGroup {
                    assigned: 3,
                    answered: 0,
                    correct: 0,
                    accuracy_bps: None,
                },
                earlier: EvaluatedItemGroup {
                    assigned: 5,
                    answered: 4,
                    correct: 0,
                    accuracy_bps: Some(0),
                },
                duplicate_excluded: 2,
            }),
        )
        .to_html();

        for expected in [
            "data-testid=\"readiness-item-history\"",
            "data-readiness-item-group=\"no-earlier\" data-assigned=\"3\" data-answered=\"0\" data-correct=\"0\"",
            "data-readiness-item-group=\"earlier\" data-assigned=\"5\" data-answered=\"4\" data-correct=\"0\" data-accuracy-bps=\"0\"",
            "0 / 3",
            "3 blanks",
            "4 / 5",
            "1 blank",
            "No answered questions",
            "0%",
            "2 duplicate questions were omitted from both groups.",
            "Reading before an assignment and external study fall outside this history.",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        assert_eq!(html.matches("data-accuracy-bps").count(), 1);
    }

    #[test]
    fn item_history_omits_a_zero_duplicate_note() {
        let empty_group = EvaluatedItemGroup {
            assigned: 0,
            answered: 0,
            correct: 0,
            accuracy_bps: None,
        };
        let html = item_history_view(
            Locale::English,
            Some(EvaluatedStrictItemHistory {
                no_earlier: empty_group.clone(),
                earlier: empty_group,
                duplicate_excluded: 0,
            }),
        )
        .to_html();

        assert!(html.contains("data-readiness-item-group=\"no-earlier\""));
        assert!(html.contains("0 / 0"));
        assert!(!html.contains("readiness-item-history-duplicate"));
    }

    #[test]
    fn item_history_has_a_muted_legacy_report_state() {
        let html = item_history_view(Locale::Portuguese, None).to_html();

        assert!(html.contains("data-testid=\"readiness-item-history\""));
        assert!(html.contains("Comparação do histórico indisponível"));
        assert!(html.contains(
            "O histórico de atribuições da plataforma está indisponível neste relatório."
        ));
        assert!(!html.contains("data-readiness-item-group"));
        assert!(!html.contains("readiness-item-history-duplicate"));
    }
}

#[component]
pub fn ReadinessScreen(locale: Locale, readiness: Readiness) -> AnyView {
    let Readiness {
        targets,
        selected,
        query: _,
        as_of,
    } = readiness;
    let selected_scope = selected
        .as_ref()
        .map(|profile| format!("{}:{}", profile.target.program_id, profile.target.version));
    let action = format!("/{}/readiness", locale.code());
    let has_targets = !targets.is_empty();
    let target_form = has_targets.then(|| view! {
        <form class="readiness-target-form" method="get" action=action>
            <div>
                <label for="readiness-scope">{locale.text("Program and exact version", "Programa e versão exata")}</label>
                <select id="readiness-scope" name="scope" required>
                    <option value="" disabled selected=selected_scope.is_none()>{locale.text("Choose a target", "Escolha um objetivo")}</option>
                    {targets.into_iter().map(|target| {
                        let value = format!("{}:{}", target.program_id, target.version);
                        let is_selected = selected_scope.as_deref() == Some(value.as_str());
                        let label = format!("{} — {}", target.title, target.version);
                        view! { <option value=value selected=is_selected>{label}</option> }
                    }).collect_view()}
                </select>
            </div>
            <button type="submit">{locale.text("View readiness", "Ver preparo")}</button>
        </form>
    });
    let content = if !has_targets {
        view! {
            <section class="readiness-empty" role="status" aria-labelledby="readiness-empty-title">
                <h2 id="readiness-empty-title">{locale.text(
                    "No readiness profiles are available",
                    "Nenhum perfil de preparo disponível",
                )}</h2>
                <p>{locale.text(
                    "A profile will appear here when an examination target has an approved readiness policy.",
                    "Um perfil aparecerá aqui quando um objetivo de prova tiver uma política de preparo aprovada.",
                )}</p>
            </section>
        }
        .into_any()
    } else {
        selected
            .map(|profile| profile_view(locale, profile, as_of))
            .unwrap_or_else(|| {
                view! {
                    <section class="readiness-empty" role="status" aria-labelledby="readiness-empty-title">
                        <h2 id="readiness-empty-title">{locale.text("Choose a program version", "Escolha uma versão do programa")}</h2>
                        <p>{locale.text(
                            "Select the examination target above to review its coverage, evidence thresholds, and readiness signals.",
                            "Selecione o objetivo de prova acima para consultar cobertura, limites de evidências e sinais de preparo.",
                        )}</p>
                    </section>
                }
                .into_any()
            })
    };

    view! {
        <article class="readiness-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}/dashboard", locale.code())>{locale.text("Performance", "Desempenho")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Examination readiness", "Preparo para a prova")}</span>
            </nav>
            <header class="readiness-heading">
                <h1>{locale.text("Examination readiness", "Preparo para a prova")}</h1>
                <p>{locale.text(
                    "Review the evidence available for one exact curriculum version.",
                    "Consulte as evidências disponíveis para uma versão exata do currículo.",
                )}</p>
            </header>
            {target_form}
            {content}
        </article>
    }
    .into_any()
}
