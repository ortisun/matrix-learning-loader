//! Deterministic examination-readiness evidence summaries.
//!
//! The basis-point index produced here summarizes the supplied observations for
//! one versioned examination profile. It is not a calibrated probability of
//! passing the examination. Missing required evidence is reported by omitting
//! the index rather than redistributing that signal's weight.

use serde::Deserialize;
use std::fmt;

/// Identifies the versioned examination profile whose evidence is summarized.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub program_id: String,
    pub version: String,
    pub title: String,
}

/// Curriculum coverage observed for the target profile.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoverageInput {
    pub assessed: u32,
    pub total: u32,
    pub minimum_percent: u8,
}

/// The four evidence modalities required by a readiness profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignalKind {
    Practice,
    Exams,
    Practical,
    Recall,
}

/// Scored observations and their sufficiency rule for one modality.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignalInput {
    pub kind: SignalKind,
    pub weight: u8,
    pub minimum: u32,
    pub samples: u32,
    pub earned: u64,
    pub possible: u64,
    /// Descriptive lower bound for the observed score, in basis points.
    pub low_bps: Option<u16>,
    /// Descriptive upper bound for the observed score, in basis points.
    pub high_bps: Option<u16>,
}

/// A versioned, examination-specific readiness profile and its observations.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileInput {
    pub target: Target,
    pub revision: u32,
    pub window_days: u16,
    pub coverage: CoverageInput,
    pub signals: Vec<SignalInput>,
    #[serde(default)]
    pub strict_item_history: Option<StrictItemHistoryInput>,
}

/// Question counts from graded strict simulations in the readiness window.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrictItemHistoryInput {
    pub no_earlier: ItemGroupInput,
    pub earlier: ItemGroupInput,
    pub duplicate_excluded: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemGroupInput {
    pub assigned: u64,
    pub answered: u64,
    pub correct: u64,
}

/// Available targets together with the optional profile selected for evaluation.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadinessInput {
    /// Read-time UTC RFC 3339 value supplied by the SQL adapter.
    pub as_of: String,
    pub targets: Vec<Target>,
    pub selected: Option<ProfileInput>,
}

/// One validated signal and its deterministic contribution to the summary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvaluatedSignal {
    pub input: SignalInput,
    pub score_bps: Option<u16>,
    pub minimum_met: bool,
    pub contribution_bps: Option<u16>,
}

/// The validated observations and, when sufficient, their readiness summary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvaluatedProfile {
    pub target: Target,
    pub revision: u32,
    pub window_days: u16,
    pub coverage: CoverageInput,
    pub coverage_met: bool,
    pub signals: Vec<EvaluatedSignal>,
    pub index_bps: Option<u16>,
    pub strict_item_history: Option<EvaluatedStrictItemHistory>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvaluatedStrictItemHistory {
    pub no_earlier: EvaluatedItemGroup,
    pub earlier: EvaluatedItemGroup,
    pub duplicate_excluded: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvaluatedItemGroup {
    pub assigned: u64,
    pub answered: u64,
    pub correct: u64,
    pub accuracy_bps: Option<u16>,
}

/// Indicates that a readiness profile contains contradictory or out-of-policy evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidEvidence;

impl fmt::Display for InvalidEvidence {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("invalid readiness evidence")
    }
}

impl std::error::Error for InvalidEvidence {}

/// Validates and summarizes a single examination-specific evidence profile.
///
/// Each score is `floor(earned * 10_000 / possible)`. Each exposed signal
/// contribution is `floor(weight * score_bps / 100)`, while the final index is
/// `floor(sum(weight * score_bps) / 100)` so per-signal rounding does not
/// accumulate. The index is omitted unless coverage and every positive-weight
/// signal meet their declared minimums.
pub fn evaluate(input: ProfileInput) -> Result<EvaluatedProfile, InvalidEvidence> {
    if input.revision == 0
        || !(7..=365).contains(&input.window_days)
        || !(1..=100).contains(&input.coverage.minimum_percent)
        || input.coverage.assessed > input.coverage.total
        || input.signals.len() != 4
    {
        return Err(InvalidEvidence);
    }

    let weight_total: u16 = input
        .signals
        .iter()
        .map(|signal| u16::from(signal.weight))
        .sum();
    if weight_total != 100 {
        return Err(InvalidEvidence);
    }

    let mut ordered: [Option<SignalInput>; 4] = std::array::from_fn(|_| None);
    for signal in input.signals {
        validate_signal(&signal)?;
        let position = signal.kind.canonical_position();
        if ordered[position].replace(signal).is_some() {
            return Err(InvalidEvidence);
        }
    }
    if ordered.iter().any(Option::is_none) {
        return Err(InvalidEvidence);
    }

    let exam = ordered[SignalKind::Exams.canonical_position()]
        .as_ref()
        .expect("all four canonical positions were checked");
    let strict_item_history = input
        .strict_item_history
        .map(|history| evaluate_item_history(history, exam))
        .transpose()?;

    let coverage_met = input.coverage.total != 0
        && u128::from(input.coverage.assessed) * 100
            >= u128::from(input.coverage.total) * u128::from(input.coverage.minimum_percent);
    let mut all_required_signals_met = true;
    let mut weighted_score_total = 0_u128;
    let signals = ordered
        .into_iter()
        .map(|signal| {
            let input = signal.expect("all four canonical positions were checked");
            let score_bps = score_bps(input.earned, input.possible);
            let minimum_met = input.weight == 0 || input.samples >= input.minimum;
            let contribution_bps = if input.weight > 0 && minimum_met {
                let score = score_bps.expect("positive-weight signals have scored samples");
                weighted_score_total += u128::from(input.weight) * u128::from(score);
                Some(
                    ((u128::from(input.weight) * u128::from(score)) / 100)
                        .try_into()
                        .expect("a weighted basis-point contribution fits u16"),
                )
            } else {
                if input.weight > 0 {
                    all_required_signals_met = false;
                }
                None
            };
            EvaluatedSignal {
                input,
                score_bps,
                minimum_met,
                contribution_bps,
            }
        })
        .collect();
    let index_bps = if coverage_met && all_required_signals_met {
        Some(
            (weighted_score_total / 100)
                .try_into()
                .expect("the readiness basis-point index fits u16"),
        )
    } else {
        None
    };

    Ok(EvaluatedProfile {
        target: input.target,
        revision: input.revision,
        window_days: input.window_days,
        coverage: input.coverage,
        coverage_met,
        signals,
        index_bps,
        strict_item_history,
    })
}

fn evaluate_item_history(
    history: StrictItemHistoryInput,
    exam: &SignalInput,
) -> Result<EvaluatedStrictItemHistory, InvalidEvidence> {
    let assigned_total = u128::from(history.no_earlier.assigned)
        + u128::from(history.earlier.assigned)
        + u128::from(history.duplicate_excluded);
    let correct_total =
        u128::from(history.no_earlier.correct) + u128::from(history.earlier.correct);
    if assigned_total > u128::from(exam.possible) || correct_total > u128::from(exam.earned) {
        return Err(InvalidEvidence);
    }

    Ok(EvaluatedStrictItemHistory {
        no_earlier: evaluate_item_group(history.no_earlier)?,
        earlier: evaluate_item_group(history.earlier)?,
        duplicate_excluded: history.duplicate_excluded,
    })
}

fn evaluate_item_group(group: ItemGroupInput) -> Result<EvaluatedItemGroup, InvalidEvidence> {
    if group.correct > group.answered || group.answered > group.assigned {
        return Err(InvalidEvidence);
    }
    Ok(EvaluatedItemGroup {
        assigned: group.assigned,
        answered: group.answered,
        correct: group.correct,
        accuracy_bps: score_bps(group.correct, group.answered),
    })
}

impl SignalKind {
    fn canonical_position(self) -> usize {
        match self {
            Self::Practice => 0,
            Self::Exams => 1,
            Self::Practical => 2,
            Self::Recall => 3,
        }
    }
}

fn validate_signal(signal: &SignalInput) -> Result<(), InvalidEvidence> {
    let valid_minimum = if signal.weight == 0 {
        signal.minimum == 0
    } else {
        (1..=1_000).contains(&signal.minimum)
    };
    if !valid_minimum || signal.earned > signal.possible {
        return Err(InvalidEvidence);
    }

    match (
        signal.samples,
        signal.possible,
        signal.low_bps,
        signal.high_bps,
    ) {
        (0, 0, None, None) if signal.earned == 0 => Ok(()),
        (samples, possible, Some(low), Some(high))
            if samples > 0 && possible >= u64::from(samples) =>
        {
            let score = score_bps(signal.earned, signal.possible)
                .expect("positive samples have a positive maximum");
            if low <= score && score <= high && high <= 10_000 {
                Ok(())
            } else {
                Err(InvalidEvidence)
            }
        }
        _ => Err(InvalidEvidence),
    }
}

fn score_bps(earned: u64, possible: u64) -> Option<u16> {
    (possible > 0).then(|| {
        ((u128::from(earned) * 10_000) / u128::from(possible))
            .try_into()
            .expect("validated earned points produce at most 10,000 basis points")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> Target {
        Target {
            program_id: "setec-informatica".into(),
            version: "2026.1".into(),
            title: "SETec Informatica".into(),
        }
    }

    fn signal(kind: SignalKind, weight: u8, earned: u64, possible: u64) -> SignalInput {
        let score = ((earned as u128 * 10_000) / possible as u128) as u16;
        SignalInput {
            kind,
            weight,
            minimum: 1,
            samples: 1,
            earned,
            possible,
            low_bps: Some(score),
            high_bps: Some(score),
        }
    }

    fn profile(signals: Vec<SignalInput>) -> ProfileInput {
        ProfileInput {
            target: target(),
            revision: 1,
            window_days: 30,
            coverage: CoverageInput {
                assessed: 4,
                total: 4,
                minimum_percent: 80,
            },
            signals,
            strict_item_history: None,
        }
    }

    fn balanced_signals() -> Vec<SignalInput> {
        vec![
            signal(SignalKind::Practice, 25, 3, 4),
            signal(SignalKind::Exams, 25, 2, 4),
            signal(SignalKind::Practical, 25, 1, 4),
            signal(SignalKind::Recall, 25, 4, 4),
        ]
    }

    #[test]
    fn strict_item_history_compares_answered_items_without_changing_the_index() {
        let baseline = evaluate(profile(balanced_signals())).unwrap();
        let mut input = profile(balanced_signals());
        input.strict_item_history = Some(
            serde_json::from_str(
                r#"{
                    "no_earlier":{"assigned":3,"answered":2,"correct":1},
                    "earlier":{"assigned":1,"answered":1,"correct":0},
                    "duplicate_excluded":0
                }"#,
            )
            .unwrap(),
        );
        let evaluated = evaluate(input).unwrap();
        assert_eq!(evaluated.index_bps, baseline.index_bps);
        assert_eq!(evaluated.coverage, baseline.coverage);
        assert_eq!(evaluated.signals, baseline.signals);
        let history = evaluated.strict_item_history.unwrap();
        assert_eq!(history.no_earlier.assigned, 3);
        assert_eq!(history.no_earlier.accuracy_bps, Some(5_000));
        assert_eq!(history.earlier.accuracy_bps, Some(0));
    }

    #[test]
    fn strict_item_history_distinguishes_zero_answers_and_rejects_inconsistent_counts() {
        let mut input = profile(balanced_signals());
        input.strict_item_history = Some(
            serde_json::from_str(
                r#"{
                    "no_earlier":{"assigned":1,"answered":0,"correct":0},
                    "earlier":{"assigned":0,"answered":0,"correct":0},
                    "duplicate_excluded":3
                }"#,
            )
            .unwrap(),
        );
        let evaluated = evaluate(input.clone()).unwrap();
        let history = evaluated.strict_item_history.unwrap();
        assert_eq!(history.no_earlier.accuracy_bps, None);
        assert_eq!(history.earlier.accuracy_bps, None);
        assert_eq!(history.duplicate_excluded, 3);

        let mut bad_portion = input.clone();
        bad_portion
            .strict_item_history
            .as_mut()
            .unwrap()
            .no_earlier
            .answered = 2;
        assert_eq!(evaluate(bad_portion), Err(InvalidEvidence));

        let mut bad_grade = input.clone();
        bad_grade
            .strict_item_history
            .as_mut()
            .unwrap()
            .no_earlier
            .correct = 1;
        assert_eq!(evaluate(bad_grade), Err(InvalidEvidence));

        input
            .strict_item_history
            .as_mut()
            .unwrap()
            .duplicate_excluded = u64::MAX;
        assert_eq!(evaluate(input), Err(InvalidEvidence));
    }

    #[test]
    fn deserializes_snake_case_signal_kinds_and_optional_selection() {
        let input: ReadinessInput = serde_json::from_str(
            r#"{
                "as_of": "2026-11-30T12:00:00Z",
                "targets": [{"program_id":"p","version":"v1","title":"Exam"}],
                "selected": null
            }"#,
        )
        .unwrap();
        let legacy_profile: ProfileInput = serde_json::from_str(
            r#"{
                "target":{"program_id":"p","version":"v1","title":"Exam"},
                "revision":1,"window_days":30,
                "coverage":{"assessed":0,"total":3,"minimum_percent":10},
                "signals":[]
            }"#,
        )
        .unwrap();
        assert!(legacy_profile.strict_item_history.is_none());
        let practical: SignalKind = serde_json::from_str(r#""practical""#).unwrap();

        assert_eq!(input.as_of, "2026-11-30T12:00:00Z");
        assert_eq!(input.targets[0].program_id, "p");
        assert_eq!(input.selected, None);
        assert_eq!(practical, SignalKind::Practical);
        assert!(serde_json::from_str::<SignalKind>(r#""Practical""#).is_err());
    }

    #[test]
    fn evaluates_signals_in_canonical_order_independent_of_input_order() {
        let result = evaluate(profile(vec![
            signal(SignalKind::Recall, 10, 9, 10),
            signal(SignalKind::Practical, 20, 3, 4),
            signal(SignalKind::Practice, 30, 1, 2),
            signal(SignalKind::Exams, 40, 1, 4),
        ]))
        .unwrap();

        assert_eq!(
            result
                .signals
                .iter()
                .map(|signal| signal.input.kind)
                .collect::<Vec<_>>(),
            vec![
                SignalKind::Practice,
                SignalKind::Exams,
                SignalKind::Practical,
                SignalKind::Recall,
            ]
        );
        assert_eq!(
            result
                .signals
                .iter()
                .map(|signal| signal.score_bps)
                .collect::<Vec<_>>(),
            vec![Some(5_000), Some(2_500), Some(7_500), Some(9_000)]
        );
        assert_eq!(
            result
                .signals
                .iter()
                .map(|signal| signal.contribution_bps)
                .collect::<Vec<_>>(),
            vec![Some(1_500), Some(1_000), Some(1_500), Some(900)]
        );
        assert_eq!(result.index_bps, Some(4_900));
    }

    #[test]
    fn final_index_rounds_once_instead_of_summing_rounded_contributions() {
        let one_bps = [
            SignalKind::Practice,
            SignalKind::Exams,
            SignalKind::Practical,
            SignalKind::Recall,
        ]
        .into_iter()
        .map(|kind| signal(kind, 25, 1, 10_000))
        .collect();

        let result = evaluate(profile(one_bps)).unwrap();

        assert!(
            result
                .signals
                .iter()
                .all(|signal| signal.contribution_bps == Some(0))
        );
        assert_eq!(result.index_bps, Some(1));
    }

    #[test]
    fn sparse_positive_weight_evidence_omits_index_without_reweighting() {
        let mut signals = balanced_signals();
        signals[1].minimum = 2;

        let result = evaluate(profile(signals)).unwrap();

        assert!(!result.signals[1].minimum_met);
        assert_eq!(result.signals[1].contribution_bps, None);
        assert_eq!(result.signals[0].contribution_bps, Some(1_875));
        assert_eq!(result.index_bps, None);
    }

    #[test]
    fn zero_total_coverage_is_insufficient_and_omits_index() {
        let mut input = profile(balanced_signals());
        input.coverage.assessed = 0;
        input.coverage.total = 0;

        let result = evaluate(input).unwrap();

        assert!(!result.coverage_met);
        assert_eq!(result.index_bps, None);
    }

    #[test]
    fn compares_coverage_as_an_exact_ratio_without_rounded_percentages() {
        let mut below = profile(balanced_signals());
        below.coverage = CoverageInput {
            assessed: 2,
            total: 3,
            minimum_percent: 67,
        };
        let mut above = profile(balanced_signals());
        above.coverage = CoverageInput {
            assessed: 2,
            total: 3,
            minimum_percent: 66,
        };

        assert!(!evaluate(below).unwrap().coverage_met);
        assert!(evaluate(above).unwrap().coverage_met);
    }

    #[test]
    fn accepts_large_point_totals_without_overflow() {
        let signals = [
            SignalKind::Practice,
            SignalKind::Exams,
            SignalKind::Practical,
            SignalKind::Recall,
        ]
        .into_iter()
        .map(|kind| signal(kind, 25, u64::MAX, u64::MAX))
        .collect();

        let result = evaluate(profile(signals)).unwrap();

        assert!(
            result
                .signals
                .iter()
                .all(|signal| signal.score_bps == Some(10_000))
        );
        assert_eq!(result.index_bps, Some(10_000));
    }

    #[test]
    fn accepts_a_valid_zero_score() {
        let signals = [
            SignalKind::Practice,
            SignalKind::Exams,
            SignalKind::Practical,
            SignalKind::Recall,
        ]
        .into_iter()
        .map(|kind| signal(kind, 25, 0, 1))
        .collect();

        let result = evaluate(profile(signals)).unwrap();

        assert!(result.signals.iter().all(|signal| signal.minimum_met));
        assert_eq!(result.index_bps, Some(0));
    }

    #[test]
    fn zero_weight_signal_is_never_required() {
        let no_practical_evidence = SignalInput {
            kind: SignalKind::Practical,
            weight: 0,
            minimum: 0,
            samples: 0,
            earned: 0,
            possible: 0,
            low_bps: None,
            high_bps: None,
        };
        let result = evaluate(profile(vec![
            signal(SignalKind::Practice, 30, 1, 2),
            signal(SignalKind::Exams, 30, 1, 2),
            no_practical_evidence,
            signal(SignalKind::Recall, 40, 1, 2),
        ]))
        .unwrap();

        assert!(result.signals[2].minimum_met);
        assert_eq!(result.signals[2].score_bps, None);
        assert_eq!(result.signals[2].contribution_bps, None);
        assert_eq!(result.index_bps, Some(5_000));
    }

    #[test]
    fn rejects_invalid_profile_and_coverage_bounds() {
        let mut invalid = Vec::new();

        let mut revision = profile(balanced_signals());
        revision.revision = 0;
        invalid.push(revision);

        for window_days in [6, 366] {
            let mut input = profile(balanced_signals());
            input.window_days = window_days;
            invalid.push(input);
        }

        for minimum_percent in [0, 101] {
            let mut input = profile(balanced_signals());
            input.coverage.minimum_percent = minimum_percent;
            invalid.push(input);
        }

        let mut excessive_coverage = profile(balanced_signals());
        excessive_coverage.coverage.assessed = 5;
        excessive_coverage.coverage.total = 4;
        invalid.push(excessive_coverage);

        assert!(invalid.into_iter().all(|input| evaluate(input).is_err()));
    }

    #[test]
    fn rejects_wrong_weight_total_duplicate_or_missing_modalities() {
        let mut wrong_total = balanced_signals();
        wrong_total[0].weight = 24;
        assert!(evaluate(profile(wrong_total)).is_err());

        let mut duplicate = balanced_signals();
        duplicate[3].kind = SignalKind::Practice;
        assert!(evaluate(profile(duplicate)).is_err());

        let mut missing = balanced_signals();
        missing.pop();
        assert!(evaluate(profile(missing)).is_err());
    }

    #[test]
    fn rejects_minimums_inconsistent_with_signal_weight() {
        for invalid_minimum in [0, 1_001] {
            let mut signals = balanced_signals();
            signals[0].minimum = invalid_minimum;
            assert!(evaluate(profile(signals)).is_err());
        }

        let mut signals = balanced_signals();
        signals[2].weight = 0;
        signals[2].minimum = 1;
        signals[0].weight = 50;
        assert!(evaluate(profile(signals)).is_err());

        let mut maximum = balanced_signals();
        maximum[0].minimum = 1_000;
        assert!(evaluate(profile(maximum)).is_ok());
    }

    #[test]
    fn rejects_sample_point_and_range_contradictions() {
        let invalid_signal = |mut replacement: SignalInput| {
            replacement.kind = SignalKind::Practice;
            let mut signals = balanced_signals();
            signals[0] = replacement;
            evaluate(profile(signals)).is_err()
        };

        let mut no_samples_with_points = signal(SignalKind::Practice, 25, 0, 1);
        no_samples_with_points.samples = 0;
        assert!(invalid_signal(no_samples_with_points));

        let mut samples_without_points = signal(SignalKind::Practice, 25, 0, 1);
        samples_without_points.possible = 0;
        samples_without_points.low_bps = None;
        samples_without_points.high_bps = None;
        assert!(invalid_signal(samples_without_points));

        let mut fewer_points_than_samples = signal(SignalKind::Practice, 25, 1, 1);
        fewer_points_than_samples.samples = 2;
        assert!(invalid_signal(fewer_points_than_samples));

        assert!(invalid_signal(signal(SignalKind::Practice, 25, 2, 1)));

        let mut missing_high = signal(SignalKind::Practice, 25, 1, 2);
        missing_high.high_bps = None;
        assert!(invalid_signal(missing_high));

        let mut out_of_range = signal(SignalKind::Practice, 25, 1, 2);
        out_of_range.high_bps = Some(10_001);
        assert!(invalid_signal(out_of_range));

        let mut inverted = signal(SignalKind::Practice, 25, 1, 2);
        inverted.low_bps = Some(6_000);
        inverted.high_bps = Some(5_000);
        assert!(invalid_signal(inverted));

        let mut excludes_score = signal(SignalKind::Practice, 25, 1, 2);
        excludes_score.low_bps = Some(5_001);
        excludes_score.high_bps = Some(6_000);
        assert!(invalid_signal(excludes_score));
    }
}
