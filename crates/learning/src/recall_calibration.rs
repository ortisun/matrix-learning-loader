//! Deterministic descriptive calibration summaries for versioned recall forecasts.

use serde::Deserialize;
use std::fmt;

pub const MIN_REVIEWS: u64 = 30;
pub const MIN_CARDS: u64 = 10;
pub const MIN_BAND_REVIEWS: u64 = 5;
pub const MIN_BAND_CARDS: u64 = 3;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalibrationBandInput {
    pub decile: u8,
    pub reviews: u64,
    pub cards: u64,
    pub recalled: u64,
    pub prediction_sum_ppm: i128,
    pub prediction_square_sum_ppm2: i128,
    pub recalled_prediction_sum_ppm: i128,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalibrationCohortInput {
    pub scheduler: String,
    pub parameters_sha256: String,
    pub reviews: u64,
    pub cards: u64,
    pub bands: Vec<CalibrationBandInput>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalibrationInput {
    pub total_reviews: u64,
    pub total_cohorts: u64,
    pub cohorts: Vec<CalibrationCohortInput>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BandCalibration {
    pub decile: u8,
    pub reviews: u64,
    pub cards: u64,
    pub recalled: u64,
    pub predicted_bps: Option<u16>,
    pub observed_bps: Option<u16>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CohortCalibration {
    pub scheduler: String,
    pub parameters_sha256: String,
    pub reviews: u64,
    pub cards: u64,
    pub observed_bps: Option<u16>,
    pub predicted_bps: Option<u16>,
    pub brier_milli: Option<u16>,
    pub bands: Vec<BandCalibration>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecallCalibration {
    pub total_reviews: u64,
    pub total_cohorts: u64,
    pub cohorts: Vec<CohortCalibration>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidCalibration;

impl fmt::Display for InvalidCalibration {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("invalid recall calibration")
    }
}

impl std::error::Error for InvalidCalibration {}

const PPM: i128 = 1_000_000;
const MAX_COHORTS: usize = 4;
const MAX_BANDS: usize = 10;

/// Validates private SQL sufficient statistics and returns descriptive recall
/// forecast calibration. No scheduler parameters are fitted or changed.
///
/// Rates are rounded to the nearest basis point (half upward). The Brier score
/// is the mean squared probability error rounded to the nearest thousandth.
/// Metrics are omitted until their cohort or band reaches its declared evidence
/// threshold; validated counts are retained regardless of eligibility.
pub fn summarize(input: CalibrationInput) -> Result<RecallCalibration, InvalidCalibration> {
    let visible_cohorts = if input.total_cohorts > MAX_COHORTS as u64 {
        MAX_COHORTS
    } else {
        input.total_cohorts as usize
    };
    if input.cohorts.len() != visible_cohorts {
        return Err(InvalidCalibration);
    }

    let mut total_reviews = 0_u64;
    let mut seen_cohorts: Vec<(&str, &str)> = Vec::with_capacity(input.cohorts.len());
    let mut cohorts = Vec::with_capacity(input.cohorts.len());

    for cohort in &input.cohorts {
        if !valid_scheduler(&cohort.scheduler)
            || !valid_sha256(&cohort.parameters_sha256)
            || cohort.reviews == 0
            || cohort.cards == 0
            || cohort.cards > cohort.reviews
            || cohort.bands.is_empty()
            || cohort.bands.len() > MAX_BANDS
            || seen_cohorts.iter().any(|(scheduler, hash)| {
                *scheduler == cohort.scheduler
                    && hash.eq_ignore_ascii_case(&cohort.parameters_sha256)
            })
        {
            return Err(InvalidCalibration);
        }
        seen_cohorts.push((&cohort.scheduler, &cohort.parameters_sha256));
        total_reviews = total_reviews
            .checked_add(cohort.reviews)
            .ok_or(InvalidCalibration)?;

        let eligible = cohort.reviews >= MIN_REVIEWS && cohort.cards >= MIN_CARDS;
        let mut band_reviews = 0_u64;
        let mut band_cards = 0_u64;
        let mut maximum_band_cards = 0_u64;
        let mut recalled = 0_u64;
        let mut prediction_sum = 0_i128;
        let mut prediction_square_sum = 0_i128;
        let mut recalled_prediction_sum = 0_i128;
        let mut prior_decile = None;
        let mut bands = Vec::with_capacity(cohort.bands.len());

        for band in &cohort.bands {
            if prior_decile.is_some_and(|prior| band.decile <= prior) {
                return Err(InvalidCalibration);
            }
            prior_decile = Some(band.decile);
            validate_band(band)?;

            band_reviews = band_reviews
                .checked_add(band.reviews)
                .ok_or(InvalidCalibration)?;
            band_cards = band_cards
                .checked_add(band.cards)
                .ok_or(InvalidCalibration)?;
            maximum_band_cards = maximum_band_cards.max(band.cards);
            recalled = recalled
                .checked_add(band.recalled)
                .ok_or(InvalidCalibration)?;
            prediction_sum = prediction_sum
                .checked_add(band.prediction_sum_ppm)
                .ok_or(InvalidCalibration)?;
            prediction_square_sum = prediction_square_sum
                .checked_add(band.prediction_square_sum_ppm2)
                .ok_or(InvalidCalibration)?;
            recalled_prediction_sum = recalled_prediction_sum
                .checked_add(band.recalled_prediction_sum_ppm)
                .ok_or(InvalidCalibration)?;

            let band_eligible =
                eligible && band.reviews >= MIN_BAND_REVIEWS && band.cards >= MIN_BAND_CARDS;
            bands.push(BandCalibration {
                decile: band.decile,
                reviews: band.reviews,
                cards: band.cards,
                recalled: band.recalled,
                predicted_bps: band_eligible
                    .then(|| predicted_bps(band.prediction_sum_ppm, band.reviews)),
                observed_bps: band_eligible.then(|| observed_bps(band.recalled, band.reviews)),
            });
        }

        if band_reviews != cohort.reviews
            || maximum_band_cards > cohort.cards
            || cohort.cards > band_cards
        {
            return Err(InvalidCalibration);
        }

        let brier_numerator = prediction_square_sum
            .checked_sub(
                2_i128
                    .checked_mul(PPM)
                    .and_then(|value| value.checked_mul(recalled_prediction_sum))
                    .ok_or(InvalidCalibration)?,
            )
            .and_then(|value| {
                i128::from(recalled)
                    .checked_mul(PPM * PPM)
                    .and_then(|recalled_term| value.checked_add(recalled_term))
            })
            .ok_or(InvalidCalibration)?;
        let maximum_brier = i128::from(cohort.reviews) * PPM * PPM;
        if !(0..=maximum_brier).contains(&brier_numerator) {
            return Err(InvalidCalibration);
        }

        cohorts.push(CohortCalibration {
            scheduler: cohort.scheduler.clone(),
            parameters_sha256: cohort.parameters_sha256.clone(),
            reviews: cohort.reviews,
            cards: cohort.cards,
            observed_bps: eligible.then(|| observed_bps(recalled, cohort.reviews)),
            predicted_bps: eligible.then(|| predicted_bps(prediction_sum, cohort.reviews)),
            brier_milli: eligible.then(|| brier_milli(brier_numerator, cohort.reviews)),
            bands,
        });
    }

    let omitted_cohorts = input.total_cohorts - input.cohorts.len() as u64;
    let reviews_are_consistent = if omitted_cohorts == 0 {
        total_reviews == input.total_reviews
    } else {
        total_reviews
            .checked_add(omitted_cohorts)
            .is_some_and(|minimum_total| input.total_reviews >= minimum_total)
    };
    if !reviews_are_consistent {
        return Err(InvalidCalibration);
    }

    Ok(RecallCalibration {
        total_reviews: input.total_reviews,
        total_cohorts: input.total_cohorts,
        cohorts,
    })
}

fn valid_scheduler(value: &str) -> bool {
    let Some(version) = value.strip_prefix("fsrs-rs/") else {
        return false;
    };
    let mut components = version.split('.');
    (0..3).all(|_| {
        components.next().is_some_and(|component| {
            (1..=6).contains(&component.len())
                && component.bytes().all(|byte| byte.is_ascii_digit())
        })
    }) && components.next().is_none()
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn validate_band(band: &CalibrationBandInput) -> Result<(), InvalidCalibration> {
    if band.decile > 9
        || band.reviews == 0
        || band.cards == 0
        || band.cards > band.reviews
        || band.recalled > band.reviews
    {
        return Err(InvalidCalibration);
    }

    let lower = i128::from(band.decile) * 100_000;
    let upper = if band.decile == 9 {
        PPM
    } else {
        i128::from(band.decile + 1) * 100_000 - 1
    };
    let (minimum_square_sum, maximum_square_sum) =
        moment_bounds(band.reviews, band.prediction_sum_ppm, lower, upper)
            .ok_or(InvalidCalibration)?;
    if !(minimum_square_sum..=maximum_square_sum).contains(&band.prediction_square_sum_ppm2) {
        return Err(InvalidCalibration);
    }

    let recalled_sum = band.recalled_prediction_sum_ppm;
    let unrecalled_sum = band
        .prediction_sum_ppm
        .checked_sub(recalled_sum)
        .ok_or(InvalidCalibration)?;
    let (recalled_minimum_square, recalled_maximum_square) =
        moment_bounds(band.recalled, recalled_sum, lower, upper).ok_or(InvalidCalibration)?;
    let (unrecalled_minimum_square, unrecalled_maximum_square) =
        moment_bounds(band.reviews - band.recalled, unrecalled_sum, lower, upper)
            .ok_or(InvalidCalibration)?;
    let grouped_minimum = recalled_minimum_square
        .checked_add(unrecalled_minimum_square)
        .ok_or(InvalidCalibration)?;
    let grouped_maximum = recalled_maximum_square
        .checked_add(unrecalled_maximum_square)
        .ok_or(InvalidCalibration)?;
    if !(grouped_minimum..=grouped_maximum).contains(&band.prediction_square_sum_ppm2) {
        return Err(InvalidCalibration);
    }

    let brier_numerator = band
        .prediction_square_sum_ppm2
        .checked_sub(
            2_i128
                .checked_mul(PPM)
                .and_then(|value| value.checked_mul(recalled_sum))
                .ok_or(InvalidCalibration)?,
        )
        .and_then(|value| {
            i128::from(band.recalled)
                .checked_mul(PPM * PPM)
                .and_then(|recalled_term| value.checked_add(recalled_term))
        })
        .ok_or(InvalidCalibration)?;
    let maximum_brier = i128::from(band.reviews) * PPM * PPM;
    if !(0..=maximum_brier).contains(&brier_numerator) {
        return Err(InvalidCalibration);
    }

    Ok(())
}

fn moment_bounds(count: u64, sum: i128, lower: i128, upper: i128) -> Option<(i128, i128)> {
    if count == 0 {
        return (sum == 0).then_some((0, 0));
    }
    let count = i128::from(count);
    let minimum_sum = count.checked_mul(lower)?;
    let maximum_sum = count.checked_mul(upper)?;
    if !(minimum_sum..=maximum_sum).contains(&sum) {
        return None;
    }

    let excess = sum.checked_sub(minimum_sum)?;
    let quotient = excess / count;
    let remainder = excess % count;
    let low_value = lower.checked_add(quotient)?;
    let minimum_squares = (count - remainder)
        .checked_mul(low_value.checked_mul(low_value)?)?
        .checked_add(
            remainder.checked_mul(
                low_value
                    .checked_add(1)?
                    .checked_mul(low_value.checked_add(1)?)?,
            )?,
        )?;

    let width = upper.checked_sub(lower)?;
    let filled = if width == 0 { 0 } else { excess / width };
    let partial = if width == 0 { 0 } else { excess % width };
    let partial_value = lower.checked_add(partial)?;
    let maximum_squares = filled
        .checked_mul(upper.checked_mul(upper)?)?
        .checked_add(
            (count - filled - i128::from(partial > 0)).checked_mul(lower.checked_mul(lower)?)?,
        )?
        .checked_add(if partial > 0 {
            partial_value.checked_mul(partial_value)?
        } else {
            0
        })?;

    Some((minimum_squares, maximum_squares))
}

fn predicted_bps(prediction_sum: i128, reviews: u64) -> u16 {
    round_ratio(prediction_sum * 10_000, i128::from(reviews) * PPM)
}

fn observed_bps(recalled: u64, reviews: u64) -> u16 {
    round_ratio(i128::from(recalled) * 10_000, i128::from(reviews))
}

fn brier_milli(numerator: i128, reviews: u64) -> u16 {
    round_ratio(numerator * 1_000, i128::from(reviews) * PPM * PPM)
}

fn round_ratio(numerator: i128, denominator: i128) -> u16 {
    ((numerator + denominator / 2) / denominator)
        .try_into()
        .expect("validated calibration ratios fit u16")
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH_A: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const HASH_B: &str = "1123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn band(
        decile: u8,
        reviews: u64,
        cards: u64,
        recalled: u64,
        ppm: i128,
    ) -> CalibrationBandInput {
        CalibrationBandInput {
            decile,
            reviews,
            cards,
            recalled,
            prediction_sum_ppm: i128::from(reviews) * ppm,
            prediction_square_sum_ppm2: i128::from(reviews) * ppm * ppm,
            recalled_prediction_sum_ppm: i128::from(recalled) * ppm,
        }
    }

    fn cohort(
        scheduler: &str,
        hash: &str,
        reviews: u64,
        cards: u64,
        bands: Vec<CalibrationBandInput>,
    ) -> CalibrationCohortInput {
        CalibrationCohortInput {
            scheduler: scheduler.into(),
            parameters_sha256: hash.into(),
            reviews,
            cards,
            bands,
        }
    }

    fn input(cohorts: Vec<CalibrationCohortInput>) -> CalibrationInput {
        CalibrationInput {
            total_reviews: cohorts.iter().map(|cohort| cohort.reviews).sum(),
            total_cohorts: cohorts.len() as u64,
            cohorts,
        }
    }

    #[test]
    fn summarizes_observed_predicted_and_brier_values() {
        let summary = summarize(input(vec![cohort(
            "fsrs-rs/7.0.0",
            HASH_A,
            30,
            10,
            vec![band(7, 30, 10, 21, 700_000)],
        )]))
        .unwrap();

        let result = &summary.cohorts[0];
        assert_eq!(result.observed_bps, Some(7_000));
        assert_eq!(result.predicted_bps, Some(7_000));
        assert_eq!(result.brier_milli, Some(210));
        assert_eq!(result.bands[0].observed_bps, Some(7_000));
        assert_eq!(result.bands[0].predicted_bps, Some(7_000));
    }

    #[test]
    fn preserves_counts_but_omits_metrics_below_sufficiency_thresholds() {
        let summary = summarize(input(vec![cohort(
            "fsrs-rs/7.0.0",
            HASH_A,
            29,
            9,
            vec![band(7, 29, 9, 20, 700_000)],
        )]))
        .unwrap();

        let result = &summary.cohorts[0];
        assert_eq!((result.reviews, result.cards), (29, 9));
        assert_eq!(
            (
                result.observed_bps,
                result.predicted_bps,
                result.brier_milli
            ),
            (None, None, None)
        );
        assert_eq!((result.bands[0].reviews, result.bands[0].cards), (29, 9));
        assert_eq!(
            (result.bands[0].observed_bps, result.bands[0].predicted_bps),
            (None, None)
        );
    }

    #[test]
    fn cohort_and_band_thresholds_are_inclusive() {
        let summary = summarize(input(vec![cohort(
            "fsrs-rs/7.0.0",
            HASH_A,
            MIN_REVIEWS,
            MIN_CARDS,
            vec![
                band(2, MIN_BAND_REVIEWS, MIN_BAND_CARDS, 1, 200_000),
                band(8, MIN_REVIEWS - MIN_BAND_REVIEWS, 7, 20, 800_000),
            ],
        )]))
        .unwrap();

        assert!(summary.cohorts[0].observed_bps.is_some());
        assert!(summary.cohorts[0].bands[0].observed_bps.is_some());
    }

    #[test]
    fn rounds_mean_ratios_to_nearest_integer() {
        let summary = summarize(input(vec![cohort(
            "fsrs-rs/7.0.0",
            HASH_A,
            30,
            10,
            vec![band(0, 6, 3, 1, 50), band(5, 24, 7, 12, 500_000)],
        )]))
        .unwrap();

        assert_eq!(summary.cohorts[0].bands[0].predicted_bps, Some(1));
        assert_eq!(summary.cohorts[0].bands[0].observed_bps, Some(1_667));
    }

    #[test]
    fn accepts_empty_aggregate_and_preserves_multiple_versioned_cohorts() {
        assert_eq!(
            summarize(input(vec![])).unwrap(),
            RecallCalibration::default()
        );

        let summary = summarize(input(vec![
            cohort(
                "fsrs-rs/7.0.0",
                HASH_A,
                1,
                1,
                vec![band(5, 1, 1, 1, 500_000)],
            ),
            cohort(
                "fsrs-rs/7.0.1",
                HASH_B,
                1,
                1,
                vec![band(5, 1, 1, 0, 500_000)],
            ),
        ]))
        .unwrap();
        assert_eq!(summary.total_cohorts, 2);
        assert_eq!(summary.total_reviews, 2);
    }

    #[test]
    fn rejects_malformed_counts_order_provenance_and_moments() {
        let valid = || {
            cohort(
                "fsrs-rs/7.0.0",
                HASH_A,
                30,
                10,
                vec![band(7, 30, 10, 21, 700_000)],
            )
        };
        let mut cases = Vec::new();

        let mut bad = input(vec![valid()]);
        bad.total_reviews += 1;
        cases.push(bad);

        let mut bad = input(vec![valid()]);
        bad.total_cohorts = 2;
        cases.push(bad);

        let mut bad_cohort = valid();
        bad_cohort.cards = 31;
        cases.push(input(vec![bad_cohort]));

        let mut bad_cohort = valid();
        bad_cohort.bands[0].reviews = 29;
        cases.push(input(vec![bad_cohort]));

        let mut bad_cohort = valid();
        bad_cohort.bands[0].recalled = 31;
        cases.push(input(vec![bad_cohort]));

        let mut bad_cohort = valid();
        bad_cohort.bands[0].prediction_sum_ppm = -1;
        cases.push(input(vec![bad_cohort]));

        let mut bad_cohort = valid();
        bad_cohort.bands[0].prediction_square_sum_ppm2 += 1;
        cases.push(input(vec![bad_cohort]));

        let mut bad_cohort = valid();
        bad_cohort.bands[0].recalled_prediction_sum_ppm += 1;
        cases.push(input(vec![bad_cohort]));

        let mut bad_cohort = valid();
        bad_cohort.scheduler = "fsrs rs 7".into();
        cases.push(input(vec![bad_cohort]));

        let mut bad_cohort = valid();
        bad_cohort.parameters_sha256 = "abc".into();
        cases.push(input(vec![bad_cohort]));

        let mut bad_cohort = valid();
        bad_cohort.bands[0].decile = 10;
        cases.push(input(vec![bad_cohort]));

        let mut bad_cohort = valid();
        bad_cohort.bands.insert(0, band(7, 1, 1, 1, 700_000));
        bad_cohort.reviews += 1;
        bad_cohort.cards += 1;
        cases.push(input(vec![bad_cohort]));

        for malformed in cases {
            assert_eq!(summarize(malformed), Err(InvalidCalibration));
        }
    }

    #[test]
    fn rejects_more_than_four_or_duplicate_cohorts() {
        let one = || {
            cohort(
                "fsrs-rs/7.0.0",
                HASH_A,
                1,
                1,
                vec![band(5, 1, 1, 1, 500_000)],
            )
        };
        assert_eq!(
            summarize(input(vec![one(), one()])),
            Err(InvalidCalibration)
        );

        let cohorts = (0..5)
            .map(|index| {
                let scheduler = format!("fsrs-rs/7.0.{index}");
                cohort(&scheduler, HASH_A, 1, 1, vec![band(5, 1, 1, 1, 500_000)])
            })
            .collect();
        assert_eq!(summarize(input(cohorts)), Err(InvalidCalibration));
    }

    #[test]
    fn validates_complete_totals_when_cohort_details_are_limited_to_four() {
        let visible = (0..4)
            .map(|index| {
                let scheduler = format!("fsrs-rs/7.0.{index}");
                cohort(&scheduler, HASH_A, 1, 1, vec![band(5, 1, 1, 1, 500_000)])
            })
            .collect::<Vec<_>>();
        let summary = summarize(CalibrationInput {
            total_reviews: 6,
            total_cohorts: 6,
            cohorts: visible.clone(),
        })
        .unwrap();
        assert_eq!(summary.total_cohorts, 6);
        assert_eq!(summary.total_reviews, 6);
        assert_eq!(summary.cohorts.len(), 4);

        assert_eq!(
            summarize(CalibrationInput {
                total_reviews: 5,
                total_cohorts: 6,
                cohorts: visible,
            }),
            Err(InvalidCalibration)
        );
    }

    #[test]
    fn accepts_decile_endpoints_and_rejects_cross_band_predictions() {
        let boundary_cohort = cohort(
            "fsrs-rs/123456.0.999999",
            HASH_A,
            4,
            4,
            vec![
                band(0, 1, 1, 0, 0),
                band(1, 1, 1, 0, 199_999),
                band(8, 1, 1, 1, 899_999),
                band(9, 1, 1, 1, 1_000_000),
            ],
        );
        assert!(summarize(input(vec![boundary_cohort])).is_ok());

        let outside_declared_decile = cohort(
            "fsrs-rs/7.0.0",
            HASH_A,
            1,
            1,
            vec![band(7, 1, 1, 1, 699_999)],
        );
        assert_eq!(
            summarize(input(vec![outside_declared_decile])),
            Err(InvalidCalibration)
        );
    }

    #[test]
    fn supports_largest_u64_review_count_without_overflow() {
        let reviews = u64::MAX;
        let summary = summarize(input(vec![cohort(
            "fsrs-rs/7.0.0",
            HASH_A,
            reviews,
            reviews,
            vec![band(9, reviews, reviews, reviews, 1_000_000)],
        )]))
        .unwrap();

        let result = &summary.cohorts[0];
        assert_eq!(result.observed_bps, Some(10_000));
        assert_eq!(result.predicted_bps, Some(10_000));
        assert_eq!(result.brier_milli, Some(0));
    }

    #[test]
    fn rejects_unversioned_or_oversized_scheduler_components() {
        for scheduler in [
            "fsrs-rs/7.0",
            "fsrs-rs/7.0.0.1",
            "fsrs-rs/7.0.1000000",
            "other/7.0.0",
        ] {
            let malformed = cohort(scheduler, HASH_A, 1, 1, vec![band(5, 1, 1, 1, 500_000)]);
            assert_eq!(summarize(input(vec![malformed])), Err(InvalidCalibration));
        }
    }

    #[test]
    fn deserializes_i128_sufficient_statistics() {
        let raw = format!(
            r#"{{"total_reviews":1,"total_cohorts":1,"cohorts":[{{"scheduler":"fsrs-rs/7.0.0","parameters_sha256":"{HASH_A}","reviews":1,"cards":1,"bands":[{{"decile":9,"reviews":1,"cards":1,"recalled":1,"prediction_sum_ppm":1000000,"prediction_square_sum_ppm2":1000000000000,"recalled_prediction_sum_ppm":1000000}}]}}]}}"#,
        );
        let parsed: CalibrationInput = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            parsed.cohorts[0].bands[0].prediction_square_sum_ppm2,
            1_000_000_000_000
        );
    }
}
