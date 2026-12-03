//! Ingress NetworkPolicy evaluation for lesson simulations (ADR 0014).
//!
//! A Pod is isolated for ingress once any enabled policy in its namespace
//! selects it. Traffic is then allowed only if some rule of some selecting
//! policy admits the source and the port. Within one peer, a Pod selector and
//! a namespace selector must both match (AND); separate peers are
//! alternatives (OR). A Pod selector alone refers to the policy's namespace.

/// `matchLabels`: every pair must be present. Empty selects everything.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selector(pub Vec<(String, String)>);

impl Selector {
    pub fn matches(&self, labels: &[(String, String)]) -> bool {
        self.0.iter().all(|pair| labels.contains(pair))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub pods: Option<Selector>,
    pub namespaces: Option<Selector>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rule {
    /// Empty admits every source.
    pub from: Vec<Peer>,
    /// Empty admits every port.
    pub ports: Vec<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    pub name: String,
    pub namespace: String,
    pub selector: Selector,
    pub rules: Vec<Rule>,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workload {
    pub name: String,
    pub namespace: String,
    pub labels: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    /// Namespace labels; `kubernetes.io/metadata.name` is added automatically.
    pub namespaces: Vec<(String, Vec<(String, String)>)>,
    pub workloads: Vec<Workload>,
    pub policies: Vec<Policy>,
    /// Name of the destination workload and its port.
    pub target: String,
    pub port: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// No enabled policy selects the destination.
    NotIsolated,
    /// Admitted by these policies.
    Allowed(Vec<String>),
    /// Isolated by these policies and admitted by none.
    Blocked(Vec<String>),
}

impl Network {
    fn namespace_labels(&self, namespace: &str) -> Vec<(String, String)> {
        let mut labels = self
            .namespaces
            .iter()
            .find(|(name, _)| name == namespace)
            .map(|(_, labels)| labels.clone())
            .unwrap_or_default();
        labels.push(("kubernetes.io/metadata.name".into(), namespace.into()));
        labels
    }

    pub fn workload(&self, name: &str) -> Option<&Workload> {
        self.workloads.iter().find(|workload| workload.name == name)
    }

    fn peer_admits(&self, peer: &Peer, policy: &Policy, source: &Workload) -> bool {
        let namespace_ok = match &peer.namespaces {
            Some(selector) => selector.matches(&self.namespace_labels(&source.namespace)),
            None => source.namespace == policy.namespace,
        };
        let pod_ok = peer
            .pods
            .as_ref()
            .is_none_or(|selector| selector.matches(&source.labels));
        namespace_ok && pod_ok
    }

    /// Verdict for a request from `source` to the target's port.
    pub fn evaluate(&self, source: &str) -> Option<Verdict> {
        let target = self.workload(&self.target)?;
        let source = self.workload(source)?;
        let selecting: Vec<&Policy> = self
            .policies
            .iter()
            .filter(|policy| {
                policy.enabled
                    && policy.namespace == target.namespace
                    && policy.selector.matches(&target.labels)
            })
            .collect();
        if selecting.is_empty() {
            return Some(Verdict::NotIsolated);
        }
        let allowing: Vec<String> = selecting
            .iter()
            .filter(|policy| {
                policy.rules.iter().any(|rule| {
                    (rule.ports.is_empty() || rule.ports.contains(&self.port))
                        && (rule.from.is_empty()
                            || rule
                                .from
                                .iter()
                                .any(|peer| self.peer_admits(peer, policy, source)))
                })
            })
            .map(|policy| policy.name.clone())
            .collect();
        Some(if allowing.is_empty() {
            Verdict::Blocked(selecting.iter().map(|policy| policy.name.clone()).collect())
        } else {
            Verdict::Allowed(allowing)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).into(), (*value).into()))
            .collect()
    }

    fn shop() -> Network {
        let workload = |name: &str, namespace: &str, pairs: &[(&str, &str)]| Workload {
            name: name.into(),
            namespace: namespace.into(),
            labels: labels(pairs),
        };
        Network {
            namespaces: vec![("observability".into(), labels(&[("team", "obs")]))],
            workloads: vec![
                workload("payments", "shop", &[("tier", "payments")]),
                workload("checkout", "shop", &[("tier", "checkout")]),
                workload("reports", "shop", &[("tier", "reports")]),
                workload("prometheus", "observability", &[("app", "prometheus")]),
                workload("intruder", "other", &[("tier", "checkout")]),
            ],
            policies: vec![
                Policy {
                    name: "default-deny".into(),
                    namespace: "shop".into(),
                    selector: Selector::default(),
                    rules: vec![],
                    enabled: false,
                },
                Policy {
                    name: "allow-checkout".into(),
                    namespace: "shop".into(),
                    selector: Selector(labels(&[("tier", "payments")])),
                    rules: vec![Rule {
                        from: vec![Peer {
                            pods: Some(Selector(labels(&[("tier", "checkout")]))),
                            namespaces: None,
                        }],
                        ports: vec![8443],
                    }],
                    enabled: true,
                },
                Policy {
                    name: "allow-observability".into(),
                    namespace: "shop".into(),
                    selector: Selector(labels(&[("tier", "payments")])),
                    rules: vec![Rule {
                        from: vec![Peer {
                            pods: None,
                            namespaces: Some(Selector(labels(&[("team", "obs")]))),
                        }],
                        ports: vec![],
                    }],
                    enabled: false,
                },
            ],
            target: "payments".into(),
            port: 8443,
        }
    }

    #[test]
    fn selection_isolates_and_rules_add_permissions() {
        let mut network = shop();
        assert_eq!(
            network.evaluate("checkout"),
            Some(Verdict::Allowed(vec!["allow-checkout".into()]))
        );
        assert_eq!(
            network.evaluate("reports"),
            Some(Verdict::Blocked(vec!["allow-checkout".into()]))
        );
        assert_eq!(
            network.evaluate("intruder"),
            Some(Verdict::Blocked(vec!["allow-checkout".into()])),
            "a Pod selector alone means the policy's namespace"
        );
        network.policies[2].enabled = true;
        assert_eq!(
            network.evaluate("prometheus"),
            Some(Verdict::Allowed(vec!["allow-observability".into()]))
        );
        for policy in &mut network.policies {
            policy.enabled = false;
        }
        assert_eq!(network.evaluate("reports"), Some(Verdict::NotIsolated));
        network.policies[0].enabled = true;
        assert!(
            matches!(network.evaluate("checkout"), Some(Verdict::Blocked(_))),
            "a policy without rules only isolates"
        );
    }

    #[test]
    fn peers_combine_with_and_inside_and_or_across() {
        let mut network = shop();
        network.policies[1].rules[0].from = vec![Peer {
            pods: Some(Selector(labels(&[("app", "prometheus")]))),
            namespaces: Some(Selector(labels(&[("team", "obs")]))),
        }];
        assert!(matches!(
            network.evaluate("prometheus"),
            Some(Verdict::Allowed(_))
        ));
        assert!(matches!(
            network.evaluate("checkout"),
            Some(Verdict::Blocked(_))
        ));
        network.policies[1].rules[0].from = vec![
            Peer {
                pods: Some(Selector(labels(&[("tier", "checkout")]))),
                namespaces: None,
            },
            Peer {
                pods: None,
                namespaces: Some(Selector(labels(&[("team", "obs")]))),
            },
        ];
        assert!(matches!(
            network.evaluate("checkout"),
            Some(Verdict::Allowed(_))
        ));
        assert!(matches!(
            network.evaluate("prometheus"),
            Some(Verdict::Allowed(_))
        ));
        network.port = 9090;
        assert!(
            matches!(network.evaluate("checkout"), Some(Verdict::Blocked(_))),
            "ports restrict the rule"
        );
        assert_eq!(network.evaluate("nobody"), None);
    }
}
