//! The AI agents page (ADR 0022): what each agent does and its current
//! state, the teaching coach's suggestions with apply or dismiss, the
//! learning profile the coach derived, recent agent activity and the
//! coach's privacy switch. Server-rendered forms only.

use crate::Locale;
use learning_domain::coach::{Fact, Insight, Remedy};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoachInsight {
    pub insight: Insight,
    /// Set once the learner applied it.
    pub applied: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProfileFact {
    pub fact: Fact,
    pub hidden: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Activity {
    pub at: String,
    pub kind: String,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub subject: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Drafts {
    pub completed: u32,
    pub running: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlanFocus {
    pub program: String,
    pub version: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AgentsPage {
    pub coach_enabled: bool,
    pub time_zone: String,
    pub insights: Vec<CoachInsight>,
    pub facts: Vec<ProfileFact>,
    pub drafts: Drafts,
    pub plan: Option<PlanFocus>,
    pub weekly_hours: Option<u32>,
    pub activity: Vec<Activity>,
    pub csrf: String,
}

fn percent(bps: u32) -> String {
    format!("{}%", (bps + 50) / 100)
}

fn hour(locale: Locale, value: u8) -> String {
    match locale {
        Locale::English => format!("{value}:00"),
        Locale::Portuguese => format!("{value}h"),
    }
}

/// The profile line, the evidence behind it and how it can be used.
pub fn fact_text(locale: Locale, fact: &Fact, zone: &str) -> (String, String) {
    match fact {
        Fact::ShorterSessions {
            minutes,
            early_bps,
            late_bps,
        } => (
            format!(
                "{} {minutes} min",
                locale.text("Sessions of up to", "Sessões de até")
            ),
            format!(
                "{} {} {} {minutes} {}, {} {} {}.",
                locale.text("You recall", "Você lembra"),
                percent(*early_bps),
                locale.text("of cards in the first", "dos cartões nos primeiros"),
                locale.text("minutes", "minutos"),
                locale.text("and", "e"),
                percent(*late_bps),
                locale.text("after that", "depois disso")
            ),
        ),
        Fact::BestHours {
            from,
            to,
            window_bps,
            overall_bps,
        } => (
            format!(
                "{} {} {} {}",
                locale.text("Best time:", "Melhor horário:"),
                hour(locale, *from),
                locale.text("to", "às"),
                hour(locale, *to)
            ),
            format!(
                "{} {}, {} {} {} ({zone}).",
                percent(*window_bps),
                locale.text("recall in this window", "de acerto nessa faixa"),
                locale.text("against", "contra"),
                percent(*overall_bps),
                locale.text("overall", "no geral")
            ),
        ),
        Fact::LearnsWithImages {
            image_bps,
            text_bps,
        } => (
            locale
                .text(
                    "Remembers image cards better",
                    "Lembra melhor de cartões com imagem",
                )
                .to_owned(),
            format!(
                "{} {}, {} {}.",
                percent(*image_bps),
                locale.text("with images", "com imagem"),
                percent(*text_bps),
                locale.text("with text only", "só com texto")
            ),
        ),
    }
}

fn insight_card(locale: Locale, item: CoachInsight, csrf: &str) -> AnyView {
    let code = locale.code();
    let CoachInsight { insight, applied } = item;
    let title = format!(
        "{} {} “{}” {}",
        insight.topic.wrong,
        locale.text("wrong answers on", "erros em"),
        insight.topic.title,
        locale.text("in the last 14 days", "nos últimos 14 dias")
    );
    let proposal = match &insight.remedy {
        Remedy::Notebook => locale.text(
            "build a question notebook on this topic and practise until the mistakes stop.",
            "montar um caderno de questões só deste assunto e praticar até os erros pararem.",
        ),
        Remedy::Lesson { .. } => locale.text(
            "reread the lesson on this topic before the next questions.",
            "reler a aula deste assunto antes das próximas questões.",
        ),
    };
    let evidence = match &insight.remedy {
        Remedy::Notebook => format!(
            "{} {} · {} {}",
            insight.topic.wrong,
            locale.text("wrong in 14 days", "erros em 14 dias"),
            insight.topic.items,
            locale.text("questions in the bank", "questões no banco")
        ),
        Remedy::Lesson { .. } => format!(
            "{} {} · {}",
            insight.topic.wrong,
            locale.text("wrong in 14 days", "erros em 14 dias"),
            locale.text("lesson available", "aula disponível")
        ),
    };
    view! {
        <li class="coach-insight card" data-applied=applied.to_string()>
            <h3>{title}</h3>
            <p class="coach-evidence">{evidence}</p>
            <p><strong>{locale.text("Proposal:", "Proposta:")}</strong>{format!(" {proposal}")}</p>
            {if applied {
                view! { <p class="coach-done">{locale.text("Applied.", "Aplicado.")}</p> }.into_any()
            } else {
                view! {
                    <form method="post" action=format!("/{code}/agents/coach/insights")>
                        <input type="hidden" name="csrf" value=csrf.to_owned()/>
                        <input type="hidden" name="key" value=insight.key.clone()/>
                        <button type="submit" name="decision" value="applied" class="primary">{locale.text("Apply", "Aplicar")}</button>
                        <button type="submit" name="decision" value="dismissed" class="coach-dismiss">
                            {locale.text("Not now", "Agora não")}</button>
                    </form>
                }.into_any()
            }}
        </li>
    }
    .into_any()
}

fn activity_text(locale: Locale, activity: &Activity) -> String {
    let subject = activity.subject.clone().unwrap_or_default();
    match (activity.kind.as_str(), activity.state.as_deref()) {
        ("draft", Some("completed")) => locale
            .text(
                "Lesson preparer finished a cited draft",
                "Preparador concluiu um rascunho citado",
            )
            .to_owned(),
        ("draft", _) => locale
            .text(
                "Lesson preparer could not finish a draft",
                "Preparador não concluiu um rascunho",
            )
            .to_owned(),
        ("coach", Some("applied")) => format!(
            "{} {subject}",
            locale.text("Coach: adjustment applied on", "Coach: ajuste aplicado em")
        ),
        ("coach", _) => format!(
            "{} {subject}",
            locale.text(
                "Coach: suggestion dismissed on",
                "Coach: sugestão dispensada em"
            )
        ),
        _ => format!(
            "{} {subject}",
            locale.text("Question notebook built:", "Caderno de questões criado:")
        ),
    }
}

struct Agent {
    name: &'static str,
    description: &'static str,
    /// The pill: a short state and its tone.
    state: &'static str,
    tone: &'static str,
    status: String,
    href: Option<String>,
    cta: &'static str,
    soon: bool,
}

fn agents(locale: Locale, page: &AgentsPage) -> Vec<Agent> {
    let code = locale.code();
    let pending = page
        .insights
        .iter()
        .filter(|insight| !insight.applied)
        .count();
    vec![
        Agent {
            name: locale.text("Lesson preparer", "Preparador de aulas"),
            description: locale.text(
                "Writes cited drafts from approved lessons in your library. Nothing is published without review.",
                "Escreve rascunhos citados a partir das aulas aprovadas da sua biblioteca. Nada é publicado sem revisão.",
            ),
            state: if page.drafts.running > 0 {
                locale.text("Working", "Trabalhando")
            } else {
                locale.text("Ready", "Pronto")
            },
            tone: "accent",
            status: match (page.drafts.completed, page.drafts.running) {
                (0, 0) => locale.text("No drafts yet", "Nenhum rascunho ainda").to_owned(),
                (done, running) => format!(
                    "{done} {} · {running} {}",
                    locale.text("cited drafts", "rascunhos citados"),
                    locale.text("in progress", "em preparo")
                ),
            },
            href: Some(format!("/{code}/library")),
            cta: locale.text("Open the library", "Abrir a biblioteca"),
            soon: false,
        },
        Agent {
            name: locale.text("Teaching coach", "Coach didático"),
            description: locale.text(
                "Notices where you get stuck and suggests another way to practise, from your own answers and reviews.",
                "Percebe onde você trava e sugere outra forma de praticar, a partir das suas respostas e revisões.",
            ),
            state: if !page.coach_enabled {
                locale.text("Off", "Desligado")
            } else if pending > 0 {
                locale.text("Attention", "Atenção")
            } else {
                locale.text("Active", "Ativo")
            },
            tone: if !page.coach_enabled {
                "quiet"
            } else if pending > 0 {
                "teal"
            } else {
                "accent"
            },
            status: if !page.coach_enabled {
                locale.text("Off", "Desligado").to_owned()
            } else if pending == 0 {
                locale.text("No suggestions now", "Nenhuma sugestão agora").to_owned()
            } else {
                format!(
                    "{pending} {}",
                    locale.text("suggested adjustments", "ajustes sugeridos")
                )
            },
            href: Some("#coach".to_owned()),
            cta: locale.text("See suggestions", "Ver sugestões"),
            soon: false,
        },
        Agent {
            name: locale.text("Planner", "Planejador"),
            description: locale.text(
                "Schedules each day from your available time, exam dates and the forgetting curve.",
                "Monta cada dia pelo tempo disponível, pelas datas de prova e pela curva de esquecimento.",
            ),
            state: if page.plan.is_some() {
                locale.text("Active", "Ativo")
            } else {
                locale.text("No plan", "Sem plano")
            },
            tone: if page.plan.is_some() { "accent" } else { "quiet" },
            status: match (&page.plan, page.weekly_hours) {
                (Some(plan), Some(hours)) => format!(
                    "{} {} {} · {hours} {}",
                    locale.text("Focus:", "Foco:"),
                    plan.program,
                    plan.version,
                    locale.text("h a week across tracks", "h por semana nas trilhas")
                ),
                (Some(plan), None) => format!(
                    "{} {} {}",
                    locale.text("Focus:", "Foco:"),
                    plan.program,
                    plan.version
                ),
                (None, _) => locale.text("No plan yet", "Nenhum plano ainda").to_owned(),
            },
            href: Some(format!("/{code}/study-plan")),
            cta: locale.text("Open the plan", "Abrir o plano"),
            soon: false,
        },
        Agent {
            name: locale.text("Essay grader", "Corretor de discursivas"),
            description: locale.text(
                "Grades essay answers against the examining board's criteria with a pinned model, after you consent.",
                "Corrige discursivas pelos critérios da banca com um modelo fixado, depois do seu consentimento.",
            ),
            state: locale.text("Ready", "Pronto"),
            tone: "accent",
            status: locale
                .text("Score and comment per criterion", "Nota e comentário por critério")
                .to_owned(),
            href: Some(format!("/{code}/essays")),
            cta: locale.text("Open essay questions", "Abrir discursivas"),
            soon: false,
        },
        Agent {
            name: locale.text("Conversation partner", "Parceiro de conversação"),
            description: locale.text(
                "Role-plays work situations with you in English or Portuguese, by voice or text, and corrects one thing at a time.",
                "Encena situações de trabalho com você em inglês ou português, por voz ou texto, e corrige uma coisa de cada vez.",
            ),
            state: locale.text("Ready", "Pronto"),
            tone: "accent",
            status: locale
                .text("Replies, translations and corrections", "Respostas, traduções e correções")
                .to_owned(),
            href: Some(format!("/{code}/conversation")),
            cta: locale.text("Talk now", "Conversar agora"),
            soon: false,
        },
        Agent {
            name: locale.text("Speaking coach", "Coach de oratória e dicção"),
            description: locale.text(
                "Listens to your recorded talks and measures pace, pauses and filler words, after you consent.",
                "Ouve suas falas gravadas e mede ritmo, pausas e vícios de linguagem, depois do seu consentimento.",
            ),
            state: locale.text("Ready", "Pronto"),
            tone: "accent",
            status: locale
                .text("Pace, pauses and fillers per talk", "Ritmo, pausas e vícios por fala")
                .to_owned(),
            href: Some(format!("/{code}/speaking")),
            cta: locale.text("Practise now", "Treinar agora"),
            soon: false,
        },
    ]
}

pub fn agents_screen(locale: Locale, page: AgentsPage) -> AnyView {
    let code = locale.code();
    let roster = agents(locale, &page);
    let AgentsPage {
        coach_enabled,
        time_zone,
        insights,
        facts,
        activity,
        csrf,
        ..
    } = page;
    let visible_facts = facts
        .iter()
        .filter(|fact| !fact.hidden)
        .cloned()
        .collect::<Vec<_>>();
    let hidden_facts = facts
        .iter()
        .filter(|fact| fact.hidden)
        .cloned()
        .collect::<Vec<_>>();
    let fact_form = {
        let csrf = csrf.clone();
        move |fact: &Fact, hide: bool| {
            view! {
                <form method="post" action=format!("/{code}/agents/coach/facts")>
                    <input type="hidden" name="csrf" value=csrf.clone()/>
                    <input type="hidden" name="fact" value=fact.key()/>
                    <input type="hidden" name="hidden" value=if hide { "1" } else { "0" }/>
                    <button type="submit" class="quiet coach-fact-toggle">
                        {if hide { locale.text("Delete", "Apagar") } else { locale.text("Show again", "Mostrar de novo") }}
                    </button>
                </form>
            }
        }
    };
    view! {
        <article class="agents page">
            <header class="page-heading">
                <h1>{locale.text("AI agents", "Agentes de IA")}</h1>
                <p>{locale.text(
                    "They prepare material, adapt practice to how you learn and plan your days. You decide what each one may use.",
                    "Eles preparam material, adaptam a prática ao seu jeito de aprender e planejam os seus dias. Você decide o que cada um pode usar.")}</p>
            </header>
            <ul class="agent-list">
                {roster.into_iter().map(|agent| view! {
                    <li class="agent-card card" data-soon=agent.soon.to_string()>
                        <div class="agent-top">
                            <h2>{agent.name}</h2>
                            <span class="pill agent-state" data-tone=agent.tone>{agent.state}</span>
                        </div>
                        <p class="agent-description">{agent.description}</p>
                        <p class="agent-status">{agent.status}</p>
                        {agent.href.map(|href| view! { <a class="agent-cta" href=href>{agent.cta}</a> })}
                    </li>
                }).collect_view()}
            </ul>
            <div class="agents-columns">
            {view! { <div class="agents-side">
            <section id="coach" class="coach" aria-labelledby="coach-title">
                <p class="eyebrow coach-eyebrow">{locale.text("Teaching coach", "Coach didático")}</p>
                <h2 id="coach-title">{locale.text("Suggestions for you", "Ajustes sugeridos para você")}</h2>
                {if !coach_enabled {
                    view! { <p class="muted">{locale.text(
                        "The coach is off and does not read your study data.",
                        "O coach está desligado e não lê os seus dados de estudo.")}</p> }.into_any()
                } else if insights.is_empty() {
                    view! { <p class="muted">{locale.text(
                        "No suggestions now. The coach suggests an adjustment after 3 wrong answers on the same topic within 14 days.",
                        "Nenhuma sugestão agora. O coach sugere um ajuste depois de 3 erros no mesmo assunto em 14 dias.")}</p> }.into_any()
                } else {
                    view! { <ul class="coach-insights">
                        {insights.into_iter().map(|insight| insight_card(locale, insight, &csrf)).collect_view()}
                    </ul> }.into_any()
                }}
            </section>
            <section class="coach-profile card" aria-labelledby="profile-title">
                <h2 id="profile-title">{locale.text("Your learning profile", "Seu perfil de aprendizagem")}</h2>
                {if !coach_enabled {
                    ().into_any()
                } else if visible_facts.is_empty() {
                    view! { <p class="muted">{locale.text(
                        "Not enough evidence yet. The profile needs at least 20 reviews in each compared group.",
                        "Ainda não há evidência suficiente. O perfil precisa de pelo menos 20 revisões em cada grupo comparado.")}</p> }.into_any()
                } else {
                    view! { <ul>
                        {visible_facts.iter().map(|fact| {
                            let (line, evidence) = fact_text(locale, &fact.fact, &time_zone);
                            view! {
                                <li>
                                    <strong>{line}</strong>
                                    <small>{evidence}</small>
                                    {fact_form(&fact.fact, true)}
                                </li>
                            }
                        }).collect_view()}
                    </ul> }.into_any()
                }}
                {(coach_enabled && !hidden_facts.is_empty()).then(|| view! {
                    <details>
                        <summary>{locale.text("Deleted from your profile", "Apagados do seu perfil")}</summary>
                        <ul>{hidden_facts.iter().map(|fact| {
                            let (line, _) = fact_text(locale, &fact.fact, &time_zone);
                            view! { <li><span>{line}</span>{fact_form(&fact.fact, false)}</li> }
                        }).collect_view()}</ul>
                    </details>
                })}
                <p class="coach-basis">{locale.text(
                    "Based on the last 90 days of reviews and 14 days of answers. Only you see it.",
                    "Baseado nos últimos 90 dias de revisões e 14 dias de respostas. Só você vê.")}</p>
            </section>
            </div> }.into_any()}
            {view! { <div class="agents-main">
            <section class="agents-activity card" aria-labelledby="activity-title">
                <h2 id="activity-title">{locale.text("Recent activity", "Atividade recente")}</h2>
                {if activity.is_empty() {
                    view! { <p class="muted">{locale.text("Nothing yet.", "Nada ainda.")}</p> }.into_any()
                } else {
                    view! { <ul>{activity.iter().map(|event| view! {
                        <li><time datetime=event.at.clone()>{event.at.chars().take(10).collect::<String>()}</time>
                            " "{activity_text(locale, event)}</li>
                    }).collect_view()}</ul> }.into_any()
                }}
            </section>
            <section class="agents-privacy card" aria-labelledby="privacy-title">
                <h2 id="privacy-title">{locale.text("Limits and privacy", "Limites e privacidade")}</h2>
                <ul>
                    <li>{locale.text(
                        "Generated material is never published without editorial review.",
                        "Material gerado nunca é publicado sem revisão editorial.")}</li>
                    <li>{locale.text(
                        "Every generated claim cites an approved source.",
                        "Toda afirmação gerada cita uma fonte aprovada.")}</li>
                </ul>
                <form method="post" action=format!("/{code}/agents/coach/settings")>
                    <input type="hidden" name="csrf" value=csrf.clone()/>
                    <input type="hidden" name="enabled" value=if coach_enabled { "0" } else { "1" }/>
                    <p>{if coach_enabled {
                        locale.text("The coach uses your answers and reviews to suggest adjustments.",
                            "O coach usa as suas respostas e revisões para sugerir ajustes.")
                    } else {
                        locale.text("The coach is off.", "O coach está desligado.")
                    }}</p>
                    <button type="submit">{if coach_enabled {
                        locale.text("Turn the coach off and forget its decisions", "Desligar o coach e esquecer as decisões")
                    } else {
                        locale.text("Turn the coach on", "Ligar o coach")
                    }}</button>
                </form>
            </section>
            </div> }.into_any()}
            </div>
        </article>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use learning_domain::coach::TopicMistakes;

    fn insight(remedy: Remedy, applied: bool) -> CoachInsight {
        CoachInsight {
            insight: Insight {
                key: "repeated-mistakes:p:1:o".into(),
                topic: TopicMistakes {
                    program: "p".into(),
                    version: "1".into(),
                    objective: "o".into(),
                    title: "Licitações".into(),
                    wrong: 4,
                    items: 5,
                    lesson: None,
                },
                remedy,
            },
            applied,
        }
    }

    fn page() -> AgentsPage {
        AgentsPage {
            coach_enabled: true,
            time_zone: "America/Sao_Paulo".into(),
            insights: vec![
                insight(Remedy::Notebook, false),
                insight(
                    Remedy::Lesson {
                        edition: "e1".into(),
                    },
                    true,
                ),
            ],
            facts: vec![
                ProfileFact {
                    fact: Fact::BestHours {
                        from: 6,
                        to: 8,
                        window_bps: 9_500,
                        overall_bps: 8_000,
                    },
                    hidden: false,
                },
                ProfileFact {
                    fact: Fact::LearnsWithImages {
                        image_bps: 9_300,
                        text_bps: 8_000,
                    },
                    hidden: true,
                },
            ],
            drafts: Drafts {
                completed: 2,
                running: 1,
            },
            plan: Some(PlanFocus {
                program: "CKA".into(),
                version: "1.37".into(),
            }),
            weekly_hours: Some(9),
            activity: vec![Activity {
                at: "2026-12-04T02:10:00+00:00".into(),
                kind: "coach".into(),
                state: Some("applied".into()),
                subject: Some("Licitações".into()),
            }],
            csrf: "k".into(),
        }
    }

    #[test]
    fn the_page_lists_agents_suggestions_profile_and_activity() {
        let html = agents_screen(Locale::Portuguese, page()).to_html();
        assert!(!html.contains("<script"));
        assert!(html.contains("2 rascunhos citados · 1 em preparo"));
        assert!(html.contains("1 ajustes sugeridos") && html.contains(">Atenção<"));
        assert!(html.contains("Foco: CKA 1.37 · 9 h por semana nas trilhas"));
        assert!(
            html.contains("Respostas, traduções e correções")
                && html.contains("/pt-BR/conversation")
        );
        assert!(html.contains("4 erros em “Licitações” nos últimos 14 dias"));
        assert!(html.contains("Proposta:</strong> montar um caderno de questões"));
        assert!(html.contains("name=\"decision\" value=\"applied\""));
        assert!(html.contains("Aplicado."));
        assert!(html.contains("Melhor horário: 6h às 8h"));
        assert!(
            html.contains("95% de acerto nessa faixa, contra 80% no geral (America/Sao_Paulo).")
        );
        assert!(html.contains("Apagados do seu perfil"));
        assert!(html.contains("name=\"fact\" value=\"images\""));
        assert!(html.contains("2026-12-04"));
        assert!(html.contains("Coach: ajuste aplicado em Licitações"));
        assert!(html.contains("Desligar o coach e esquecer as decisões"));
    }

    #[test]
    fn a_disabled_coach_shows_no_suggestions_or_profile() {
        let mut off = page();
        off.coach_enabled = false;
        off.insights.clear();
        off.facts.clear();
        let html = agents_screen(Locale::English, off).to_html();
        assert!(html.contains("The coach is off and does not read your study data."));
        assert!(html.contains("Turn the coach on"));
        assert!(!html.contains("coach-insight"));
    }

    #[test]
    fn facts_explain_their_evidence() {
        let (line, evidence) = fact_text(
            Locale::English,
            &Fact::ShorterSessions {
                minutes: 40,
                early_bps: 9_000,
                late_bps: 7_200,
            },
            "UTC",
        );
        assert_eq!(line, "Sessions of up to 40 min");
        assert_eq!(
            evidence,
            "You recall 90% of cards in the first 40 minutes, and 72% after that."
        );
    }
}
