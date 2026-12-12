//! Renders screens from fixture data to static HTML for visual review, for
//! screens that need infrastructure to reach in a browser (a Kubernetes mock
//! exam needs kind clusters). Serve the output folder over HTTP, with
//! `/style.css` copied in, and screenshot it.
//!
//! cargo run -p learning-web --features ssr --example fixture_screens -- DIR

use learning_domain::examination::AccessProfile;
use learning_web::{
    LabCriterionResult, Link, Locale, Page,
    lesson_page::{Completion, LessonContext, TopicLab},
    notebook_page::{NoteEditor, NotebookIndex, NotebookItem},
    practical_exam_tasks::{AttemptScore, ExamCheck, ExamReview, ExamTask, LessonLink},
    practical_examination::{PracticalExam, PracticalResult},
};

fn task(ordinal: u32, title: &str, domain: &str, weight: u32, context: &str) -> ExamTask {
    ExamTask {
        ordinal,
        id: format!("task-{ordinal}"),
        title: title.into(),
        instructions: format!(
            "In namespace shop, {}. Save your manifest to /opt/answers/{ordinal:02}/manifest.yaml.",
            title.to_lowercase()
        ),
        context: context.into(),
        weight,
        domain: domain.into(),
        flagged: ordinal == 3,
        draft: if ordinal == 2 {
            "Check the labels first; the policy selects tier=payments.".into()
        } else {
            String::new()
        },
        revision: 1,
        viewed_seconds: 300 + ordinal * 97,
        checks: None,
        csrf: Some("draft-csrf".into()),
        solution: None,
        lesson: None,
    }
}

fn tasks() -> Vec<ExamTask> {
    vec![
        task(
            1,
            "Scale the web Deployment to 5 replicas",
            "Workloads",
            8,
            "k8s-c1",
        ),
        task(
            2,
            "Allow only checkout to reach payments on 8443",
            "Services and networking",
            12,
            "k8s-c2",
        ),
        task(
            3,
            "Repair the NotReady worker node",
            "Troubleshooting",
            15,
            "k8s-c3",
        ),
        task(
            4,
            "Bind a PersistentVolumeClaim for the reports database",
            "Storage",
            10,
            "k8s-c1",
        ),
        task(
            5,
            "Create a Role that lets the deployer update Deployments",
            "Cluster architecture",
            9,
            "k8s-c2",
        ),
        task(
            6,
            "Take an etcd snapshot to /opt/backup/etcd.db",
            "Cluster architecture",
            14,
            "k8s-c3",
        ),
        task(
            7,
            "Expose the api Deployment with a ClusterIP Service",
            "Services and networking",
            8,
            "k8s-c1",
        ),
        task(
            8,
            "Find why the reports Pod is CrashLoopBackOff",
            "Troubleshooting",
            12,
            "k8s-c2",
        ),
        task(
            9,
            "Route /api and /web through an Ingress",
            "Services and networking",
            12,
            "k8s-c1",
        ),
    ]
}

fn open_exam() -> PracticalExam {
    PracticalExam {
        id: "attempt-uuid".into(),
        title: "CKA mock exam B".into(),
        state: "ready".into(),
        access_profile: AccessProfile::TimedPractice,
        instructions: "Solve the tasks in any order. Switch to each task's cluster first.".into(),
        remaining_seconds: 3600 + 47 * 60 + 12,
        submit_csrf: Some("submit-csrf".into()),
        terminal_csrf: Some("terminal-csrf".into()),
        result: None,
        tasks: tasks(),
        current: 2,
        review: None,
        review_window: None,
    }
}

fn graded_exam() -> PracticalExam {
    let mut tasks = tasks();
    let mut criteria = Vec::new();
    for task in &mut tasks {
        task.csrf = None;
        let checks = vec![
            ExamCheck {
                id: "state".into(),
                description: "the resource has the requested state".into(),
                points: 60,
            },
            ExamCheck {
                id: "works".into(),
                description: "the workload answers as asked".into(),
                points: 40,
            },
        ];
        for check in &checks {
            let possible = task.weight * check.points;
            let earned = match (task.ordinal, check.id.as_str()) {
                (3 | 8, _) => 0,
                (6, "works") => 0,
                _ => possible,
            };
            criteria.push(LabCriterionResult {
                path: format!("{}/{}", task.id, check.id),
                earned,
                possible,
            });
        }
        task.checks = Some(checks);
        task.solution = Some("kubectl -n shop scale deployment/web --replicas=5".into());
        task.lesson = Some(LessonLink {
            edition: "edition".into(),
            title: format!("Lesson on {}", task.domain),
        });
    }
    let score = criteria.iter().map(|c| c.earned).sum::<u32>() / 100;
    PracticalExam {
        state: "completed".into(),
        remaining_seconds: 0,
        submit_csrf: None,
        terminal_csrf: None,
        result: Some(PracticalResult {
            score,
            maximum: 100,
            criteria,
        }),
        tasks,
        current: 0,
        review: Some(ExamReview {
            attempts: vec![
                AttemptScore {
                    at: "2026-11-02".into(),
                    score: 58,
                    maximum: 100,
                    current: false,
                },
                AttemptScore {
                    at: "2026-11-14".into(),
                    score: 64,
                    maximum: 100,
                    current: false,
                },
                AttemptScore {
                    at: "2026-12-05".into(),
                    score,
                    maximum: 100,
                    current: true,
                },
            ],
            missed: 5,
            cards: 0,
            csrf: "cards-csrf".into(),
            passing: Some(66),
        }),
        ..open_exam()
    }
}

/// The end of a CKS lesson: questions and the lab of its topic.
fn finished_lesson() -> Page {
    Page::Lesson {
        edition: "edition-uuid".into(),
        program: Link {
            id: "program-uuid".into(),
            title: "Certified Kubernetes Security Specialist".into(),
        },
        title: "Negar egress por padrão sem quebrar o DNS".into(),
        body: "Uma NetworkPolicy de egress isola os Pods selecionados para todo tráfego de saída que ela não liberar.\n\n## Liberar só o DNS\n\nPermita UDP e TCP na porta 53 e nada mais.".into(),
        sources: vec!["https://kubernetes.io/docs/concepts/services-networking/network-policies/".into()],
        revision: 1,
        study: None,
        highlights: None,
        context: Box::new(LessonContext {
            labs: 1,
            questions: 12,
            completion: Some(Completion {
                completed_on: Some("2026-12-05".into()),
                csrf: "c".into(),
            }),
            topic_labs: vec![TopicLab {
                scenario: "scenario-uuid".into(),
                request: "request-uuid".into(),
                csrf: "launch".into(),
                title: "Deny egress by default but keep DNS".into(),
                cluster: true,
                nodes: Some(2),
                minutes: Some(30),
            }],
            ..Default::default()
        }),
    }
}

fn item(
    kind: &str,
    title: &str,
    excerpt: &str,
    tags: &[&str],
    lesson: Option<&str>,
    day: &str,
) -> NotebookItem {
    NotebookItem {
        kind: kind.into(),
        title: title.into(),
        excerpt: excerpt.into(),
        tags: tags.iter().map(|&tag| tag.into()).collect(),
        href: "#".into(),
        lesson: lesson.map(Into::into),
        updated_on: day.into(),
    }
}

/// The notebook library with every kind of document.
fn notebook() -> Page {
    Page::Notebook(Box::new(NotebookIndex {
        items: vec![
            item(
                "excalidraw",
                "Arquitetura do control plane",
                "",
                &[],
                Some("Componentes do cluster"),
                "2026-12-05",
            ),
            item(
                "note",
                "Checklist pós-apply de NetworkPolicy",
                "Conferir o seletor do Pod, liberar o DNS na porta 53 e testar com um Pod temporário antes de seguir.",
                &["cks", "rede"],
                None,
                "2026-12-04",
            ),
            item(
                "lesson-note",
                "etcd: backup e restore passo a passo",
                "ETCDCTL_API=3 etcdctl snapshot save com --cacert, --cert e --key; o restore cria um novo data-dir.",
                &["etcd"],
                Some("Backup do etcd"),
                "2026-12-02",
            ),
            item(
                "drawio",
                "Topologia do namespace loja",
                "",
                &[],
                Some("Services e Ingress"),
                "2026-11-28",
            ),
            item(
                "note",
                "Pesos do CKA",
                "Onde estudar primeiro Os domínios com mais peso pedem mais horas. Domínio Peso Troubleshooting 30%",
                &["cka", "exame"],
                None,
                "2026-11-27",
            ),
        ],
        kind: None,
        query: String::new(),
        tag: None,
        tags: vec![
            ("cks".into(), 4),
            ("etcd".into(), 3),
            ("cka".into(), 2),
            ("rede".into(), 2),
            ("exame".into(), 1),
        ],
        import_csrf: "i".into(),
    }))
}

/// A saved note with a table, a callout and a chart beside its preview.
fn note() -> Page {
    Page::NoteEditor(Box::new(NoteEditor {
        id: "note-uuid".into(),
        title: "Pesos do CKA".into(),
        body: "## Onde estudar primeiro\n\nOs domínios com mais peso pedem mais horas.\n\n```chart\nbar\ntitle: Pesos do CKA\nunit: %\nTroubleshooting, 30\nArquitetura, 25\nRedes, 20\nWorkloads, 15\nArmazenamento, 10\n```\n\n> [!TIP] Dica\n> Troubleshooting cobra kubectl describe e logs.\n\n| Domínio | Peso |\n| --- | --- |\n| Troubleshooting | 30% |\n| Arquitetura | 25% |".into(),
        tags: "cka exame".into(),
        revision: 3,
        csrf: "c".into(),
        ..Default::default()
    }))
}

/// The connections graph from a small but realistic set of items, laid out
/// by the same rules as the server.
fn connections_graph(focus: Option<&str>, view: &str) -> Page {
    use learning_domain::connections::{Graph, Item, Kind, item_id};
    use learning_web::connections_page::{Entry, Request, present};
    let lesson = |program: &str, id: &str, title: &str, text: &str| Item {
        id: item_id(Kind::Lesson, &format!("{program}/{id}")),
        kind: Kind::Lesson,
        title: title.into(),
        track: Some(program.into()),
        parent: None,
        text: text.into(),
    };
    let own =
        |kind: Kind, n: u32, title: &str, track: Option<&str>, parent: Option<&str>, text: &str| {
            Item {
                id: item_id(kind, &format!("00000000-0000-4000-8000-{n:012}")),
                kind,
                title: title.into(),
                track: track.map(str::to_owned),
                parent: parent.map(str::to_owned),
                text: text.into(),
            }
        };
    let net = "NetworkPolicy isola o tráfego de entrada e saída dos Pods selecionados; ingress e egress são negados até que uma política libere a origem por podSelector ou namespaceSelector.";
    let items = vec![
        lesson("cka", "networkpolicy", "NetworkPolicy", net),
        lesson(
            "cka",
            "services",
            "Services",
            "Um Service dá aos Pods um IP virtual estável e um nome DNS; o kube-proxy encaminha o tráfego para os Pods selecionados.",
        ),
        lesson(
            "cka",
            "ingress",
            "Ingress",
            "O Ingress roteia tráfego HTTP externo para Services pelo host e pelo caminho, com terminação TLS no controlador.",
        ),
        lesson(
            "cka",
            "coredns",
            "CoreDNS",
            "O CoreDNS resolve nomes de Services e Pods no cluster; falhas de DNS aparecem como timeouts nos Pods.",
        ),
        lesson(
            "cka",
            "rbac",
            "RBAC",
            "Roles e ClusterRoles concedem verbos sobre recursos; RoleBindings ligam permissões a usuários e ServiceAccounts pelo privilégio mínimo.",
        ),
        lesson(
            "cka",
            "etcd-backup",
            "Backup do etcd",
            "O etcdctl snapshot save grava o estado do cluster; o restore cria um novo data-dir com certificados da CA.",
        ),
        lesson(
            "aws",
            "security-groups",
            "Security Groups",
            "Security groups isolam instâncias: tráfego de entrada e saída é negado até que uma regra libere a origem por grupo ou bloco CIDR.",
        ),
        lesson(
            "aws",
            "iam",
            "IAM",
            "Políticas do IAM concedem ações sobre recursos a usuários e funções pelo privilégio mínimo; nada é permitido sem uma política.",
        ),
        lesson(
            "aws",
            "vpc",
            "VPC e sub-redes",
            "Uma VPC isola a rede com sub-redes, tabelas de rotas e gateways; o tráfego entre sub-redes segue as rotas.",
        ),
        lesson(
            "concurso",
            "revogacao",
            "Revogação ou anulação",
            "A revogação retira um ato válido por conveniência; a anulação retira um ato ilegal, com efeitos retroativos.",
        ),
        own(
            Kind::Note,
            1,
            "Selecionou, isolou",
            Some("cka"),
            Some("l:cka/networkpolicy"),
            "Isolamento é por Pod, não por namespace. Selecionou, isolou.",
        ),
        own(
            Kind::Note,
            2,
            "Checklist pós-apply",
            None,
            None,
            "Depois de aplicar uma NetworkPolicy, testar o DNS dos Services com um Pod temporário.",
        ),
        own(
            Kind::Note,
            3,
            "Defesa em camadas",
            None,
            None,
            "Menor privilégio no RBAC e no IAM; NetworkPolicy e Security Groups filtram tráfego em camadas diferentes.",
        ),
        own(
            Kind::Highlight,
            4,
            "“união de tudo que as políticas liberam”",
            Some("cka"),
            Some("l:cka/networkpolicy"),
            "união de tudo que as políticas que o selecionam liberam",
        ),
        own(
            Kind::Highlight,
            5,
            "“restore cria um novo data-dir”",
            Some("cka"),
            Some("l:cka/etcd-backup"),
            "restore cria um novo data-dir",
        ),
        own(
            Kind::Question,
            6,
            "Simulado A · tarefa 7",
            Some("cka"),
            Some("l:cka/networkpolicy"),
            "Libere só checkout para pagamentos na porta 8443.",
        ),
        own(
            Kind::Question,
            7,
            "Ato discricionário pode ser revogado?",
            Some("concurso"),
            Some("l:concurso/revogacao"),
            "Revogação de ato discricionário por conveniência.",
        ),
        own(
            Kind::Drawing,
            8,
            "Topologia do namespace loja",
            None,
            None,
            "",
        ),
    ];
    let background = [false; 18];
    let entries: Vec<Entry> = items
        .iter()
        .zip(background)
        .map(|(item, background)| Entry {
            open: format!("/pt-BR/open/{}", item.id),
            cards: (item.kind == Kind::Lesson).then(|| "/pt-BR/lessons/e1/cards/new".to_owned()),
            note_links: None,
            background,
        })
        .collect();
    let links = vec![(
        "l:cka/services".to_owned(),
        "n:00000000-0000-4000-8000-000000000002".to_owned(),
    )];
    let graph = Graph::build(items, &links);
    let programs = [
        ("cka", "Kubernetes CKA"),
        ("aws", "AWS SAA"),
        ("concurso", "Concurso"),
    ]
    .into_iter()
    .map(|(id, name)| (id.to_owned(), name.to_owned()))
    .collect();
    let request = Request {
        focus: focus.map(str::to_owned),
        view: Some(view.to_owned()),
        query: String::new(),
        kinds: None,
        bridges: false,
    };
    Page::ConnectionsGraph(Box::new(present(
        Locale::Portuguese,
        &graph,
        &entries,
        &programs,
        &links,
        request,
        "fixture".into(),
    )))
}

fn write(dir: &std::path::Path, name: &str, locale: Locale, page: Page) {
    let body = learning_web::render(locale, page);
    let html = format!(
        r#"<!doctype html><html lang="{}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{name}</title><link rel="stylesheet" href="/style.css"></head><body>{body}</body></html>"#,
        locale.code()
    );
    std::fs::write(dir.join(format!("{name}.html")), html).expect("the folder is writable");
}

fn main() {
    let dir = std::env::args().nth(1).expect("usage: fixture_screens DIR");
    let dir = std::path::Path::new(&dir);
    std::fs::create_dir_all(dir).expect("the folder can be created");
    write(
        dir,
        "exam-open",
        Locale::Portuguese,
        Page::PracticalExam(Box::new(open_exam())),
    );
    write(
        dir,
        "exam-result",
        Locale::Portuguese,
        Page::PracticalExam(Box::new(graded_exam())),
    );
    write(dir, "lesson-next", Locale::Portuguese, finished_lesson());
    write(dir, "notebook", Locale::Portuguese, notebook());
    write(dir, "note-editor", Locale::Portuguese, note());
    write(
        dir,
        "graph",
        Locale::Portuguese,
        connections_graph(Some("l:cka/networkpolicy"), "all"),
    );
    write(
        dir,
        "graph-neighbors",
        Locale::Portuguese,
        connections_graph(Some("l:cka/networkpolicy"), "neighbors"),
    );
    write(
        dir,
        "graph-empty",
        Locale::Portuguese,
        connections_graph(None, "all"),
    );
}
