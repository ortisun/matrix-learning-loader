use super::{Locale, Recall, visual_recall};
use leptos::prelude::*;
use serde::Deserialize;

#[derive(Clone)]
pub struct StudyPlan {
    pub data: PlanData,
    pub csrf: String,
    pub activity_csrf: Option<String>,
    pub request_id: String,
    pub notice: Option<PlanNotice>,
    pub draft: Option<PlanDraft>,
}

#[derive(Clone, Deserialize)]
pub struct PlanData {
    pub today: String,
    pub options: Vec<PlanOption>,
    pub preferences: Option<Preference>,
    pub plan: Option<DailyPlan>,
    #[serde(default)]
    pub calendar: CalendarDay,
    #[serde(skip)]
    pub upcoming: Option<UpcomingPlan>,
}

#[derive(Clone)]
pub struct UpcomingPlan {
    pub days: Vec<UpcomingDay>,
    pub review_backlog: u64,
}

#[derive(Clone)]
pub struct UpcomingDay {
    pub date: String,
    pub weekday: i32,
    pub minutes: i32,
    pub reviews: u64,
    pub activity: Option<Activity>,
}

#[derive(Clone, Deserialize)]
pub struct CalendarDay {
    pub revision: i32,
    pub time_zone: String,
    pub available_minutes: Option<i32>,
    pub week: Vec<WeekDay>,
}

impl Default for CalendarDay {
    fn default() -> Self {
        Self {
            revision: 0,
            time_zone: "UTC".into(),
            available_minutes: None,
            week: vec![],
        }
    }
}

#[derive(Clone, Deserialize)]
pub struct WeekDay {
    pub date: String,
    pub weekday: i32,
    pub minutes: i32,
    pub is_today: bool,
}

#[derive(Clone, Deserialize)]
pub struct PlanOption {
    pub program_id: String,
    pub version: String,
    pub title: String,
}

#[derive(Clone, Deserialize)]
pub struct Preference {
    pub scope: String,
    pub minutes: i32,
    pub target_date: Option<String>,
    pub revision: i32,
}

#[derive(Clone, Deserialize)]
pub struct DailyPlan {
    pub id: String,
    pub date: String,
    pub minutes: i32,
    pub review_minutes: i32,
    pub assigned: i64,
    pub completed: i64,
    pub activity: Activity,
    #[serde(default)]
    pub activity_refreshed: bool,
    #[serde(default)]
    pub activity_completed_at: Option<String>,
}

#[derive(Clone, Deserialize)]
pub struct Activity {
    pub edition: String,
    pub locale: String,
    pub title: String,
    pub minutes: i32,
    pub reason: String,
    pub objective: String,
    pub source_id: Option<String>,
    pub source_locale: Option<String>,
    #[serde(default)]
    pub available: bool,
}

#[derive(Clone)]
pub struct PlanDraft {
    pub scope: String,
    pub minutes: i32,
    pub target_date: String,
}

#[derive(Clone)]
pub enum PlanNotice {
    Saved,
    Conflict,
    Invalid,
    BudgetSpent,
    UnavailableDay,
    ActivityCompleted,
    ActivityConflict,
}

#[derive(Clone, Deserialize)]
pub struct PlannedReviews {
    pub plan_id: String,
    pub remaining: i64,
    pub completed: i64,
    pub card: Option<Recall>,
    #[serde(default)]
    pub reveal: bool,
}

#[derive(Clone)]
pub struct StudyCalendar {
    pub data: CalendarSettings,
    pub csrf: String,
    pub notice: Option<CalendarNotice>,
    pub draft: Option<CalendarDraft>,
}

#[derive(Clone, Deserialize)]
pub struct CalendarSettings {
    pub revision: i32,
    pub time_zone: String,
    pub availability: [i32; 7],
    pub today: String,
}

#[derive(Clone)]
pub struct CalendarDraft {
    pub time_zone: String,
    pub availability: [i32; 7],
}

#[derive(Clone)]
pub enum CalendarNotice {
    Saved,
    Conflict,
    Invalid,
}

fn valid_locale(value: &str) -> Option<&str> {
    matches!(value, "en-US" | "pt-BR").then_some(value)
}

fn lesson_href(activity: &Activity) -> Option<String> {
    let locale = valid_locale(&activity.locale)?;
    (activity.available
        && matches!(
            activity.reason.as_str(),
            "practice" | "lab" | "continue" | "prerequisite"
        ))
    .then(|| format!("/{locale}/lessons/{}", activity.edition))
}

fn source_result_href(activity: &Activity) -> Option<String> {
    let source = activity.source_id.as_deref()?;
    let locale = activity.source_locale.as_deref().and_then(valid_locale)?;
    let collection = match activity.reason.as_str() {
        "practice" => "assessments",
        "lab" => "labs",
        _ => return None,
    };
    Some(format!("/{locale}/{collection}/{source}"))
}

fn reason_label(locale: Locale, reason: &str) -> &'static str {
    match reason {
        "practice" => locale.text("Review practice", "Revisar prática"),
        "lab" => locale.text("Review laboratory", "Revisar laboratório"),
        "continue" => locale.text("Continue lesson", "Continuar aula"),
        "prerequisite" => locale.text("Study prerequisite", "Estudar pré-requisito"),
        _ => locale.text("Study activity", "Atividade de estudo"),
    }
}

fn recommendation_reason(locale: Locale, activity: &Activity) -> Option<&'static str> {
    match activity.reason.as_str() {
        "practice" if activity.source_id.is_some() => Some(locale.text(
            "Your latest result for this question was below full credit. This lesson covers the same objective.",
            "Sua última tentativa nessa questão ficou abaixo da nota máxima. Esta aula trabalha o mesmo objetivo.",
        )),
        "lab" if activity.source_id.is_some() => Some(locale.text(
            "Your latest result for this lab was below full credit. This lesson covers the same objective.",
            "Sua última avaliação nesse laboratório ficou abaixo da nota máxima. Esta aula trabalha o mesmo objetivo.",
        )),
        "prerequisite" => Some(locale.text(
            "This lesson covers a reviewed prerequisite for another objective in the curriculum.",
            "Esta aula aborda um pré-requisito revisado para outro objetivo do currículo.",
        )),
        _ => None,
    }
}

fn notice_view(locale: Locale, notice: Option<PlanNotice>) -> AnyView {
    match notice {
        Some(PlanNotice::Saved) => view! {
            <p class="study-plan-notice saved" role="status">
                {locale.text("Today's plan is ready.", "O plano de hoje está pronto.")}
            </p>
        }
        .into_any(),
        Some(PlanNotice::Conflict) => view! {
            <p class="study-plan-notice conflict" role="alert">
                {locale.text(
                    "Your preferences changed in another session. Review the current values and submit again.",
                    "Suas preferências mudaram em outra sessão. Revise os valores atuais e envie novamente.",
                )}
            </p>
        }
        .into_any(),
        Some(PlanNotice::Invalid) => view! {
            <p class="study-plan-notice invalid" role="alert">
                {locale.text(
                    "Check the highlighted planning fields.",
                    "Verifique os campos de planejamento indicados.",
                )}
            </p>
        }
        .into_any(),
        Some(PlanNotice::BudgetSpent) => view! {
            <p class="study-plan-notice invalid" role="alert">
                {locale.text(
                    "Today's completed reviews already fill this review allocation. Increase the daily minutes to make room for the study activity.",
                    "As revisões concluídas hoje já ocupam a cota deste plano. Aumente os minutos para reservar tempo para a atividade de estudo.",
                )}
            </p>
        }
        .into_any(),
        Some(PlanNotice::UnavailableDay) => view! {
            <p class="study-plan-notice invalid" role="alert">
                {locale.text(
                    "This day has no study time available. Edit weekly availability to generate a new plan.",
                    "Este dia não tem tempo de estudo disponível. Edite a disponibilidade semanal para gerar um novo plano.",
                )}
            </p>
        }
        .into_any(),
        Some(PlanNotice::ActivityCompleted) => view! {
            <p class="study-plan-notice saved" role="status">
                {locale.text(
                    "Activity marked as studied. The next days start with the following lesson.",
                    "Atividade marcada como estudada. Os próximos dias começam pela aula seguinte.",
                )}
            </p>
        }
        .into_any(),
        Some(PlanNotice::ActivityConflict) => view! {
            <p class="study-plan-notice conflict" role="alert">
                {locale.text(
                    "Today's activity changed after this page was opened. Review the current plan and try again.",
                    "A atividade de hoje mudou depois que esta página foi aberta. Revise o plano atual e tente novamente.",
                )}
            </p>
        }
        .into_any(),
        None => ().into_any(),
    }
}

fn activity_state(locale: Locale, plan: &DailyPlan, csrf: Option<String>) -> AnyView {
    if let Some(completed_at) = plan.activity_completed_at.clone() {
        let time = completed_at.get(11..16).unwrap_or_default().to_owned();
        return view! {
            <p class="study-plan-studied" role="status">
                {locale.text("Marked as studied at ", "Marcada como estudada às ")}
                <time datetime=completed_at>{time}</time>
            </p>
        }
        .into_any();
    }
    let Some(csrf) = csrf.filter(|_| plan.activity.available) else {
        return ().into_any();
    };
    let action = format!("/{}/study-plan/{}/activity", locale.code(), plan.id);
    view! {
        <form class="study-plan-studied-form" method="post" action=action>
            <input type="hidden" name="edition" value=plan.activity.edition.clone()/>
            <input type="hidden" name="csrf" value=csrf/>
            <button type="submit">{locale.text("Mark as studied", "Marcar como estudada")}</button>
            <small>{locale.text(
                "The plan moves on to the next lesson. A later mistake on this objective brings it back.",
                "O plano avança para a próxima aula. Um erro posterior neste objetivo traz a aula de volta.",
            )}</small>
        </form>
    }
    .into_any()
}

fn plan_form(
    locale: Locale,
    data: &PlanData,
    csrf: String,
    request_id: String,
    draft: Option<PlanDraft>,
    invalid: bool,
) -> AnyView {
    let preference = data.preferences.as_ref();
    let scope = draft
        .as_ref()
        .map(|draft| draft.scope.as_str())
        .or_else(|| preference.map(|preference| preference.scope.as_str()))
        .unwrap_or("")
        .to_owned();
    let calendar_locked = matches!(data.calendar.available_minutes, Some(minutes) if minutes > 0);
    let minutes = data
        .calendar
        .available_minutes
        .filter(|minutes| *minutes > 0)
        .or_else(|| draft.as_ref().map(|draft| draft.minutes))
        .or_else(|| preference.map(|preference| preference.minutes))
        .unwrap_or(30);
    let target_date = draft
        .as_ref()
        .map(|draft| draft.target_date.clone())
        .or_else(|| preference.and_then(|preference| preference.target_date.clone()))
        .unwrap_or_default();
    let revision = preference.map_or(0, |preference| preference.revision);
    let action = format!("/{}/study-plan", locale.code());

    view! {
        <form class="study-plan-form" method="post" action=action>
            <input type="hidden" name="revision" value=revision/>
            <input type="hidden" name="calendar_revision" value=data.calendar.revision/>
            <input type="hidden" name="request_id" value=request_id/>
            <input type="hidden" name="csrf" value=csrf/>
            <div class="study-plan-field scope">
                <label for="study-plan-scope">{locale.text("Program and curriculum", "Programa e currículo")}</label>
                <select id="study-plan-scope" name="scope" required aria-invalid=invalid.then_some("true")>
                    <option value="" disabled selected=scope.is_empty()>
                        {locale.text("Select a curriculum", "Selecione um currículo")}
                    </option>
                    {data.options.iter().map(|option| {
                        let value = format!("{}:{}", option.program_id, option.version);
                        let selected = scope == value;
                        let label = format!("{} — {}", option.title, option.version);
                        view! { <option value=value selected=selected>{label}</option> }
                    }).collect_view()}
                </select>
            </div>
            <div class="study-plan-field minutes">
                <label for="study-plan-minutes">{locale.text("Minutes per day", "Minutos por dia")}</label>
                <input id="study-plan-minutes" type="number" name="minutes" min="10" max="180"
                    value=minutes required readonly=calendar_locked aria-invalid=invalid.then_some("true")/>
                {calendar_locked.then(|| view! { <small>{locale.text(
                    "Set by weekly availability.",
                    "Definido pela disponibilidade semanal.",
                )}</small> })}
            </div>
            <div class="study-plan-field date">
                <label for="study-plan-target">{locale.text("Target date", "Data-alvo")}</label>
                <input id="study-plan-target" type="date" name="target_date" min=data.today.clone()
                    value=target_date aria-invalid=invalid.then_some("true")/>
                <small>{locale.text("Optional", "Opcional")}</small>
            </div>
            <button type="submit">{locale.text("Generate today's plan", "Gerar plano de hoje")}</button>
        </form>
    }
    .into_any()
}

fn weekday_label(locale: Locale, weekday: i32) -> &'static str {
    match weekday {
        1 => locale.text("Monday", "Segunda-feira"),
        2 => locale.text("Tuesday", "Terça-feira"),
        3 => locale.text("Wednesday", "Quarta-feira"),
        4 => locale.text("Thursday", "Quinta-feira"),
        5 => locale.text("Friday", "Sexta-feira"),
        6 => locale.text("Saturday", "Sábado"),
        7 => locale.text("Sunday", "Domingo"),
        _ => locale.text("Day", "Dia"),
    }
}

fn weekly_overview(locale: Locale, calendar: &CalendarDay) -> AnyView {
    if calendar.available_minutes.is_none() {
        return view! {
            <p class="study-calendar-entry">
                <a href=format!("/{}/study-plan/calendar", locale.code())>
                    {locale.text("Set weekly availability", "Definir disponibilidade semanal")}
                </a>
            </p>
        }
        .into_any();
    }

    view! {
        <section class="study-plan-week" aria-labelledby="study-plan-week-title">
            <header>
                <div>
                    <h2 id="study-plan-week-title">{locale.text("Weekly availability", "Disponibilidade semanal")}</h2>
                    <p class="study-plan-zone">{format!("{}: {}", locale.text("Time zone", "Fuso horário"), calendar.time_zone)}</p>
                </div>
                <a href=format!("/{}/study-plan/calendar", locale.code())>
                    {locale.text("Edit availability", "Editar disponibilidade")}
                </a>
            </header>
            <ol>{calendar.week.iter().map(|day| {
                let current = day.is_today.then_some("date");
                view! { <li aria-current=current>
                    <div>
                        <strong>{weekday_label(locale, day.weekday)}</strong>
                        <time datetime=day.date.clone()>{day.date.clone()}</time>
                    </div>
                    {if day.minutes > 0 {
                        view! { <span>{format!("{} min", day.minutes)}</span> }.into_any()
                    } else {
                        view! { <span>{locale.text("Rest", "Descanso")}</span> }.into_any()
                    }}
                </li> }
            }).collect_view()}</ol>
        </section>
    }
    .into_any()
}

fn daily_plan_view(
    locale: Locale,
    plan: DailyPlan,
    time_zone: String,
    activity_csrf: Option<String>,
) -> AnyView {
    let activity_state = activity_state(locale, &plan, activity_csrf);
    let completed = plan.activity_completed_at.is_some();
    let remaining = plan.assigned.saturating_sub(plan.completed).max(0);
    let lesson_href = lesson_href(&plan.activity);
    let source_result_href = source_result_href(&plan.activity);
    let recommendation_reason = recommendation_reason(locale, &plan.activity);
    let reviews_href = format!("/{}/study-plan/{}/reviews", locale.code(), plan.id);
    let progress_max = plan.assigned.max(1);
    let progress_value = plan.completed.clamp(0, progress_max);

    view! {
        <section class="study-plan-day" aria-labelledby="study-plan-day-title">
            <header>
                <div>
                    <h2 id="study-plan-day-title">{locale.text("Today's plan", "Plano de hoje")}</h2>
                    <p>{format!("{} · {}", plan.date, time_zone)}</p>
                </div>
                <strong>{format!("{} min", plan.minutes)}</strong>
            </header>
            <div class="study-plan-allocation" aria-label=locale.text("Time allocation", "Distribuição do tempo")>
                <div><span>{locale.text("Activity", "Atividade")}</span><strong>{format!("{} min", plan.activity.minutes)}</strong></div>
                <div><span>{locale.text("Card review", "Revisão de cartões")}</span><strong>{format!("{} min", plan.review_minutes)}</strong></div>
            </div>
            <article class="study-plan-activity" data-objective=plan.activity.objective
                data-refreshed=plan.activity_refreshed.to_string()
                data-completed=completed.to_string()>
                <div>
                    <p>{reason_label(locale, &plan.activity.reason)}</p>
                    <h3>{lesson_href.map(|href| view! {
                        <a href=href>{plan.activity.title.clone()}</a>
                    }.into_any()).unwrap_or_else(|| view! {
                        <span>{plan.activity.title}</span>
                    }.into_any())}</h3>
                    {recommendation_reason.map(|reason| view! { <p class="study-plan-reason">{reason}</p> })}
                    {plan.activity_refreshed.then(|| view! {
                        <p class="study-plan-reason">
                            {locale.text(
                                "Recommended activity updated.",
                                "Atividade sugerida atualizada.",
                            )}
                        </p>
                    })}
                    {(!plan.activity.available).then(|| view! {
                        <small>{locale.text(
                            "This lesson is no longer published.",
                            "Esta aula não está mais publicada.",
                        )}</small>
                    })}
                    {source_result_href.map(|href| view! {
                        <a class="study-plan-source" href=href>
                            {locale.text("View source result", "Ver resultado de origem")}
                        </a>
                    })}
                    {activity_state}
                </div>
            </article>
            <div class="study-plan-review-progress">
                <div>
                    <h3>{locale.text("Planned reviews", "Revisões planejadas")}</h3>
                    <p>{format!(
                        "{}: {} · {}: {} · {}: {}",
                        locale.text("Assigned", "Atribuídas"), plan.assigned.max(0),
                        locale.text("Completed", "Concluídas"), plan.completed.max(0),
                        locale.text("Remaining", "Restantes"), remaining,
                    )}</p>
                </div>
                <progress aria-label=locale.text("Planned review progress", "Progresso das revisões planejadas")
                    value=progress_value max=progress_max></progress>
                {if remaining > 0 {
                    view! { <a class="study-plan-primary" href=reviews_href>
                        {locale.text("Review plan cards", "Revisar cartões do plano")}
                    </a> }.into_any()
                } else if plan.assigned > 0 {
                    view! { <p class="study-plan-complete">{locale.text(
                        "Today's planned reviews are complete.",
                        "As revisões planejadas de hoje foram concluídas.",
                    )}</p> }.into_any()
                } else {
                    view! { <p>{locale.text("No cards scheduled in this plan.", "Nenhum cartão selecionado para este plano.")}</p> }.into_any()
                }}
            </div>
        </section>
    }
    .into_any()
}

fn upcoming_activity_view(locale: Locale, activity: Activity) -> AnyView {
    let lesson_href = lesson_href(&activity);
    let source_result_href = source_result_href(&activity);
    let prerequisite_reason = if activity.reason == "prerequisite" {
        recommendation_reason(locale, &activity)
    } else {
        None
    };
    let available = activity.available;

    view! {
        <div class="study-plan-upcoming-activity" data-objective=activity.objective>
            <p>{reason_label(locale, &activity.reason)}</p>
            <h3>{lesson_href.map(|href| view! {
                <a href=href>{activity.title.clone()}</a>
            }.into_any()).unwrap_or_else(|| view! {
                <span>{activity.title}</span>
            }.into_any())}</h3>
            <span>{format!("{} min", activity.minutes.max(0))}</span>
            {prerequisite_reason.map(|reason| view! { <small class="study-plan-reason">{reason}</small> })}
            {(!available).then(|| view! {
                <small>{locale.text(
                    "This lesson is no longer published.",
                    "Esta aula não está mais publicada.",
                )}</small>
            })}
            {source_result_href.map(|href| view! {
                <a class="study-plan-source" href=href>
                    {locale.text("View source result", "Ver resultado de origem")}
                </a>
            })}
        </div>
    }
    .into_any()
}

fn upcoming_plan_view(locale: Locale, upcoming: Option<UpcomingPlan>) -> AnyView {
    let Some(upcoming) = upcoming else {
        return ().into_any();
    };
    let backlog = upcoming.review_backlog;

    view! {
        <section class="study-plan-upcoming" aria-labelledby="study-plan-upcoming-title">
            <header>
                <div>
                    <h2 id="study-plan-upcoming-title">{locale.text("Next seven days", "Próximos sete dias")}</h2>
                    <p>{locale.text(
                        "The outlook starts tomorrow. The target date may shorten it.",
                        "A previsão começa amanhã. A data-alvo pode encurtá-la.",
                    )}</p>
                </div>
                <p>{locale.text(
                    "Projections use current review due dates and may change after you review.",
                    "As projeções usam as datas atuais das revisões e podem mudar depois que você revisar.",
                )}</p>
            </header>
            {if upcoming.days.is_empty() {
                view! { <p class="study-plan-upcoming-empty" role="status">{locale.text(
                    "The target date has been reached. No future days are included.",
                    "A data-alvo foi alcançada. Não há dias futuros incluídos.",
                )}</p> }.into_any()
            } else {
                view! { <ol>{upcoming.days.into_iter().map(|day| {
                    let date_attribute = day.date.clone();
                    let datetime = day.date.clone();
                    let date_text = day.date;
                    let minutes = day.minutes.max(0);
                    let reviews = day.reviews;
                    let review_noun = if reviews == 1 {
                        locale.text("review", "revisão")
                    } else {
                        locale.text("reviews", "revisões")
                    };
                    let activity = day.activity.map(|activity| upcoming_activity_view(locale, activity));
                    view! { <li data-date=date_attribute data-minutes=minutes data-reviews=reviews>
                        <div class="study-plan-upcoming-date">
                            <strong>{weekday_label(locale, day.weekday)}</strong>
                            <time datetime=datetime>{date_text}</time>
                        </div>
                        <div class="study-plan-upcoming-budget">
                            {if minutes > 0 {
                                view! { <strong>{format!("{minutes} min")}</strong> }.into_any()
                            } else {
                                view! { <strong>{locale.text("Rest day", "Dia de descanso")}</strong> }.into_any()
                            }}
                            <span>{format!("{reviews} {review_noun}")}</span>
                        </div>
                        {activity}
                    </li> }
                }).collect_view()}</ol> }.into_any()
            }}
            {(backlog > 0).then(|| view! {
                <p class="study-plan-upcoming-backlog">{format!(
                    "{}: {}",
                    locale.text(
                        "Reviews still due beyond available study time",
                        "Revisões ainda pendentes além do tempo de estudo disponível",
                    ),
                    backlog,
                )}</p>
            })}
        </section>
    }
    .into_any()
}

#[component]
pub fn StudyPlanScreen(locale: Locale, plan: StudyPlan) -> AnyView {
    let StudyPlan {
        data,
        csrf,
        activity_csrf,
        request_id,
        notice,
        draft,
    } = plan;
    let invalid = matches!(notice, Some(PlanNotice::Invalid));
    let notice = notice_view(locale, notice);
    let unavailable_day = data.calendar.available_minutes == Some(0);
    let time_zone = data.calendar.time_zone.clone();
    let weekly = weekly_overview(locale, &data.calendar);
    let form = if unavailable_day {
        view! {
            <section class="study-plan-off-day" role="status">
                <h2>{locale.text("Day without study time", "Dia sem tempo de estudo")}</h2>
                <p>{locale.text(
                    "Weekly availability assigns no study minutes to this day.",
                    "A disponibilidade semanal não reserva minutos de estudo para este dia.",
                )}</p>
                <a href=format!("/{}/study-plan/calendar", locale.code())>
                    {locale.text("Edit availability", "Editar disponibilidade")}
                </a>
            </section>
        }
        .into_any()
    } else {
        plan_form(locale, &data, csrf, request_id, draft, invalid)
    };
    let daily_plan = data
        .plan
        .map(|plan| daily_plan_view(locale, plan, time_zone, activity_csrf));
    let upcoming = upcoming_plan_view(locale, data.upcoming);

    view! {
        <article class="study-plan-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}/dashboard", locale.code())>{locale.text("Performance", "Desempenho")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Study plan", "Plano de estudos")}</span>
            </nav>
            <header class="study-plan-heading">
                <h1>{locale.text("Study plan", "Plano de estudos")}</h1>
            </header>
            {notice}
            {weekly}
            {form}
            {daily_plan}
            {upcoming}
        </article>
    }
    .into_any()
}

fn rating_buttons(locale: Locale) -> impl IntoView {
    [
        (1, locale.text("Again", "Errei")),
        (2, locale.text("Hard", "Difícil")),
        (3, locale.text("Good", "Bom")),
        (4, locale.text("Easy", "Fácil")),
    ]
    .into_iter()
    .map(|(rating, label)| {
        view! { <button type="submit" name="rating" value=rating>{label}</button> }
    })
    .collect_view()
}

#[component]
pub fn PlannedReviewsScreen(locale: Locale, reviews: PlannedReviews) -> AnyView {
    let PlannedReviews {
        plan_id,
        remaining,
        completed,
        card,
        reveal,
    } = reviews;
    let plan_href = format!("/{}/study-plan", locale.code());

    view! {
        <article class="planned-reviews-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=plan_href.clone()>{locale.text("Study plan", "Plano de estudos")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Plan reviews", "Revisões do plano")}</span>
            </nav>
            <header class="planned-reviews-heading">
                <h1>{locale.text("Plan reviews", "Revisões do plano")}</h1>
                <dl>
                    <div><dt>{locale.text("Completed", "Concluídas")}</dt><dd>{completed.max(0)}</dd></div>
                    <div><dt>{locale.text("Remaining", "Restantes")}</dt><dd>{remaining.max(0)}</dd></div>
                </dl>
            </header>
            {if let Some(card) = card {
                let action = format!("/{}/study-plan/{}/reviews/{}", locale.code(), plan_id, card.id);
                if card.visual.is_some() {
                    let reveal_href = format!(
                        "/{}/study-plan/{}/reviews?reveal={}",
                        locale.code(), plan_id, card.id,
                    );
                    visual_recall::review_card(
                        locale,
                        card,
                        reveal,
                        reveal_href,
                        action,
                        "planned-review-card visual-review-card",
                    )
                } else { view! {
                    <section class="planned-review-card" aria-labelledby="planned-review-question">
                        <p>{locale.text("Question", "Pergunta")}</p>
                        <h2 id="planned-review-question">{card.question}</h2>
                        {card.mistake_entry.map(|id| view! {
                            <a class="mistake-origin-link" href=format!("/{}/mistakes/{id}", locale.code())>
                                {locale.text("View original mistake", "Ver erro de origem")}
                            </a>
                        })}
                        <details>
                            <summary>{locale.text("Reveal answer", "Revelar resposta")}</summary>
                            <div class="planned-review-answer">
                                <p>{card.answer}</p>
                                <form method="post" action=action>
                                    <input type="hidden" name="sequence" value=card.sequence/>
                                    <input type="hidden" name="csrf" value=card.csrf/>
                                    <fieldset>
                                        <legend>{locale.text(
                                            "How well did you recall it?",
                                            "Como foi sua recordação?",
                                        )}</legend>
                                        <div>{rating_buttons(locale)}</div>
                                    </fieldset>
                                </form>
                            </div>
                        </details>
                    </section>
                }
                .into_any() }
            } else {
                view! {
                    <section class="planned-reviews-finished" role="status">
                        <h2>{locale.text(
                            "Plan reviews completed",
                            "Revisões do plano concluídas",
                        )}</h2>
                        <p>{locale.text(
                            "This planned batch has no remaining cards.",
                            "Este lote planejado não tem cartões restantes.",
                        )}</p>
                        <a href=plan_href>{locale.text("Back to study plan", "Voltar ao plano de estudos")}</a>
                    </section>
                }
                .into_any()
            }}
        </article>
    }
    .into_any()
}

fn calendar_notice(locale: Locale, notice: Option<CalendarNotice>) -> AnyView {
    match notice {
        Some(CalendarNotice::Saved) => view! {
            <p class="study-calendar-notice saved" role="status">
                {locale.text("Weekly availability saved.", "Disponibilidade semanal salva.")}
            </p>
        }
        .into_any(),
        Some(CalendarNotice::Conflict) => view! {
            <p class="study-calendar-notice conflict" role="alert">
                {locale.text(
                    "Availability changed in another session. Review the current schedule and submit again.",
                    "A disponibilidade mudou em outra sessão. Revise a agenda atual e envie novamente.",
                )}
            </p>
        }
        .into_any(),
        Some(CalendarNotice::Invalid) => view! {
            <p class="study-calendar-notice invalid" role="alert">
                {locale.text(
                    "Use a supported time zone and enter either 0 or 10 to 180 minutes for each day.",
                    "Use um fuso horário compatível e informe 0 ou de 10 a 180 minutos para cada dia.",
                )}
            </p>
        }
        .into_any(),
        None => ().into_any(),
    }
}

#[component]
pub fn StudyCalendarScreen(locale: Locale, calendar: StudyCalendar) -> AnyView {
    let StudyCalendar {
        data,
        csrf,
        notice,
        draft,
    } = calendar;
    let invalid = matches!(notice, Some(CalendarNotice::Invalid));
    let notice = calendar_notice(locale, notice);
    let time_zone = draft
        .as_ref()
        .map(|draft| draft.time_zone.clone())
        .unwrap_or_else(|| data.time_zone.clone());
    let availability = draft
        .map(|draft| draft.availability)
        .unwrap_or(data.availability);
    let action = format!("/{}/study-plan/calendar", locale.code());
    let weekdays = [
        (
            "mon",
            locale.text("Monday", "Segunda-feira"),
            availability[0],
        ),
        (
            "tue",
            locale.text("Tuesday", "Terça-feira"),
            availability[1],
        ),
        (
            "wed",
            locale.text("Wednesday", "Quarta-feira"),
            availability[2],
        ),
        (
            "thu",
            locale.text("Thursday", "Quinta-feira"),
            availability[3],
        ),
        ("fri", locale.text("Friday", "Sexta-feira"), availability[4]),
        ("sat", locale.text("Saturday", "Sábado"), availability[5]),
        ("sun", locale.text("Sunday", "Domingo"), availability[6]),
    ];

    view! {
        <article class="study-calendar-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}/study-plan", locale.code())>{locale.text("Study plan", "Plano de estudos")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Weekly availability", "Disponibilidade semanal")}</span>
            </nav>
            <header class="study-calendar-heading">
                <h1>{locale.text("Weekly availability", "Disponibilidade semanal")}</h1>
            </header>
            {notice}
            <form class="study-calendar-form" method="post" action=action>
                <input type="hidden" name="revision" value=data.revision/>
                <input type="hidden" name="csrf" value=csrf/>
                <section class="study-calendar-zone" aria-labelledby="study-calendar-zone-title">
                    <div>
                        <h2 id="study-calendar-zone-title">{locale.text("Local calendar", "Calendário local")}</h2>
                        <p>{format!("{}: {}", locale.text("Today", "Hoje"), data.today)}</p>
                    </div>
                    <div class="study-calendar-field">
                        <label for="study-calendar-time-zone">{locale.text("Time zone", "Fuso horário")}</label>
                        <input id="study-calendar-time-zone" type="text" name="time_zone" list="study-calendar-zones"
                            value=time_zone required maxlength="80" autocomplete="off" spellcheck="false"
                            aria-invalid=invalid.then_some("true")/>
                        <datalist id="study-calendar-zones">
                            <option value="UTC"></option>
                            <option value="America/Sao_Paulo"></option>
                            <option value="America/New_York"></option>
                            <option value="Europe/London"></option>
                            <option value="Asia/Tokyo"></option>
                        </datalist>
                        <small>{locale.text(
                            "Use an IANA time zone, for example America/Sao_Paulo.",
                            "Use um fuso horário IANA, por exemplo America/Sao_Paulo.",
                        )}</small>
                    </div>
                </section>
                <fieldset class="study-calendar-week">
                    <legend>{locale.text("Available minutes", "Minutos disponíveis")}</legend>
                    <p>{locale.text(
                        "Use 0 for rest, or a value from 10 to 180.",
                        "Use 0 para descanso ou um valor de 10 a 180.",
                    )}</p>
                    <div>{weekdays.into_iter().map(|(name, label, value)| {
                        let id = format!("study-calendar-{name}");
                        view! { <div class="study-calendar-day">
                            <label for=id.clone()>{label}</label>
                            <div><input id=id type="number" name=name min="0" max="180" value=value
                                required inputmode="numeric" aria-invalid=invalid.then_some("true")/>
                                <span aria-hidden="true">"min"</span>
                            </div>
                        </div> }
                    }).collect_view()}</div>
                </fieldset>
                <button type="submit">{locale.text("Save availability", "Salvar disponibilidade")}</button>
            </form>
        </article>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn data() -> PlanData {
        PlanData {
            today: "2026-11-30".into(),
            options: vec![PlanOption {
                program_id: "program-uuid".into(),
                version: "2026:rev A".into(),
                title: "CKS".into(),
            }],
            preferences: Some(Preference {
                scope: "program-uuid:2026:rev A".into(),
                minutes: 45,
                target_date: Some("2027-02-01".into()),
                revision: 3,
            }),
            plan: Some(DailyPlan {
                id: "plan-uuid".into(),
                date: "2026-11-30".into(),
                minutes: 45,
                review_minutes: 15,
                assigned: 4,
                completed: 1,
                activity: Activity {
                    edition: "edition-uuid".into(),
                    locale: "pt-BR".into(),
                    title: "Integridade de binários".into(),
                    minutes: 30,
                    reason: "lab".into(),
                    objective: "setup-5".into(),
                    source_id: Some("attempt-uuid".into()),
                    source_locale: Some("pt-BR".into()),
                    available: true,
                },
                activity_refreshed: false,
                activity_completed_at: None,
            }),
            calendar: CalendarDay::default(),
            upcoming: None,
        }
    }

    #[test]
    fn plan_posts_versioned_preferences_and_links_exact_activity() {
        let html = view! { <StudyPlanScreen locale=Locale::Portuguese plan=StudyPlan {
            data: data(), csrf: "csrf-value".into(), activity_csrf: None, request_id: "request-uuid".into(),
            notice: Some(PlanNotice::Saved), draft: None,
        }/> }
        .to_html();

        for expected in [
            "Plano de estudos",
            "Programa e currículo",
            "Minutos por dia",
            "Data-alvo",
            "Gerar plano de hoje",
            "name=\"revision\" value=\"3\"",
            "name=\"request_id\" value=\"request-uuid\"",
            "value=\"program-uuid:2026:rev A\" selected",
            "href=\"/pt-BR/lessons/edition-uuid\"",
            "href=\"/pt-BR/labs/attempt-uuid\"",
            "Ver resultado de origem",
            "href=\"/pt-BR/study-plan/plan-uuid/reviews\"",
            "Revisar cartões do plano",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn prerequisite_is_actionable_and_explained_in_daily_and_future_views() {
        let mut plan = data().plan.unwrap();
        plan.activity.reason = "prerequisite".into();
        plan.activity.source_id = None;
        plan.activity.source_locale = None;

        for (locale, label, explanation) in [
            (
                Locale::English,
                "Study prerequisite",
                "This lesson covers a reviewed prerequisite for another objective in the curriculum.",
            ),
            (
                Locale::Portuguese,
                "Estudar pré-requisito",
                "Esta aula aborda um pré-requisito revisado para outro objetivo do currículo.",
            ),
        ] {
            let daily = daily_plan_view(locale, plan.clone(), "UTC".into(), None).to_html();
            let upcoming = upcoming_activity_view(locale, plan.activity.clone()).to_html();
            for html in [daily, upcoming] {
                assert!(html.contains(label));
                assert!(html.contains(explanation));
                assert!(html.contains("href=\"/pt-BR/lessons/edition-uuid\""));
                assert!(!html.contains("class=\"study-plan-source\""));
                assert!(!html.contains("/assessments/"));
                assert!(!html.contains("/labs/"));
            }
        }
    }

    #[test]
    fn refreshed_recommendation_is_neutral_and_preserves_effective_activity() {
        let mut data = data();
        data.plan.as_mut().unwrap().activity_refreshed = true;
        let html = view! { <StudyPlanScreen locale=Locale::Portuguese plan=StudyPlan {
            data, csrf: "csrf-value".into(), activity_csrf: None, request_id: "request-uuid".into(),
            notice: None, draft: None,
        }/> }
        .to_html();

        assert!(html.contains("data-refreshed=\"true\""));
        assert!(html.contains("Atividade sugerida atualizada."));
        assert!(html.contains("href=\"/pt-BR/lessons/edition-uuid\""));
        assert!(html.contains("href=\"/pt-BR/labs/attempt-uuid\""));
        assert!(html.contains("Atividade</span><strong>30 min"));
        assert!(html.contains("Revisão de cartões</span><strong>15 min"));
    }

    #[test]
    fn open_activity_posts_exact_plan_and_edition_for_completion() {
        let html = view! { <StudyPlanScreen locale=Locale::English plan=StudyPlan {
            data: data(), csrf: "csrf-value".into(), activity_csrf: Some("activity-key".into()),
            request_id: "request-uuid".into(), notice: None, draft: None,
        }/> }
        .to_html();

        for expected in [
            "data-completed=\"false\"",
            "action=\"/en-US/study-plan/plan-uuid/activity\"",
            "name=\"edition\" value=\"edition-uuid\"",
            "name=\"csrf\" value=\"activity-key\"",
            "Mark as studied",
            "A later mistake on this objective brings it back.",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn completed_activity_shows_local_time_without_a_second_action() {
        let mut data = data();
        data.plan.as_mut().unwrap().activity_completed_at = Some("2026-11-30T09:05".into());
        let html = view! { <StudyPlanScreen locale=Locale::Portuguese plan=StudyPlan {
            data, csrf: "csrf-value".into(), activity_csrf: Some("activity-key".into()),
            request_id: "request-uuid".into(), notice: Some(PlanNotice::ActivityCompleted), draft: None,
        }/> }
        .to_html();

        assert!(html.contains("data-completed=\"true\""));
        assert!(html.contains("Marcada como estudada às "));
        assert!(html.contains("<time datetime=\"2026-11-30T09:05\">09:05</time>"));
        assert!(html.contains("Os próximos dias começam pela aula seguinte."));
        assert!(html.contains("href=\"/pt-BR/lessons/edition-uuid\""));
        assert!(!html.contains("/activity\""));
        assert!(!html.contains("Marcar como estudada"));
    }

    #[test]
    fn unavailable_or_unsigned_activity_has_no_completion_form() {
        let mut retired = data();
        retired.plan.as_mut().unwrap().activity.available = false;
        for (data, key) in [(retired, Some("activity-key".to_owned())), (data(), None)] {
            let html = view! { <StudyPlanScreen locale=Locale::English plan=StudyPlan {
                data, csrf: "csrf-value".into(), activity_csrf: key,
                request_id: "request-uuid".into(), notice: None, draft: None,
            }/> }
            .to_html();
            assert!(!html.contains("Mark as studied"));
        }
    }

    #[test]
    fn stale_activity_conflict_is_announced() {
        let html = view! { <StudyPlanScreen locale=Locale::English plan=StudyPlan {
            data: data(), csrf: "csrf-value".into(), activity_csrf: None,
            request_id: "request-uuid".into(), notice: Some(PlanNotice::ActivityConflict), draft: None,
        }/> }
        .to_html();
        assert!(html.contains("role=\"alert\""));
        assert!(html.contains("Today's activity changed after this page was opened."));
    }

    #[test]
    fn legacy_daily_plan_defaults_recommendation_refresh_to_false() {
        let plan: DailyPlan = serde_json::from_str(
            r#"{
                "id":"plan-uuid","date":"2026-11-30","minutes":30,
                "review_minutes":10,"assigned":2,"completed":0,
                "activity":{
                    "edition":"edition-uuid","locale":"en-US","title":"Integrity",
                    "minutes":20,"reason":"continue","objective":"setup-5",
                    "source_id":null,"source_locale":null,"available":true
                }
            }"#,
        )
        .unwrap();

        assert!(!plan.activity_refreshed);
    }

    #[test]
    fn configured_calendar_locks_daily_budget_and_labels_local_date() {
        let mut data = data();
        data.calendar = CalendarDay {
            revision: 7,
            time_zone: "America/Sao_Paulo".into(),
            available_minutes: Some(60),
            week: vec![WeekDay {
                date: "2026-11-30".into(),
                weekday: 1,
                minutes: 60,
                is_today: true,
            }],
        };
        let html = view! { <StudyPlanScreen locale=Locale::Portuguese plan=StudyPlan {
            data, csrf: "csrf-value".into(), activity_csrf: None, request_id: "request-uuid".into(),
            notice: None, draft: None,
        }/> }
        .to_html();

        for expected in [
            "Disponibilidade semanal",
            "Fuso horário: America/Sao_Paulo",
            "aria-current=\"date\"",
            "Segunda-feira",
            "name=\"calendar_revision\" value=\"7\"",
            "name=\"minutes\" min=\"10\" max=\"180\" value=\"60\" required readonly",
            "Definido pela disponibilidade semanal.",
            "2026-11-30 · America/Sao_Paulo",
            "Editar disponibilidade",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn zero_budget_day_keeps_existing_plan_but_has_no_generation_action() {
        let mut data = data();
        data.calendar = CalendarDay {
            revision: 8,
            time_zone: "America/Sao_Paulo".into(),
            available_minutes: Some(0),
            week: vec![WeekDay {
                date: "2026-11-30".into(),
                weekday: 1,
                minutes: 0,
                is_today: true,
            }],
        };
        let html = view! { <StudyPlanScreen locale=Locale::Portuguese plan=StudyPlan {
            data, csrf: "csrf-value".into(), activity_csrf: None, request_id: "request-uuid".into(),
            notice: Some(PlanNotice::UnavailableDay), draft: None,
        }/> }
        .to_html();

        assert!(html.contains("Dia sem tempo de estudo"));
        assert!(html.contains("Descanso"));
        assert!(!html.contains("Gerar plano de hoje"));
        assert!(html.contains("href=\"/pt-BR/lessons/edition-uuid\""));
    }

    #[test]
    fn legacy_plan_data_defaults_to_unconfigured_utc_calendar() {
        let data: PlanData = serde_json::from_str(
            r#"{"today":"2026-11-30","options":[],"preferences":null,"plan":null}"#,
        )
        .unwrap();

        assert_eq!(data.calendar.revision, 0);
        assert_eq!(data.calendar.time_zone, "UTC");
        assert!(data.calendar.available_minutes.is_none());
        assert!(data.calendar.week.is_empty());
        assert!(data.upcoming.is_none());
    }

    #[test]
    fn future_forecast_renders_rest_activity_reviews_and_backlog() {
        let mut data = data();
        let activity = data.plan.as_ref().unwrap().activity.clone();
        data.upcoming = Some(UpcomingPlan {
            days: vec![
                UpcomingDay {
                    date: "2026-12-01".into(),
                    weekday: 2,
                    minutes: 0,
                    reviews: 0,
                    activity: None,
                },
                UpcomingDay {
                    date: "2026-12-02".into(),
                    weekday: 3,
                    minutes: 45,
                    reviews: 2,
                    activity: Some(activity),
                },
            ],
            review_backlog: 3,
        });
        let html = view! { <StudyPlanScreen locale=Locale::Portuguese plan=StudyPlan {
            data, csrf: "csrf-value".into(), activity_csrf: None, request_id: "request-uuid".into(),
            notice: None, draft: None,
        }/> }
        .to_html();

        for expected in [
            "class=\"study-plan-upcoming\"",
            "data-date=\"2026-12-01\" data-minutes=\"0\" data-reviews=\"0\"",
            "data-date=\"2026-12-02\" data-minutes=\"45\" data-reviews=\"2\"",
            "datetime=\"2026-12-02\"",
            "Dia de descanso",
            "2 revisões",
            "href=\"/pt-BR/lessons/edition-uuid\"",
            "href=\"/pt-BR/labs/attempt-uuid\"",
            "As projeções usam as datas atuais das revisões",
            "Revisões ainda pendentes além do tempo de estudo disponível: 3",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn empty_available_forecast_explains_target_reached() {
        let mut data = data();
        data.upcoming = Some(UpcomingPlan {
            days: vec![],
            review_backlog: 0,
        });
        let html = view! { <StudyPlanScreen locale=Locale::English plan=StudyPlan {
            data, csrf: "csrf-value".into(), activity_csrf: None, request_id: "request-uuid".into(),
            notice: None, draft: None,
        }/> }
        .to_html();

        assert!(html.contains("class=\"study-plan-upcoming\""));
        assert!(html.contains("The target date has been reached. No future days are included."));
        assert!(!html.contains("class=\"study-plan-upcoming-backlog\""));
    }

    #[test]
    fn unavailable_forecast_renders_no_placeholder_section() {
        let html = view! { <StudyPlanScreen locale=Locale::English plan=StudyPlan {
            data: data(), csrf: "csrf-value".into(), activity_csrf: None, request_id: "request-uuid".into(),
            notice: None, draft: None,
        }/> }
        .to_html();

        assert!(!html.contains("study-plan-upcoming"));
    }

    #[test]
    fn calendar_form_posts_revision_timezone_and_seven_day_values() {
        let html = view! { <StudyCalendarScreen locale=Locale::Portuguese calendar=StudyCalendar {
            data: CalendarSettings {
                revision: 4, time_zone: "UTC".into(),
                availability: [30, 30, 30, 30, 30, 0, 0], today: "2026-11-30".into(),
            },
            csrf: "calendar-csrf".into(), notice: Some(CalendarNotice::Invalid),
            draft: Some(CalendarDraft {
                time_zone: "America/Sao_Paulo".into(),
                availability: [0, 10, 20, 30, 40, 50, 60],
            }),
        }/> }
        .to_html();

        for expected in [
            "Disponibilidade semanal",
            "method=\"post\" action=\"/pt-BR/study-plan/calendar\"",
            "name=\"revision\" value=\"4\"",
            "name=\"csrf\" value=\"calendar-csrf\"",
            "name=\"time_zone\"",
            "value=\"America/Sao_Paulo\"",
            "name=\"mon\" min=\"0\" max=\"180\" value=\"0\"",
            "name=\"sun\" min=\"0\" max=\"180\" value=\"60\"",
            "Segunda-feira",
            "Domingo",
            "Salvar disponibilidade",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn planned_review_posts_bounded_card_and_keeps_answer_inert() {
        let html = view! { <PlannedReviewsScreen locale=Locale::English reviews=PlannedReviews {
            plan_id: "plan-uuid".into(), remaining: 2, completed: 1,
            card: Some(Recall {
                id: "card-uuid".into(), question: "What is checked?".into(),
                answer: "</p><script>alert(1)</script>".into(), sequence: 7,
                csrf: "card-csrf".into(), mistake_entry: Some("mistake-uuid".into()),
                visual: None,
                kind: String::new(),
                intervals: Vec::new(),
                source: None,
                typed: None,
                typed_matches: None,
            }),
            reveal: false,
        }/> }
        .to_html();

        assert!(html.contains("action=\"/en-US/study-plan/plan-uuid/reviews/card-uuid\""));
        assert!(html.contains("name=\"sequence\" value=\"7\""));
        assert!(html.contains("name=\"rating\" value=\"3\">Good"));
        assert!(html.contains("&lt;/p&gt;&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("<script>alert(1)</script>"));
    }

    #[test]
    fn retired_activity_keeps_evidence_but_does_not_link_lesson() {
        let mut data = data();
        data.plan.as_mut().unwrap().activity.available = false;
        let html = view! { <StudyPlanScreen locale=Locale::Portuguese plan=StudyPlan {
            data, csrf: "csrf-value".into(), activity_csrf: None, request_id: "request-uuid".into(),
            notice: None, draft: None,
        }/> }
        .to_html();

        assert!(html.contains("Esta aula não está mais publicada."));
        assert!(!html.contains("href=\"/pt-BR/lessons/edition-uuid\""));
        assert!(html.contains("href=\"/pt-BR/labs/attempt-uuid\""));
        assert!(html.contains("Ver resultado de origem"));
    }

    #[test]
    fn completed_batch_has_explicit_end_state() {
        let html = view! { <PlannedReviewsScreen locale=Locale::Portuguese reviews=PlannedReviews {
            plan_id: "plan-uuid".into(), remaining: 0, completed: 4, card: None,
            reveal: false,
        }/> }
        .to_html();

        assert!(html.contains("Revisões do plano concluídas"));
        assert!(html.contains("href=\"/pt-BR/study-plan\""));
        assert!(!html.contains("name=\"rating\""));
    }

    #[test]
    fn planned_visual_prompt_requires_explicit_reveal() {
        let html = view! { <PlannedReviewsScreen locale=Locale::Portuguese reviews=PlannedReviews {
            plan_id: "plan-uuid".into(), remaining: 1, completed: 0,
            card: Some(Recall {
                id: "visual-card".into(), question: "Qual componente?".into(),
                answer: "RESPOSTA PRIVADA".into(), sequence: 4,
                csrf: "card-csrf".into(), mistake_entry: None,
                visual: Some(visual_recall::VisualRecall {
                    width: 640, height: 480, description: "Diagrama de rede".into(),
                }),
                kind: String::new(),
                intervals: Vec::new(),
                source: None,
                typed: None,
                typed_matches: None,
            }),
            reveal: false,
        }/> }
        .to_html();

        assert!(html.contains("/pt-BR/reviews/visual-card/image/prompt"));
        assert!(html.contains("/pt-BR/study-plan/plan-uuid/reviews?reveal=visual-card"));
        assert!(!html.contains("RESPOSTA PRIVADA"));
        assert!(!html.contains("/image/answer"));
        assert!(!html.contains("name=\"rating\""));
    }
}
