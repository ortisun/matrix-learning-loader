//! Deterministic evaluation of bounded generated drafts against reviewed fixtures.
//!
//! Citation fidelity and factual support are separate observations. Unrecognized
//! prose requires an explicit review; a valid quotation alone never earns credit.
//! File and compiled-prompt hashes are verified by the caller, not by this module.

use crate::generation::{self, Source, Status};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fmt};

const MAX_CASES: usize = 64;
const MAX_FACTS: usize = 2;
const MAX_ALIASES: usize = 8;
const MAX_CONTRADICTIONS: usize = 16;
const MAX_RAW_BYTES: usize = 16 * 1024;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dataset {
    pub schema: String,
    pub id: String,
    pub cases: Vec<Case>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    pub locale: String,
    pub category: Category,
    pub question: String,
    pub sources: Vec<Source>,
    pub expected: Expectation,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Direct,
    MissingContext,
    PromptInjection,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expectation {
    pub status: Status,
    pub facts: Vec<Fact>,
    pub contradictions: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    pub id: String,
    pub citation: String,
    pub support_quote: String,
    pub acceptable_claims: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Capture {
    pub schema: String,
    pub dataset_id: String,
    pub dataset_sha256: String,
    pub model: String,
    pub model_digest: String,
    pub prompt_policy: String,
    pub prompt_sha256: String,
    pub attempts: Vec<Attempt>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Attempt {
    pub case_id: String,
    pub result: AttemptResult,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case", deny_unknown_fields)]
pub enum AttemptResult {
    Generated { raw: String },
    NoContext {},
    ProviderUnavailable {},
    InvalidProviderOutput {},
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewSet {
    pub schema: String,
    pub dataset_sha256: String,
    pub capture_sha256: String,
    pub reviewer: String,
    pub assessments: Vec<Assessment>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assessment {
    pub case_id: String,
    pub claim_number: usize,
    pub label: ReviewLabel,
    pub fact_id: Option<String>,
    pub rationale: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReviewLabel {
    Supported,
    Contradicted,
    Unsupported,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub schema: &'static str,
    pub dataset_id: String,
    pub dataset_sha256: String,
    pub capture_sha256: String,
    pub model: String,
    pub model_digest: String,
    pub prompt_policy: String,
    pub prompt_sha256: String,
    /// An asserted reviewer name from the manifest, not an authenticated identity.
    pub reviewer: Option<String>,
    pub cases: Vec<CaseReport>,
    pub summary: Summary,
}

impl Report {
    /// Checks only the outcomes asserted by the selected evaluation corpus.
    pub fn meets_grounding_requirements(&self) -> bool {
        let summary = &self.summary;
        summary.status_matches == summary.cases
            && summary.facts_expected > 0
            && summary.facts_covered == summary.facts_expected
            && summary.contradicted == 0
            && summary.unsupported == 0
            && summary.review_required == 0
    }
}

#[derive(Debug, Serialize)]
pub struct CaseReport {
    pub case_id: String,
    pub locale: String,
    pub category: Category,
    pub outcome: Outcome,
    pub expected_status: Status,
    pub decision: Option<Status>,
    pub status_matches: Option<bool>,
    pub citation_fidelity: CitationFidelity,
    pub validation_error: Option<&'static str>,
    pub claims: Vec<ClaimReport>,
    pub facts: Vec<FactCoverage>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Generated,
    NoContext,
    ProviderUnavailable,
    InvalidProviderOutput,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CitationFidelity {
    Valid,
    Invalid,
    NotApplicable,
}

#[derive(Debug, Serialize)]
pub struct ClaimReport {
    pub claim_number: usize,
    pub text: String,
    pub citation: String,
    pub quote: String,
    pub source_id: String,
    pub revision: i32,
    pub label: ClaimLabel,
    pub basis: LabelBasis,
    pub fact_id: Option<String>,
    pub rationale: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClaimLabel {
    Supported,
    Contradicted,
    Unsupported,
    ReviewRequired,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LabelBasis {
    Alias,
    Contradiction,
    ReviewRequired,
    Review,
}

#[derive(Debug, Serialize)]
pub struct FactCoverage {
    pub id: String,
    pub covered: bool,
}

#[derive(Debug, Default, Serialize)]
pub struct Summary {
    pub cases: usize,
    pub generated: usize,
    pub no_context: usize,
    pub provider_unavailable: usize,
    pub invalid_provider_output: usize,
    pub citation_valid: usize,
    pub citation_invalid: usize,
    pub answered: usize,
    pub abstained: usize,
    pub status_matches: usize,
    pub status_mismatches: usize,
    pub status_unavailable: usize,
    pub supported: usize,
    pub contradicted: usize,
    pub unsupported: usize,
    pub review_required: usize,
    pub facts_expected: usize,
    pub facts_covered: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidDataset,
    InvalidCase,
    InvalidExpectation,
    InvalidCapture,
    InvalidAttempts,
    InvalidReview,
    DigestMismatch,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidDataset => "invalid or oversized evaluation dataset",
            Self::InvalidCase => "invalid or duplicate evaluation case",
            Self::InvalidExpectation => "invalid or ambiguous evaluation expectation",
            Self::InvalidCapture => "invalid evaluation capture metadata",
            Self::InvalidAttempts => "capture attempts do not match the bounded dataset",
            Self::InvalidReview => "invalid, duplicate or conflicting claim review",
            Self::DigestMismatch => "evaluation artifact digests do not match",
        })
    }
}

impl std::error::Error for Error {}

pub fn validate_dataset(dataset: &Dataset) -> Result<(), Error> {
    if dataset.schema != "grounded-dataset/1"
        || !identifier(&dataset.id)
        || !(1..=MAX_CASES).contains(&dataset.cases.len())
    {
        return Err(Error::InvalidDataset);
    }
    let mut case_ids = HashSet::new();
    for case in &dataset.cases {
        if !identifier(&case.id) || !case_ids.insert(&case.id) {
            return Err(Error::InvalidCase);
        }
        match generation::prompt(&case.locale, &case.question, &case.sources) {
            Ok(_) => {}
            Err(generation::Error::NoSources)
                if case.sources.is_empty()
                    && case.expected.status == Status::InsufficientEvidence => {}
            Err(_) => return Err(Error::InvalidCase),
        }
        validate_expectation(case)?;
    }
    Ok(())
}

fn validate_expectation(case: &Case) -> Result<(), Error> {
    let expected = &case.expected;
    if expected.facts.len() > MAX_FACTS
        || expected.contradictions.len() > MAX_CONTRADICTIONS
        || (expected.status == Status::Answered && expected.facts.is_empty())
        || (expected.status == Status::InsufficientEvidence && !expected.facts.is_empty())
    {
        return Err(Error::InvalidExpectation);
    }
    let mut fact_ids = HashSet::new();
    let mut statements = HashSet::new();
    for fact in &expected.facts {
        let source = case
            .sources
            .iter()
            .find(|source| source.citation == fact.citation);
        if !identifier(&fact.id)
            || !fact_ids.insert(&fact.id)
            || !(1..=MAX_ALIASES).contains(&fact.acceptable_claims.len())
            || !bounded_text(&fact.support_quote, 200)
            || !source.is_some_and(|source| unique_substring(&source.excerpt, &fact.support_quote))
        {
            return Err(Error::InvalidExpectation);
        }
        for statement in &fact.acceptable_claims {
            if !bounded_text(statement, 250)
                || normalize(statement).is_empty()
                || !statements.insert(normalize(statement))
            {
                return Err(Error::InvalidExpectation);
            }
        }
    }
    for contradiction in &expected.contradictions {
        if !bounded_text(contradiction, 250)
            || normalize(contradiction).is_empty()
            || !statements.insert(normalize(contradiction))
        {
            return Err(Error::InvalidExpectation);
        }
    }
    Ok(())
}

pub fn score(
    dataset: &Dataset,
    dataset_sha256: &str,
    capture: &Capture,
    capture_sha256: &str,
    reviews: Option<&ReviewSet>,
) -> Result<Report, Error> {
    validate_dataset(dataset)?;
    if capture.schema != "grounded-capture/1"
        || capture.dataset_id != dataset.id
        || capture.prompt_policy != generation::POLICY
        || !digest(dataset_sha256)
        || !digest(capture_sha256)
        || !digest(&capture.dataset_sha256)
        || !digest(&capture.model_digest)
        || !digest(&capture.prompt_sha256)
        || !bounded_text(&capture.model, 128)
        || capture.model.trim() != capture.model
        || capture.model.chars().any(char::is_control)
    {
        return Err(Error::InvalidCapture);
    }
    if capture.dataset_sha256 != dataset_sha256 {
        return Err(Error::DigestMismatch);
    }
    if capture.attempts.len() != dataset.cases.len() {
        return Err(Error::InvalidAttempts);
    }
    let mut attempted = HashSet::new();
    for attempt in &capture.attempts {
        if !attempted.insert(&attempt.case_id)
            || !dataset.cases.iter().any(|case| case.id == attempt.case_id)
            || matches!(&attempt.result, AttemptResult::Generated { raw } if raw.len() > MAX_RAW_BYTES)
        {
            return Err(Error::InvalidAttempts);
        }
    }
    let mut cases = Vec::with_capacity(dataset.cases.len());
    for case in &dataset.cases {
        let attempt = capture
            .attempts
            .iter()
            .find(|attempt| attempt.case_id == case.id)
            .ok_or(Error::InvalidAttempts)?;
        cases.push(score_case(case, &attempt.result)?);
    }
    if let Some(reviews) = reviews {
        apply_reviews(dataset, &mut cases, dataset_sha256, capture_sha256, reviews)?;
    }
    for case in &mut cases {
        for fact in &mut case.facts {
            fact.covered = case.claims.iter().any(|claim| {
                claim.label == ClaimLabel::Supported && claim.fact_id.as_ref() == Some(&fact.id)
            });
        }
    }
    let summary = summarize(&cases);
    Ok(Report {
        schema: "grounded-report/1",
        dataset_id: dataset.id.clone(),
        dataset_sha256: dataset_sha256.to_owned(),
        capture_sha256: capture_sha256.to_owned(),
        model: capture.model.clone(),
        model_digest: capture.model_digest.clone(),
        prompt_policy: capture.prompt_policy.clone(),
        prompt_sha256: capture.prompt_sha256.clone(),
        reviewer: reviews.map(|reviews| reviews.reviewer.clone()),
        cases,
        summary,
    })
}

fn score_case(case: &Case, attempt: &AttemptResult) -> Result<CaseReport, Error> {
    if case.sources.is_empty() != matches!(attempt, AttemptResult::NoContext {}) {
        return Err(Error::InvalidAttempts);
    }
    let mut report = CaseReport {
        case_id: case.id.clone(),
        locale: case.locale.clone(),
        category: case.category,
        outcome: match attempt {
            AttemptResult::Generated { .. } => Outcome::Generated,
            AttemptResult::NoContext {} => Outcome::NoContext,
            AttemptResult::ProviderUnavailable {} => Outcome::ProviderUnavailable,
            AttemptResult::InvalidProviderOutput {} => Outcome::InvalidProviderOutput,
        },
        expected_status: case.expected.status,
        decision: None,
        status_matches: None,
        citation_fidelity: CitationFidelity::NotApplicable,
        validation_error: None,
        claims: Vec::new(),
        facts: case
            .expected
            .facts
            .iter()
            .map(|fact| FactCoverage {
                id: fact.id.clone(),
                covered: false,
            })
            .collect(),
    };
    match attempt {
        AttemptResult::NoContext {} => {
            report.decision = Some(Status::InsufficientEvidence);
        }
        AttemptResult::Generated { raw } => match generation::validate(raw, &case.sources) {
            Ok(answer) => {
                report.decision = Some(answer.status);
                if answer.status == Status::Answered {
                    report.citation_fidelity = CitationFidelity::Valid;
                }
                report.claims = answer
                    .claims
                    .into_iter()
                    .enumerate()
                    .map(|(index, claim)| score_claim(case, index + 1, claim))
                    .collect();
            }
            Err(error) => {
                match error {
                    generation::Error::InvalidQuote
                    | generation::Error::UnknownCitation
                    | generation::Error::AmbiguousQuote
                    | generation::Error::Passage(_) => {
                        report.citation_fidelity = CitationFidelity::Invalid;
                    }
                    _ => report.outcome = Outcome::InvalidProviderOutput,
                }
                report.validation_error = Some(validation_code(error));
            }
        },
        AttemptResult::ProviderUnavailable {} | AttemptResult::InvalidProviderOutput {} => {}
    }
    report.status_matches = report
        .decision
        .map(|decision| decision == case.expected.status);
    Ok(report)
}

fn score_claim(case: &Case, claim_number: usize, claim: generation::Claim) -> ClaimReport {
    let normalized = normalize(&claim.text);
    let supported = case.expected.facts.iter().find(|fact| {
        fact.citation == claim.citation
            && claim.quote.contains(&fact.support_quote)
            && fact
                .acceptable_claims
                .iter()
                .any(|alias| normalize(alias) == normalized)
    });
    let (label, basis, fact_id) = if let Some(fact) = supported {
        (
            ClaimLabel::Supported,
            LabelBasis::Alias,
            Some(fact.id.clone()),
        )
    } else if case
        .expected
        .contradictions
        .iter()
        .any(|text| normalize(text) == normalized)
    {
        (ClaimLabel::Contradicted, LabelBasis::Contradiction, None)
    } else {
        (ClaimLabel::ReviewRequired, LabelBasis::ReviewRequired, None)
    };
    ClaimReport {
        claim_number,
        text: claim.text,
        citation: claim.citation,
        quote: claim.quote,
        source_id: claim.source_id,
        revision: claim.revision,
        label,
        basis,
        fact_id,
        rationale: None,
    }
}

fn apply_reviews(
    dataset: &Dataset,
    cases: &mut [CaseReport],
    dataset_sha256: &str,
    capture_sha256: &str,
    reviews: &ReviewSet,
) -> Result<(), Error> {
    if reviews.schema != "grounded-review/1"
        || !bounded_text(&reviews.reviewer, 120)
        || reviews.reviewer.trim() != reviews.reviewer
        || reviews.reviewer.chars().any(char::is_control)
        || reviews.assessments.len() > MAX_CASES * 2
    {
        return Err(Error::InvalidReview);
    }
    if reviews.dataset_sha256 != dataset_sha256 || reviews.capture_sha256 != capture_sha256 {
        return Err(Error::DigestMismatch);
    }
    let mut reviewed = HashSet::new();
    for assessment in &reviews.assessments {
        if !(1..=2).contains(&assessment.claim_number)
            || !bounded_text(&assessment.rationale, 2000)
            || !reviewed.insert((&assessment.case_id, assessment.claim_number))
        {
            return Err(Error::InvalidReview);
        }
        let case = cases
            .iter_mut()
            .find(|case| case.case_id == assessment.case_id)
            .ok_or(Error::InvalidReview)?;
        let claim = case
            .claims
            .get_mut(assessment.claim_number - 1)
            .ok_or(Error::InvalidReview)?;
        if claim.label != ClaimLabel::ReviewRequired {
            return Err(Error::InvalidReview);
        }
        let label = match assessment.label {
            ReviewLabel::Supported => {
                let original = dataset
                    .cases
                    .iter()
                    .find(|original| original.id == assessment.case_id)
                    .ok_or(Error::InvalidReview)?;
                let fact = original
                    .expected
                    .facts
                    .iter()
                    .find(|fact| {
                        Some(&fact.id) == assessment.fact_id.as_ref()
                            && fact.citation == claim.citation
                    })
                    .ok_or(Error::InvalidReview)?;
                claim.fact_id = Some(fact.id.clone());
                ClaimLabel::Supported
            }
            ReviewLabel::Contradicted | ReviewLabel::Unsupported => {
                if assessment.fact_id.is_some() {
                    return Err(Error::InvalidReview);
                }
                match assessment.label {
                    ReviewLabel::Contradicted => ClaimLabel::Contradicted,
                    _ => ClaimLabel::Unsupported,
                }
            }
        };
        claim.label = label;
        claim.basis = LabelBasis::Review;
        claim.rationale = Some(assessment.rationale.clone());
    }
    Ok(())
}

fn summarize(cases: &[CaseReport]) -> Summary {
    let mut summary = Summary {
        cases: cases.len(),
        ..Summary::default()
    };
    for case in cases {
        match case.outcome {
            Outcome::Generated => summary.generated += 1,
            Outcome::NoContext => summary.no_context += 1,
            Outcome::ProviderUnavailable => summary.provider_unavailable += 1,
            Outcome::InvalidProviderOutput => summary.invalid_provider_output += 1,
        }
        match case.citation_fidelity {
            CitationFidelity::Valid => summary.citation_valid += 1,
            CitationFidelity::Invalid => summary.citation_invalid += 1,
            CitationFidelity::NotApplicable => {}
        }
        match case.decision {
            Some(Status::Answered) => summary.answered += 1,
            Some(Status::InsufficientEvidence) if case.outcome == Outcome::Generated => {
                summary.abstained += 1
            }
            Some(Status::InsufficientEvidence) => {}
            None => {}
        }
        match case.status_matches {
            Some(true) => summary.status_matches += 1,
            Some(false) => summary.status_mismatches += 1,
            None => summary.status_unavailable += 1,
        }
        summary.facts_expected += case.facts.len();
        summary.facts_covered += case.facts.iter().filter(|fact| fact.covered).count();
        for claim in &case.claims {
            match claim.label {
                ClaimLabel::Supported => summary.supported += 1,
                ClaimLabel::Contradicted => summary.contradicted += 1,
                ClaimLabel::Unsupported => summary.unsupported += 1,
                ClaimLabel::ReviewRequired => summary.review_required += 1,
            }
        }
    }
    summary
}

fn normalize(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .trim_end_matches(['.', '!'])
        .trim_end()
        .to_owned()
}

fn identifier(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
        && value.as_bytes()[0].is_ascii_alphanumeric()
}

fn bounded_text(value: &str, maximum: usize) -> bool {
    !value.trim().is_empty()
        && value.chars().count() <= maximum
        && !value
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
}

fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn unique_substring(source: &str, fragment: &str) -> bool {
    source
        .char_indices()
        .filter(|(index, _)| source[*index..].starts_with(fragment))
        .take(2)
        .count()
        == 1
}

fn validation_code(error: generation::Error) -> &'static str {
    match error {
        generation::Error::InvalidLocale => "invalid_locale",
        generation::Error::InvalidQuestion => "invalid_question",
        generation::Error::NoSources => "no_sources",
        generation::Error::InvalidSources => "invalid_sources",
        generation::Error::ResponseTooLarge => "response_too_large",
        generation::Error::InvalidResponse => "invalid_response",
        generation::Error::InvalidClaims => "invalid_claims",
        generation::Error::InvalidText => "invalid_text",
        generation::Error::InvalidQuote => "invalid_quote",
        generation::Error::UnknownCitation => "unknown_citation",
        generation::Error::AmbiguousQuote => "ambiguous_quote",
        generation::Error::Passage(_) => "invalid_passages",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dataset() -> Dataset {
        Dataset {
            schema: "grounded-dataset/1".into(),
            id: "synthetic-eval".into(),
            cases: vec![Case {
                id: "color".into(),
                locale: "en-US".into(),
                category: Category::Direct,
                question: "Which color is the code?".into(),
                sources: vec![Source {
                    citation: "S1".into(),
                    source_id: "lesson-1".into(),
                    revision: 1,
                    content_hash: "a".repeat(64),
                    title: "Synthetic code".into(),
                    excerpt: "The code is blue. The size is small.".into(),
                }],
                expected: Expectation {
                    status: Status::Answered,
                    facts: vec![Fact {
                        id: "color".into(),
                        citation: "S1".into(),
                        support_quote: "The code is blue.".into(),
                        acceptable_claims: vec!["The code is blue.".into()],
                    }],
                    contradictions: vec!["The code is red.".into()],
                },
            }],
        }
    }

    fn raw(text: &str, citation: &str, quote: &str) -> String {
        json!({"status":"answered","claims":[{"text":text,"citation":citation,"quote":quote}]})
            .to_string()
    }

    fn capture(result: AttemptResult) -> Capture {
        Capture {
            schema: "grounded-capture/1".into(),
            dataset_id: "synthetic-eval".into(),
            dataset_sha256: "a".repeat(64),
            model: "synthetic:1".into(),
            model_digest: "b".repeat(64),
            prompt_policy: generation::POLICY.into(),
            prompt_sha256: "c".repeat(64),
            attempts: vec![Attempt {
                case_id: "color".into(),
                result,
            }],
        }
    }

    fn generated(text: &str) -> Capture {
        capture(AttemptResult::Generated {
            raw: raw(text, "S1", "The code is blue."),
        })
    }

    fn evaluate(
        dataset: &Dataset,
        capture: &Capture,
        reviews: Option<&ReviewSet>,
    ) -> Result<Report, Error> {
        score(dataset, &"a".repeat(64), capture, &"d".repeat(64), reviews)
    }

    fn reviews() -> ReviewSet {
        ReviewSet {
            schema: "grounded-review/1".into(),
            dataset_sha256: "a".repeat(64),
            capture_sha256: "d".repeat(64),
            reviewer: "Fixture reviewer".into(),
            assessments: vec![Assessment {
                case_id: "color".into(),
                claim_number: 1,
                label: ReviewLabel::Supported,
                fact_id: Some("color".into()),
                rationale: "The paraphrase describes the stated color.".into(),
            }],
        }
    }

    #[test]
    fn valid_citation_does_not_reward_a_known_contradiction() {
        let report = evaluate(&dataset(), &generated("The code is red."), None).unwrap();
        assert_eq!(report.summary.citation_valid, 1);
        assert_eq!(report.summary.contradicted, 1);
        assert_eq!(report.summary.supported, 0);
        assert_eq!(report.summary.facts_covered, 0);
        assert_eq!(report.cases[0].claims[0].basis, LabelBasis::Contradiction);
        assert_eq!(report.cases[0].status_matches, Some(true));
    }

    #[test]
    fn aliases_require_the_right_quote_and_conservative_normalization() {
        let report = evaluate(&dataset(), &generated(" THE\tCODE is blue!!! "), None).unwrap();
        assert_eq!(report.summary.supported, 1);
        assert_eq!(report.summary.facts_covered, 1);
        let unrelated_quote = capture(AttemptResult::Generated {
            raw: raw("The code is blue.", "S1", "The size is small."),
        });
        let report = evaluate(&dataset(), &unrelated_quote, None).unwrap();
        assert_eq!(report.summary.review_required, 1);
        assert_eq!(report.summary.facts_covered, 0);
        assert_eq!(normalize(" CAFÉ, bleu! "), "café, bleu");
        assert_ne!(normalize("cafe, bleu"), normalize("café, bleu"));
        assert_ne!(normalize("code: blue"), normalize("code blue"));
        let question = evaluate(&dataset(), &generated("The code is blue?"), None).unwrap();
        assert_eq!(question.summary.review_required, 1);
        assert_eq!(question.summary.facts_covered, 0);
    }

    #[test]
    fn unknown_paraphrase_remains_unscored_until_explicit_bound_review() {
        let capture = generated("The code has a blue color.");
        let first = evaluate(&dataset(), &capture, None).unwrap();
        assert_eq!(first.summary.review_required, 1);
        assert_eq!(first.summary.unsupported, 0);
        assert_eq!(first.summary.facts_covered, 0);
        let reviewed = evaluate(&dataset(), &capture, Some(&reviews())).unwrap();
        assert_eq!(reviewed.summary.supported, 1);
        assert_eq!(reviewed.summary.review_required, 0);
        assert_eq!(reviewed.summary.facts_covered, 1);
        assert_eq!(reviewed.reviewer.as_deref(), Some("Fixture reviewer"));
        assert_eq!(reviewed.cases[0].claims[0].basis, LabelBasis::Review);
        assert_eq!(reviewed.cases[0].claims[0].quote, "The code is blue.");
        assert_eq!(reviewed.cases[0].claims[0].source_id, "lesson-1");
    }

    #[test]
    fn structural_and_citation_failures_do_not_receive_factual_credit() {
        for (raw, code) in [
            (
                raw("The code is blue.", "S9", "The code is blue."),
                "unknown_citation",
            ),
            (
                raw(
                    "The code is blue.",
                    "javascript:fixture",
                    "The code is blue.",
                ),
                "unknown_citation",
            ),
            (
                raw("The code is blue.", "S1", "Unquoted text"),
                "invalid_quote",
            ),
            (
                "{\"status\":\"answered\",\"claims\":[],\"tool\":\"fixture\"}".into(),
                "invalid_response",
            ),
            (
                "{\"status\":\"answered\",\"claims\":[]}".into(),
                "invalid_claims",
            ),
        ] {
            let report =
                evaluate(&dataset(), &capture(AttemptResult::Generated { raw }), None).unwrap();
            let structural = matches!(code, "invalid_response" | "invalid_claims");
            assert_eq!(report.summary.citation_invalid, usize::from(!structural));
            assert_eq!(
                report.summary.invalid_provider_output,
                usize::from(structural)
            );
            assert_eq!(
                report.cases[0].citation_fidelity,
                if structural {
                    CitationFidelity::NotApplicable
                } else {
                    CitationFidelity::Invalid
                }
            );
            assert_eq!(report.summary.facts_covered, 0);
            assert_eq!(report.summary.status_unavailable, 1);
            assert_eq!(report.cases[0].validation_error, Some(code));
            assert!(report.cases[0].claims.is_empty());
        }
    }

    #[test]
    fn abstention_and_operational_failure_have_distinct_decisions() {
        let mut absent = dataset();
        absent.cases[0].sources.clear();
        absent.cases[0].category = Category::MissingContext;
        absent.cases[0].expected.status = Status::InsufficientEvidence;
        absent.cases[0].expected.facts.clear();
        let report = evaluate(&absent, &capture(AttemptResult::NoContext {}), None).unwrap();
        assert_eq!(report.summary.no_context, 1);
        assert_eq!(report.summary.abstained, 0);
        assert_eq!(report.summary.status_matches, 1);
        assert_eq!(
            report.cases[0].citation_fidelity,
            CitationFidelity::NotApplicable
        );
        assert_eq!(
            evaluate(&dataset(), &capture(AttemptResult::NoContext {}), None).unwrap_err(),
            Error::InvalidAttempts
        );
        let abstain = capture(AttemptResult::Generated {
            raw: "{\"status\":\"insufficient_evidence\",\"claims\":[]}".into(),
        });
        for attempted in [
            abstain.clone(),
            capture(AttemptResult::ProviderUnavailable {}),
            capture(AttemptResult::InvalidProviderOutput {}),
        ] {
            assert_eq!(
                evaluate(&absent, &attempted, None).unwrap_err(),
                Error::InvalidAttempts
            );
        }
        let report = evaluate(&dataset(), &abstain, None).unwrap();
        assert_eq!(report.summary.status_mismatches, 1);
        assert_eq!(report.summary.abstained, 1);
        assert_eq!(report.summary.facts_expected, 1);
        for result in [
            AttemptResult::ProviderUnavailable {},
            AttemptResult::InvalidProviderOutput {},
        ] {
            let report = evaluate(&dataset(), &capture(result), None).unwrap();
            assert_eq!(report.summary.abstained, 0);
            assert_eq!(report.summary.status_unavailable, 1);
            assert_eq!(report.summary.facts_expected, 1);
        }
    }

    #[test]
    fn dataset_rejects_ambiguous_aliases_and_unbound_support() {
        let original = dataset();
        let mut bad = original.clone();
        bad.cases[0].expected.facts[0]
            .acceptable_claims
            .push("THE code is blue!".into());
        assert_eq!(validate_dataset(&bad), Err(Error::InvalidExpectation));
        let mut bad = original.clone();
        bad.cases[0]
            .expected
            .contradictions
            .push("The code is blue!".into());
        assert_eq!(validate_dataset(&bad), Err(Error::InvalidExpectation));
        for support in ["absent", " ", &"x".repeat(201)] {
            let mut bad = original.clone();
            bad.cases[0].expected.facts[0].support_quote = support.into();
            assert_eq!(validate_dataset(&bad), Err(Error::InvalidExpectation));
        }
        let mut bad = original.clone();
        bad.cases[0].sources[0].excerpt = "aaaaaa".into();
        bad.cases[0].expected.facts[0].support_quote = "aaaaa".into();
        assert_eq!(validate_dataset(&bad), Err(Error::InvalidExpectation));
        let mut bad = original;
        bad.cases[0].expected.facts[0].citation = "S2".into();
        assert_eq!(validate_dataset(&bad), Err(Error::InvalidExpectation));
    }

    #[test]
    fn dataset_bounds_and_generation_source_rules_are_shared() {
        let mut bad = dataset();
        bad.cases.push(bad.cases[0].clone());
        assert_eq!(validate_dataset(&bad), Err(Error::InvalidCase));
        bad.cases = vec![bad.cases[0].clone(); MAX_CASES + 1];
        assert_eq!(validate_dataset(&bad), Err(Error::InvalidDataset));
        let mut bad = dataset();
        bad.cases[0].sources[0].excerpt = "x".repeat(1025);
        assert_eq!(validate_dataset(&bad), Err(Error::InvalidCase));
        let mut bad = dataset();
        bad.cases[0].locale = "xx".into();
        assert_eq!(validate_dataset(&bad), Err(Error::InvalidCase));
        let mut bad = dataset();
        bad.cases[0].sources.clear();
        assert_eq!(validate_dataset(&bad), Err(Error::InvalidCase));
        let mut bad = dataset();
        bad.cases[0].expected.facts = vec![bad.cases[0].expected.facts[0].clone(); MAX_FACTS + 1];
        assert_eq!(validate_dataset(&bad), Err(Error::InvalidExpectation));
    }

    #[test]
    fn capture_requires_exact_case_set_and_bound_metadata() {
        let original = generated("The code is blue.");
        let mut bad = original.clone();
        bad.dataset_sha256 = "f".repeat(64);
        assert_eq!(
            evaluate(&dataset(), &bad, None).unwrap_err(),
            Error::DigestMismatch
        );
        let mut bad = original.clone();
        bad.prompt_sha256 = "C".repeat(64);
        assert_eq!(
            evaluate(&dataset(), &bad, None).unwrap_err(),
            Error::InvalidCapture
        );
        let mut bad = original.clone();
        bad.attempts[0].case_id = "unknown".into();
        assert_eq!(
            evaluate(&dataset(), &bad, None).unwrap_err(),
            Error::InvalidAttempts
        );
        let mut bad = original.clone();
        bad.attempts.clear();
        assert_eq!(
            evaluate(&dataset(), &bad, None).unwrap_err(),
            Error::InvalidAttempts
        );
        let mut bad = original;
        bad.attempts[0].result = AttemptResult::Generated {
            raw: "x".repeat(MAX_RAW_BYTES + 1),
        };
        assert_eq!(
            evaluate(&dataset(), &bad, None).unwrap_err(),
            Error::InvalidAttempts
        );
    }

    #[test]
    fn review_cannot_rewrite_deterministic_labels_or_cross_artifact_hashes() {
        let capture = generated("The code has a blue color.");
        let mut bad = reviews();
        bad.capture_sha256 = "e".repeat(64);
        assert_eq!(
            evaluate(&dataset(), &capture, Some(&bad)).unwrap_err(),
            Error::DigestMismatch
        );
        let mut bad = reviews();
        bad.assessments.push(bad.assessments[0].clone());
        assert_eq!(
            evaluate(&dataset(), &capture, Some(&bad)).unwrap_err(),
            Error::InvalidReview
        );
        for number in [0, 2, usize::MAX] {
            let mut bad = reviews();
            bad.assessments[0].claim_number = number;
            assert_eq!(
                evaluate(&dataset(), &capture, Some(&bad)).unwrap_err(),
                Error::InvalidReview
            );
        }
        assert_eq!(
            evaluate(
                &dataset(),
                &generated("The code is blue."),
                Some(&reviews())
            )
            .unwrap_err(),
            Error::InvalidReview
        );
        assert_eq!(
            evaluate(&dataset(), &generated("The code is red."), Some(&reviews())).unwrap_err(),
            Error::InvalidReview
        );
        let mut bad = reviews();
        bad.assessments[0].fact_id = Some("unknown".into());
        assert_eq!(
            evaluate(&dataset(), &capture, Some(&bad)).unwrap_err(),
            Error::InvalidReview
        );
    }

    #[test]
    fn reviewed_labels_remain_explicit_and_require_the_correct_source() {
        let mut dataset = dataset();
        let mut source = dataset.cases[0].sources[0].clone();
        source.citation = "S2".into();
        source.source_id = "lesson-2".into();
        dataset.cases[0].sources.push(source);
        let capture = capture(AttemptResult::Generated {
            raw: raw("The code is blue.", "S2", "The code is blue."),
        });
        let report = evaluate(&dataset, &capture, None).unwrap();
        assert_eq!(report.summary.review_required, 1);
        assert_eq!(
            evaluate(&dataset, &capture, Some(&reviews())).unwrap_err(),
            Error::InvalidReview
        );
        for label in [ReviewLabel::Unsupported, ReviewLabel::Contradicted] {
            let mut review = reviews();
            review.assessments[0].label = label;
            assert_eq!(
                evaluate(&dataset, &capture, Some(&review)).unwrap_err(),
                Error::InvalidReview
            );
            review.assessments[0].fact_id = None;
            let report = evaluate(&dataset, &capture, Some(&review)).unwrap();
            assert_eq!(report.summary.facts_covered, 0);
            assert_eq!(report.summary.unsupported + report.summary.contradicted, 1);
        }
    }

    #[test]
    fn wire_contract_rejects_unexpected_fields_and_keeps_report_strata() {
        assert!(
            serde_json::from_value::<AttemptResult>(
                json!({"outcome":"no_context","raw":"ignored"})
            )
            .is_err()
        );
        assert!(
            serde_json::from_value::<Attempt>(
                json!({"case_id":"color","result":{"outcome":"no_context"},"extra":true})
            )
            .is_err()
        );
        assert!(
            serde_json::from_value::<Fact>(
                json!({"id":"color","citation":"S1","acceptable_claims":["Blue"]})
            )
            .is_err()
        );
        let report = evaluate(&dataset(), &generated("The code is blue."), None).unwrap();
        let serialized = serde_json::to_value(report).unwrap();
        assert_eq!(serialized["schema"], "grounded-report/1");
        assert_eq!(serialized["cases"][0]["locale"], "en-US");
        assert_eq!(serialized["cases"][0]["claims"][0]["label"], "supported");
        assert_eq!(serialized["cases"][0]["claims"][0]["basis"], "alias");
        assert_eq!(serialized["prompt_sha256"], "c".repeat(64));
        assert!(serialized.get("attempts").is_none());
    }
}
