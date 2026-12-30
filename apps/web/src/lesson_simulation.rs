//! Lesson simulations (ADR 0014): parsing the `simulation` fence, the
//! localized text of each step, and the step list markup. The server renders
//! the author's scenario; the lesson's WASM module re-renders the same markup
//! when the learner changes the parameters.

use crate::Locale;
use learning_domain::simulation::network_policy::{
    Network, Peer, Policy, Rule, Selector, Verdict, Workload,
};
use learning_domain::simulation::{RollingStep, RollingUpdate, StepKind};

/// A simulation embedded in a lesson.
#[derive(Clone, Debug, PartialEq)]
pub enum Simulation {
    Rolling(RollingUpdate),
    Network(Network),
}

/// The first line names the engine.
pub fn parse_simulation(text: &str) -> Option<Simulation> {
    let first = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    match first {
        "rolling-update" => parse(text).map(Simulation::Rolling),
        "network-policy" => parse_network(text).map(Simulation::Network),
        _ => None,
    }
}

/// `*` (everything) or `key=value[,key=value]`.
fn selector(token: &str) -> Option<Selector> {
    if token == "*" {
        return Some(Selector::default());
    }
    token
        .split(',')
        .map(|pair| {
            let (key, value) = pair.split_once('=')?;
            (!key.is_empty() && !value.is_empty()).then(|| (key.to_owned(), value.to_owned()))
        })
        .collect::<Option<Vec<_>>>()
        .map(Selector)
}

fn labels(tokens: &[&str]) -> Option<Vec<(String, String)>> {
    tokens
        .iter()
        .map(|token| selector(token).map(|selector| selector.0))
        .collect::<Option<Vec<_>>>()
        .map(|groups| groups.into_iter().flatten().collect())
}

/// One rule: `from pods <sel>`, `from namespaces <sel>`, both joined (AND),
/// alternatives separated by `or`, `from all`, and any number of `port N`.
fn rule(tokens: &[&str]) -> Option<Rule> {
    let mut rule = Rule::default();
    let mut index = 0;
    let mut any_source = false;
    while index < tokens.len() {
        match tokens[index] {
            "port" => {
                rule.ports.push(tokens.get(index + 1)?.parse().ok()?);
                index += 2;
            }
            "from" | "or" => {
                index += 1;
                if tokens.get(index) == Some(&"all") {
                    any_source = true;
                    index += 1;
                    continue;
                }
                let mut peer = Peer {
                    pods: None,
                    namespaces: None,
                };
                while let Some(kind) = tokens
                    .get(index)
                    .copied()
                    .filter(|kind| *kind == "pods" || *kind == "namespaces")
                {
                    let parsed = selector(tokens.get(index + 1)?)?;
                    if kind == "pods" {
                        peer.pods = Some(parsed)
                    } else {
                        peer.namespaces = Some(parsed)
                    }
                    index += 2;
                }
                if peer.pods.is_none() && peer.namespaces.is_none() {
                    return None;
                }
                rule.from.push(peer);
            }
            _ => return None,
        }
    }
    // `from all` cannot be mixed with peers, and a rule needs a source or a port.
    let valid = !(any_source && !rule.from.is_empty())
        && (any_source || !rule.from.is_empty() || !rule.ports.is_empty());
    valid.then_some(rule)
}

/// The `network-policy` fence:
///
/// ```text
/// network-policy
/// namespace: observability team=obs
/// pod: shop/payments tier=payments
/// pod: shop/checkout tier=checkout
/// target: payments 8443
/// policy: shop/allow-checkout on tier=payments from pods tier=checkout port 8443
/// policy: shop/default-deny on * off
/// ```
///
/// A policy line without `from` only isolates; `off` starts it disabled.
/// Lines with the same policy name add rules.
pub fn parse_network(text: &str) -> Option<Network> {
    let mut network = Network {
        namespaces: vec![],
        workloads: vec![],
        policies: vec![],
        target: String::new(),
        port: 0,
    };
    for line in text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .skip(1)
    {
        let (key, value) = line.split_once(':')?;
        let tokens: Vec<&str> = value.split_whitespace().collect();
        match key.trim() {
            "namespace" => network
                .namespaces
                .push((tokens.first()?.to_string(), labels(&tokens[1..])?)),
            "pod" => {
                let (namespace, name) = tokens.first()?.split_once('/')?;
                network.workloads.push(Workload {
                    name: name.into(),
                    namespace: namespace.into(),
                    labels: labels(&tokens[1..])?,
                });
            }
            "target" => {
                network.target = tokens.first()?.to_string();
                network.port = tokens.get(1)?.parse().ok()?;
            }
            "policy" => {
                let (namespace, name) = tokens.first()?.split_once('/')?;
                if tokens.get(1) != Some(&"on") {
                    return None;
                }
                let selected = selector(tokens.get(2)?)?;
                let mut rest: Vec<&str> = tokens[3..].to_vec();
                let enabled = !rest.contains(&"off");
                rest.retain(|token| *token != "off");
                let rules = if rest.is_empty() {
                    vec![]
                } else {
                    vec![rule(&rest)?]
                };
                match network
                    .policies
                    .iter_mut()
                    .find(|policy| policy.name == name && policy.namespace == namespace)
                {
                    Some(policy) => policy.rules.extend(rules),
                    None => network.policies.push(Policy {
                        name: name.into(),
                        namespace: namespace.into(),
                        selector: selected,
                        rules,
                        enabled,
                    }),
                }
            }
            _ => return None,
        }
    }
    let valid = network.workload(&network.target).is_some()
        && network.port > 0
        && network.workloads.len() >= 2
        && !network.policies.is_empty()
        && network.policies.len() <= 8
        && network.workloads.len() <= 12;
    valid.then_some(network)
}

/// The scenario as a fence body, for the page to re-run it in the browser.
pub fn network_spec(network: &Network) -> String {
    let mut lines = vec!["network-policy".to_owned()];
    for (name, labels) in &network.namespaces {
        lines.push(
            format!("namespace: {name} {}", labels_text(labels))
                .trim_end()
                .to_owned(),
        );
    }
    for workload in &network.workloads {
        lines.push(
            format!(
                "pod: {}/{} {}",
                workload.namespace,
                workload.name,
                labels_text(&workload.labels)
            )
            .trim_end()
            .to_owned(),
        );
    }
    lines.push(format!("target: {} {}", network.target, network.port));
    for policy in &network.policies {
        let head = format!(
            "policy: {}/{} on {}",
            policy.namespace,
            policy.name,
            selector_text(&policy.selector)
        );
        let off = if policy.enabled { "" } else { " off" };
        if policy.rules.is_empty() {
            lines.push(format!("{head}{off}"));
        }
        for rule in &policy.rules {
            let mut parts = Vec::new();
            if rule.from.is_empty() && rule.ports.is_empty() {
                parts.push("from all".to_owned());
            }
            for (index, peer) in rule.from.iter().enumerate() {
                let mut peer_text = vec![if index == 0 {
                    "from".to_owned()
                } else {
                    "or".to_owned()
                }];
                if let Some(namespaces) = &peer.namespaces {
                    peer_text.push(format!("namespaces {}", selector_text(namespaces)));
                }
                if let Some(pods) = &peer.pods {
                    peer_text.push(format!("pods {}", selector_text(pods)));
                }
                parts.push(peer_text.join(" "));
            }
            for port in &rule.ports {
                parts.push(format!("port {port}"));
            }
            lines.push(format!("{head} {}{off}", parts.join(" ")));
        }
    }
    lines.join("\n")
}

fn labels_text(labels: &[(String, String)]) -> String {
    labels
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn selector_text(selector: &Selector) -> String {
    if selector.0.is_empty() {
        "*".to_owned()
    } else {
        selector
            .0
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(",")
    }
}

/// "selects tier=payments · allows pods tier=checkout · port 8443".
pub fn describe_policy(locale: Locale, policy: &Policy) -> String {
    let mut parts = vec![format!(
        "{} {}",
        locale.text("selects", "seleciona"),
        selector_text(&policy.selector)
    )];
    if policy.rules.is_empty() {
        parts.push(locale.text("allows nothing", "não libera nada").to_owned());
    }
    for rule in &policy.rules {
        let sources = if rule.from.is_empty() {
            locale.text("every source", "qualquer origem").to_owned()
        } else {
            rule.from
                .iter()
                .map(|peer| {
                    let mut text = Vec::new();
                    if let Some(namespaces) = &peer.namespaces {
                        text.push(format!(
                            "{} {}",
                            locale.text("namespaces", "namespaces"),
                            selector_text(namespaces)
                        ));
                    }
                    if let Some(pods) = &peer.pods {
                        text.push(format!(
                            "{} {}",
                            locale.text("pods", "pods"),
                            selector_text(pods)
                        ));
                    }
                    text.join(locale.text(" and ", " e "))
                })
                .collect::<Vec<_>>()
                .join(locale.text(" or ", " ou "))
        };
        let ports = if rule.ports.is_empty() {
            locale.text("all ports", "todas as portas").to_owned()
        } else {
            format!(
                "{} {}",
                locale.text("port", "porta"),
                rule.ports
                    .iter()
                    .map(u16::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        parts.push(format!(
            "{} {sources} · {ports}",
            locale.text("allows", "libera")
        ));
    }
    parts.join(" · ")
}

/// Table rows: source, verdict and the reason, for every workload but the target.
pub fn verdict_rows(locale: Locale, network: &Network) -> String {
    network
        .workloads
        .iter()
        .filter(|workload| workload.name != network.target)
        .filter_map(|source| {
            let verdict = network.evaluate(&source.name)?;
            let (allowed, reason) = match &verdict {
                Verdict::NotIsolated => (true, format!("{} {}", locale.text("No policy selects", "Nenhuma política seleciona"),
                    if matches!(locale, Locale::English) {
                        format!("{}, so it accepts traffic from any source.", network.target)
                    } else {
                        format!("{}, então ele aceita tráfego de qualquer origem.", network.target)
                    })),
                Verdict::Allowed(by) => (true, format!("{} {}.", locale.text("Allowed by", "Liberado por"), by.join(", "))),
                Verdict::Blocked(by) => (false, if matches!(locale, Locale::English) {
                    format!("{} is isolated by {} and no rule admits this source on port {}.", network.target, by.join(", "), network.port)
                } else {
                    format!("{} está isolado por {} e nenhuma regra libera esta origem na porta {}.", network.target, by.join(", "), network.port)
                }),
            };
            Some(format!(
                "<tr data-allowed=\"{allowed}\"><th scope=\"row\">{name} <small>{namespace}</small></th><td>{result}</td><td>{reason}</td></tr>",
                name = escape(&source.name),
                namespace = escape(&source.namespace),
                result = if allowed { locale.text("Allowed", "Permitido") } else { locale.text("Blocked", "Bloqueado") },
                reason = escape(&reason),
            ))
        })
        .collect()
}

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

pub(crate) fn escape(text: &str) -> String {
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

    const SHOP: &str = "network-policy\nnamespace: observability team=obs\npod: shop/payments tier=payments\npod: shop/checkout tier=checkout\npod: shop/reports tier=reports\npod: observability/prometheus app=prometheus\ntarget: payments 8443\npolicy: shop/default-deny on * off\npolicy: shop/allow-checkout on tier=payments from pods tier=checkout port 8443\npolicy: shop/allow-observability on tier=payments from namespaces team=obs off";

    #[test]
    fn network_fences_parse_and_render_verdicts() {
        let Some(Simulation::Network(mut network)) = parse_simulation(SHOP) else {
            panic!("parse")
        };
        assert_eq!(network.policies.len(), 3);
        assert!(!network.policies[0].enabled && network.policies[1].enabled);
        let rows = verdict_rows(Locale::Portuguese, &network);
        assert!(rows.contains("checkout <small>shop</small></th><td>Permitido</td><td>Liberado por allow-checkout.</td>"));
        assert!(rows.contains("data-allowed=\"false\"><th scope=\"row\">reports"));
        assert!(rows.contains("payments está isolado por allow-checkout e nenhuma regra libera esta origem na porta 8443."));
        network.policies[2].enabled = true;
        assert!(
            verdict_rows(Locale::English, &network)
                .contains("prometheus <small>observability</small></th><td>Allowed</td>")
        );
        assert_eq!(
            describe_policy(Locale::English, &network.policies[1]),
            "selects tier=payments · allows pods tier=checkout · port 8443"
        );
        assert_eq!(
            describe_policy(Locale::Portuguese, &network.policies[0]),
            "seleciona * · não libera nada"
        );
    }

    #[test]
    fn the_spec_round_trips() {
        let Some(Simulation::Network(network)) = parse_simulation(SHOP) else {
            panic!("parse")
        };
        assert_eq!(parse_network(&network_spec(&network)), Some(network));
    }

    #[test]
    fn port_only_rules_admit_every_source() {
        let network = parse_network("network-policy\npod: shop/a x=1\npod: other/b y=2\ntarget: a 80\npolicy: shop/p on x=1 port 80").unwrap();
        assert_eq!(
            network.evaluate("b"),
            Some(Verdict::Allowed(vec!["p".into()]))
        );
        assert!(parse_network("network-policy\npod: shop/a x=1\npod: other/b y=2\ntarget: a 80\npolicy: shop/p on x=1 from all from pods y=2").is_none());
    }

    #[test]
    fn network_fences_reject_malformed_input() {
        assert!(
            parse_network("network-policy\npod: shop/a x=1\ntarget: a 80").is_none(),
            "needs a policy and two pods"
        );
        assert!(parse_simulation("network-policy\npod: shop/a x=1\npod: shop/b y=2\ntarget: c 80\npolicy: shop/p on *").is_none());
        assert!(parse_simulation("network-policy\npod: shop/a x=1\npod: shop/b y=2\ntarget: a 80\npolicy: shop/p on * from").is_none());
        let both = parse_network("network-policy\npod: shop/a x=1\npod: obs/b y=2\nnamespace: obs t=1\ntarget: a 80\npolicy: shop/p on x=1 from namespaces t=1 pods y=2").unwrap();
        assert_eq!(
            both.policies[0].rules[0].from[0]
                .pods
                .as_ref()
                .map(|s| s.0.len()),
            Some(1)
        );
        assert!(
            both.policies[0].rules[0].from[0].namespaces.is_some(),
            "a peer can combine both selectors"
        );
    }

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
