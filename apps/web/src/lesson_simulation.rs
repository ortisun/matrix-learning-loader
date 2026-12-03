//! Lesson simulations (ADR 0014): parsing the `simulation` fence, the
//! localized text of each step, and the step list markup. The server renders
//! the author's scenario; the lesson's WASM module re-renders the same markup
//! when the learner changes the parameters.

use crate::Locale;
use learning_domain::simulation::{RollingStep, RollingUpdate, StepKind};

/// `rolling-update` followed by `key: value` lines.
pub fn parse(text: &str) -> Option<RollingUpdate> {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    if lines.next()? != "rolling-update" {
        return None;
    }
    let mut update = RollingUpdate {
        replicas: 4,
        max_surge: 1,
        max_unavailable: 1,
        readiness_fails: false,
    };
    for line in lines {
        let (key, value) = line.split_once(':')?;
        let value = value.trim();
        match key.trim() {
            "replicas" => update.replicas = value.parse().ok()?,
            "max-surge" => update.max_surge = value.parse().ok()?,
            "max-unavailable" => update.max_unavailable = value.parse().ok()?,
            "readiness" => {
                update.readiness_fails = match value {
                    "fails" => true,
                    "passes" => false,
                    _ => return None,
                }
            }
            _ => return None,
        }
    }
    update.validate().ok().map(|()| update)
}

fn plural(count: u32, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// Title and explanation of one step.
pub fn describe(locale: Locale, update: &RollingUpdate, step: &RollingStep) -> (String, String) {
    let replicas = update.replicas;
    let minimum = replicas - update.max_unavailable;
    let maximum = replicas + update.max_surge;
    let english = matches!(locale, Locale::English);
    match step.kind {
        StepKind::Start => (
            locale.text("Initial state", "Estado inicial").to_owned(),
            if english {
                format!("{replicas} v1 Pods are ready behind the Service. You change the image and the Deployment creates a new ReplicaSet for v2.")
            } else {
                format!("{replicas} Pods v1 prontos atrás do Service. Você muda a imagem e o Deployment cria um ReplicaSet novo para a v2.")
            },
        ),
        StepKind::Scale { removed, created } => {
            let mut parts = Vec::new();
            if removed > 0 {
                parts.push(if english {
                    format!("removes {} keeping {} available (minimum {minimum})",
                        plural(removed, "v1 Pod,", "v1 Pods,"), step.available())
                } else {
                    format!("remove {} mantendo {} disponíveis (mínimo {minimum})",
                        plural(removed, "Pod v1,", "Pods v1,"), step.available())
                });
            } else {
                parts.push(if english {
                    format!("removes no v1 Pod, because fewer than {minimum} would be available")
                } else {
                    format!("não remove nenhum Pod v1, pois ficaria abaixo de {minimum} disponíveis")
                });
            }
            if created > 0 {
                parts.push(if english {
                    format!("creates {} reaching {} in total (maximum {maximum})",
                        plural(created, "v2 Pod,", "v2 Pods,"), step.total())
                } else {
                    format!("cria {} chegando a {} no total (máximo {maximum})",
                        plural(created, "Pod v2,", "Pods v2,"), step.total())
                });
            }
            (
                locale.text("Scaling", "Escalonamento").to_owned(),
                format!("{} {}.", locale.text("The controller", "O controlador"),
                    parts.join(locale.text(" and ", " e "))),
            )
        }
        StepKind::Ready { became } => (
            locale.text("v2 Pods ready", "Pods v2 prontos").to_owned(),
            if english {
                format!("{} passed the readiness probe and joined the Service. {} available now.",
                    plural(became, "v2 Pod", "v2 Pods"), step.available())
            } else {
                format!("{} na readiness probe e entraram no Service. Agora há {} disponíveis.",
                    plural(became, "Pod v2 passou", "Pods v2 passaram"), step.available())
            },
        ),
        StepKind::NotReady => (
            locale.text("Readiness failing", "Readiness falhando").to_owned(),
            if english {
                format!("The v2 Pods start but fail the readiness probe. They do not count as available, so no more v1 Pods can leave than the {minimum}-Pod minimum allows.")
            } else {
                format!("Os Pods v2 sobem, mas não passam na readiness probe. Como não contam como disponíveis, nenhum Pod v1 pode sair além do mínimo de {minimum}.")
            },
        ),
        StepKind::Complete => (
            locale.text("Rollout complete", "Rollout concluído").to_owned(),
            if english {
                format!("All {replicas} Pods run v2. The old ReplicaSet keeps 0 replicas and is kept for rollback (revisionHistoryLimit).")
            } else {
                format!("Todos os {replicas} Pods rodam a v2. O ReplicaSet antigo fica com 0 réplicas e é guardado para rollback (revisionHistoryLimit).")
            },
        ),
        StepKind::Stalled => (
            locale.text("Rollout stalled", "Rollout travado").to_owned(),
            locale
                .text(
                    "Nothing else can change without breaking the limits. After progressDeadlineSeconds (600 s by default) the Deployment reports Progressing=False. Fix the image or run kubectl rollout undo.",
                    "Nada mais pode mudar sem violar os limites. Depois de progressDeadlineSeconds (600 s por padrão) o Deployment marca Progressing=False. Corrija a imagem ou execute kubectl rollout undo.",
                )
                .to_owned(),
        ),
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn chips(class: &str, count: u32) -> String {
    (0..count)
        .map(|_| format!("<span class=\"sim-pod {class}\"></span>"))
        .collect()
}

/// The `<li>` items of every step, for the step list.
pub fn steps_html(locale: Locale, update: &RollingUpdate) -> String {
    let Ok(steps) = update.steps() else {
        return String::new();
    };
    let count = steps.len();
    let maximum = update.replicas + update.max_surge;
    let minimum = update.replicas - update.max_unavailable;
    steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let (title, text) = describe(locale, update, step);
            format!(
                "<li class=\"sim-step\" data-step=\"{index}\"><p class=\"sim-step-title\"><span>{label} {number} {of} {count}</span> {title}</p><p>{text}</p><div class=\"sim-board\" aria-hidden=\"true\"><div><b>ReplicaSet v1</b>{old}{term}</div><div><b>ReplicaSet v2</b>{creating}{ready}{notready}</div></div><p class=\"sim-counts\">{pods}: {total} / {max} {maximum} · {available}: {avail} / {min} {minimum}</p></li>",
                label = locale.text("Step", "Passo"),
                number = index + 1,
                of = locale.text("of", "de"),
                title = escape(&title),
                text = escape(&text),
                old = chips("run1", step.old_running),
                term = chips("term", step.terminating),
                creating = chips("creating", step.new_creating),
                ready = chips("run2", step.new_ready),
                notready = chips("notready", step.new_not_ready),
                pods = locale.text("Pods", "Pods existentes"),
                total = step.total(),
                max = locale.text("max.", "máx."),
                available = locale.text("Available in the Service", "Disponíveis no Service"),
                avail = step.available(),
                min = locale.text("min.", "mín."),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fences_parse_and_validate() {
        let update = parse(
            "rolling-update\nreplicas: 5\nmax-surge: 2\nmax-unavailable: 0\nreadiness: fails",
        )
        .unwrap();
        assert_eq!(
            (
                update.replicas,
                update.max_surge,
                update.max_unavailable,
                update.readiness_fails
            ),
            (5, 2, 0, true)
        );
        assert_eq!(
            parse("rolling-update").map(|update| update.replicas),
            Some(4)
        );
        assert!(parse("rolling-update\nmax-surge: 0\nmax-unavailable: 0").is_none());
        assert!(parse("rolling-update\nunknown: 1").is_none());
        assert!(parse("network-policy").is_none());
    }

    #[test]
    fn steps_render_in_both_languages() {
        let update = parse("rolling-update").unwrap();
        let portuguese = steps_html(Locale::Portuguese, &update);
        assert!(portuguese.starts_with("<li class=\"sim-step\" data-step=\"0\">"));
        assert!(portuguese.contains("Passo 1 de"));
        assert!(portuguese.contains("O controlador remove 1 Pod v1, mantendo 3 disponíveis (mínimo 3) e cria 2 Pods v2, chegando a 5 no total (máximo 5)."));
        assert!(portuguese.contains("Rollout concluído"));
        let english = steps_html(Locale::English, &update);
        assert!(english.contains("Available in the Service: 5 / min. 3"));
        assert!(english.contains("class=\"sim-pod run1\""));
    }
}
