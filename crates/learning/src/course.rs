//! Courses and tracks (ADR 0035). Everything a learner studies is a course:
//! a certification, a public-service exam, a language, public speaking. A
//! track is a named, ordered group of courses with one goal. It holds no
//! content or progress of its own, so a course can be in several tracks.
//!
//! Courses come from the catalog. This module owns what the catalog does not
//! say: the shelf a course sits on, the live practice it brings, and the
//! tracks the platform offers.

/// A shelf of the course catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Subject {
    pub key: &'static str,
    pub title_en: &'static str,
    pub title_pt: &'static str,
    /// Program identifiers on this shelf, in the order they are usually taken.
    pub courses: &'static [&'static str],
}

pub const SUBJECTS: [Subject; 6] = [
    Subject {
        key: "cloud-native",
        title_en: "Kubernetes and cloud native",
        title_pt: "Kubernetes e cloud native",
        courses: &[
            "kcna", "kcsa", "cka", "ckad", "cks", "ckne", "pca", "otca", "cca", "ica", "kca",
            "cgoa", "capa", "cba", "cnpa", "cnpe",
        ],
    },
    Subject {
        key: "linux",
        title_en: "Linux and systems",
        title_pt: "Linux e sistemas",
        courses: &["lfcs", "system-programming"],
    },
    Subject {
        key: "aws",
        title_en: "AWS",
        title_pt: "AWS",
        courses: &[
            "aws-cloud-practitioner",
            "aws-data-engineer-associate",
            "aws-machine-learning-engineer-associate",
            "aws-security-specialty",
        ],
    },
    Subject {
        key: "finance",
        title_en: "Investment analysis",
        title_pt: "Análise de investimentos",
        courses: &[
            "cnpi-cb",
            "cnpi-cg1",
            "cnpi-ct1",
            "cnpi-cr",
            "cnpi-cr-t",
            "cnpi-cr-p",
        ],
    },
    Subject {
        key: "public-service",
        title_en: "Public-service exams",
        title_pt: "Concursos públicos",
        courses: &["concurso-analista-ti"],
    },
    Subject {
        key: "communication",
        title_en: "Languages and speaking",
        title_pt: "Idiomas e oratória",
        courses: &["english-for-tech", "portuguese-at-work", "public-speaking"],
    },
];

/// The shelf of a program, or `None` for one the catalog added later.
pub fn subject(program: &str) -> Option<&'static Subject> {
    SUBJECTS
        .iter()
        .find(|subject| subject.courses.contains(&program))
}

/// Practice a course brings besides questions, mock exams and laboratories.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LivePractice {
    /// Role-play conversations in this language.
    Conversation { target: &'static str },
    /// Recorded speaking exercises with feedback.
    Speaking,
}

pub fn live_practice(program: &str) -> Option<LivePractice> {
    match program {
        "english-for-tech" => Some(LivePractice::Conversation { target: "en-US" }),
        "portuguese-at-work" => Some(LivePractice::Conversation { target: "pt-BR" }),
        "public-speaking" => Some(LivePractice::Speaking),
        _ => None,
    }
}

/// The course whose live practice this is, for the way back from it.
pub fn practice_course(practice: LivePractice) -> &'static str {
    match practice {
        LivePractice::Conversation { target: "pt-BR" } => "portuguese-at-work",
        LivePractice::Conversation { .. } => "english-for-tech",
        LivePractice::Speaking => "public-speaking",
    }
}

/// A group of courses with one goal, in study order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Track {
    pub key: &'static str,
    pub title_en: &'static str,
    pub title_pt: &'static str,
    pub goal_en: &'static str,
    pub goal_pt: &'static str,
    pub courses: &'static [&'static str],
}

/// Sources of the certification groups: the CNCF Kubestronaut program page and
/// the APIMEC certification rules, recorded in ADR 0035.
pub const TRACKS: [Track; 8] = [
    Track {
        key: "kubestronaut",
        title_en: "Kubestronaut",
        title_pt: "Kubestronaut",
        goal_en: "The five Kubernetes certifications the CNCF asks for, and CKNE, which it also asks for from 15 February 2027. The associate exams come first because the practical ones assume their vocabulary.",
        goal_pt: "As cinco certificações de Kubernetes que a CNCF exige, e a CKNE, que ela passa a exigir em 15 de fevereiro de 2027. As provas de nível associado vêm antes porque as práticas supõem esse vocabulário.",
        courses: &["kcna", "kcsa", "cka", "ckad", "cks", "ckne"],
    },
    Track {
        key: "golden-kubestronaut",
        title_en: "Golden Kubestronaut",
        title_pt: "Golden Kubestronaut",
        goal_en: "Every CNCF certification plus LFCS. It starts with Linux, goes through the Kubernetes core and ends with the platform exams.",
        goal_pt: "Todas as certificações da CNCF mais a LFCS. Começa no Linux, passa pelo núcleo de Kubernetes e termina nas provas de plataforma.",
        courses: &[
            "lfcs", "kcna", "kcsa", "cka", "ckad", "cks", "pca", "otca", "cca", "ica", "kca",
            "cgoa", "capa", "cba", "cnpa", "cnpe", "ckne",
        ],
    },
    Track {
        key: "aws-data-and-ml",
        title_en: "Data and machine learning on AWS",
        title_pt: "Dados e machine learning na AWS",
        goal_en: "From the vocabulary of the cloud to pipelines, and from pipelines to models in production.",
        goal_pt: "Do vocabulário da nuvem aos pipelines, e dos pipelines aos modelos em produção.",
        courses: &[
            "aws-cloud-practitioner",
            "aws-data-engineer-associate",
            "aws-machine-learning-engineer-associate",
        ],
    },
    Track {
        key: "cloud-security",
        title_en: "Cloud security",
        title_pt: "Segurança em nuvem",
        goal_en: "Threats and controls in Kubernetes first, then the same questions in an AWS account.",
        goal_pt: "Primeiro ameaças e controles no Kubernetes, depois as mesmas perguntas em uma conta AWS.",
        courses: &["kcsa", "cka", "cks", "aws-security-specialty"],
    },
    Track {
        key: "cnpi",
        title_en: "CNPI, fundamental analyst",
        title_pt: "CNPI, analista fundamentalista",
        goal_en: "The Brazilian Content and Global Content 1 exams.",
        goal_pt: "As provas de Conteúdo Brasileiro e Conteúdo Global 1.",
        courses: &["cnpi-cb", "cnpi-cg1"],
    },
    Track {
        key: "cnpi-t",
        title_en: "CNPI-T, technical analyst",
        title_pt: "CNPI-T, analista técnico",
        goal_en: "The Brazilian Content and Technical Content 1 exams.",
        goal_pt: "As provas de Conteúdo Brasileiro e Conteúdo Técnico 1.",
        courses: &["cnpi-cb", "cnpi-ct1"],
    },
    Track {
        key: "cnpi-p",
        title_en: "CNPI-P, full analyst",
        title_pt: "CNPI-P, analista pleno",
        goal_en: "The three exams. The Brazilian Content exam is shared with the other two titles.",
        goal_pt: "As três provas. A de Conteúdo Brasileiro também vale para os outros dois títulos.",
        courses: &["cnpi-cb", "cnpi-cg1", "cnpi-ct1"],
    },
    Track {
        key: "communication",
        title_en: "Speaking at work",
        title_pt: "Comunicação no trabalho",
        goal_en: "Explain a technical decision out loud, first in your own language and then in English.",
        goal_pt: "Explicar uma decisão técnica em voz alta, primeiro no seu idioma e depois em inglês.",
        courses: &["public-speaking", "english-for-tech"],
    },
];

/// The tracks that include a program, for its course page.
pub fn tracks_with(program: &str) -> impl Iterator<Item = &'static Track> {
    TRACKS
        .iter()
        .filter(move |track| track.courses.contains(&program))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn a_course_sits_on_one_shelf_and_tracks_only_use_shelved_courses() {
        let shelved: Vec<_> = SUBJECTS
            .iter()
            .flat_map(|subject| subject.courses)
            .collect();
        let unique: BTreeSet<_> = shelved.iter().collect();
        assert_eq!(shelved.len(), unique.len());
        for track in TRACKS {
            let courses: BTreeSet<_> = track.courses.iter().collect();
            assert_eq!(courses.len(), track.courses.len(), "{}", track.key);
            assert!(courses.len() > 1, "{} groups courses", track.key);
            assert!(
                courses.iter().all(|course| subject(course).is_some()),
                "{}",
                track.key
            );
        }
    }

    #[test]
    fn every_course_package_is_on_a_shelf() {
        let programs =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs");
        let mut found = 0;
        for family in std::fs::read_dir(programs).unwrap() {
            for package in std::fs::read_dir(family.unwrap().path()).unwrap() {
                let Ok(text) =
                    std::fs::read_to_string(package.unwrap().path().join("coverage.json"))
                else {
                    continue;
                };
                let coverage: serde_json::Value = serde_json::from_str(&text).unwrap();
                let program = coverage["program"].as_str().unwrap();
                assert!(subject(program).is_some(), "{program} has no shelf");
                found += 1;
            }
        }
        assert!(found >= 29, "found {found} packages");
    }

    #[test]
    fn live_practice_leads_back_to_its_course() {
        for subject in SUBJECTS {
            for course in subject.courses {
                if let Some(practice) = live_practice(course) {
                    assert_eq!(practice_course(practice), *course);
                }
            }
        }
    }
}
