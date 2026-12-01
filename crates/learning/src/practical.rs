use serde::{Deserialize, Serialize};
use std::fmt;

const MAX_CRITERIA: usize = 32;
const MAX_RESULT_BYTES: usize = 1024 * 1024;
const MAX_PATH_BYTES: usize = 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PracticalSourceRow {
    pub assessed_count: i64,
    pub latest_attempt_id: String,
    pub submitted_at: String,
    pub result: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticalRecord {
    pub assessed_count: u32,
    pub latest_attempt_id: String,
    pub submitted_at: String,
    pub score: u32,
    pub maximum: u32,
    pub criteria_met: u32,
    pub criteria_total: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnmetCriterion {
    pub ordinal: u32,
    pub path: String,
    pub earned: u32,
    pub possible: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticalAssessment {
    pub score: u32,
    pub maximum: u32,
    pub criteria_total: u32,
    pub unmet: Vec<UnmetCriterion>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PracticeNext {
    ReviewLesson {
        criterion: String,
        earned: u32,
        possible: u32,
        href: String,
        locale: String,
    },
    ResumeAttempt {
        href: String,
    },
    PracticeLab {
        href: String,
        title: String,
    },
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PracticalError {
    InvalidAssessedCount,
    MalformedResult,
    ResultTooLarge,
    EmptyCriteria,
    TooManyCriteria,
    InvalidCriterion,
    TotalOverflow,
    ScoreMismatch,
}

impl fmt::Display for PracticalError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidAssessedCount => "invalid practical assessment count",
            Self::MalformedResult => "malformed practical result",
            Self::ResultTooLarge => "practical result exceeds its size limit",
            Self::EmptyCriteria => "practical result has no criteria",
            Self::TooManyCriteria => "practical result has too many criteria",
            Self::InvalidCriterion => "invalid practical criterion",
            Self::TotalOverflow => "practical criterion totals overflow",
            Self::ScoreMismatch => "practical result totals do not match its criteria",
        })
    }
}

impl std::error::Error for PracticalError {}

#[derive(Debug, Serialize, Deserialize)]
pub struct PracticalGrade {
    pub score: u32,
    pub maximum: u32,
    pub criteria: Vec<GradedCriterion>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct GradedCriterion {
    pub path: String,
    pub earned: u32,
    pub possible: u32,
}

pub fn practical_record(
    row: PracticalSourceRow,
) -> Result<(PracticalRecord, Option<UnmetCriterion>), PracticalError> {
    let assessed_count = u32::try_from(row.assessed_count)
        .ok()
        .filter(|count| *count > 0)
        .ok_or(PracticalError::InvalidAssessedCount)?;
    let assessment = practical_assessment(&row.result)?;
    let criteria_met = assessment.criteria_total - assessment.unmet.len() as u32;
    Ok((
        PracticalRecord {
            assessed_count,
            latest_attempt_id: row.latest_attempt_id,
            submitted_at: row.submitted_at,
            score: assessment.score,
            maximum: assessment.maximum,
            criteria_met,
            criteria_total: assessment.criteria_total,
        },
        assessment.unmet.into_iter().next(),
    ))
}

pub fn practical_grade(result: &str) -> Result<PracticalGrade, PracticalError> {
    if result.len() > MAX_RESULT_BYTES {
        return Err(PracticalError::ResultTooLarge);
    }
    let stored: PracticalGrade =
        serde_json::from_str(result).map_err(|_| PracticalError::MalformedResult)?;
    if stored.criteria.is_empty() {
        return Err(PracticalError::EmptyCriteria);
    }
    if stored.criteria.len() > MAX_CRITERIA {
        return Err(PracticalError::TooManyCriteria);
    }

    let mut earned_total = 0_u32;
    let mut possible_total = 0_u32;
    for criterion in &stored.criteria {
        if criterion.path.is_empty()
            || criterion.path.len() > MAX_PATH_BYTES
            || criterion.path.trim() != criterion.path
            || criterion.possible == 0
            || criterion.earned > criterion.possible
        {
            return Err(PracticalError::InvalidCriterion);
        }
        earned_total = earned_total
            .checked_add(criterion.earned)
            .ok_or(PracticalError::TotalOverflow)?;
        possible_total = possible_total
            .checked_add(criterion.possible)
            .ok_or(PracticalError::TotalOverflow)?;
    }
    if stored.score != earned_total || stored.maximum != possible_total {
        return Err(PracticalError::ScoreMismatch);
    }

    Ok(stored)
}

pub fn practical_assessment(result: &str) -> Result<PracticalAssessment, PracticalError> {
    let grade = practical_grade(result)?;
    let criteria_total = grade.criteria.len() as u32;
    let unmet = grade
        .criteria
        .into_iter()
        .enumerate()
        .filter(|(_, criterion)| criterion.earned < criterion.possible)
        .map(|(index, criterion)| UnmetCriterion {
            ordinal: index as u32 + 1,
            path: criterion.path,
            earned: criterion.earned,
            possible: criterion.possible,
        })
        .collect();
    Ok(PracticalAssessment {
        score: grade.score,
        maximum: grade.maximum,
        criteria_total,
        unmet,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_all_graded_criteria_without_captured_material() {
        let grade = practical_grade(
            r#"{"score":70,"maximum":100,"criteria":[
                {"path":"report","earned":70,"possible":70,"bytes":"private"},
                {"path":"checksum","earned":0,"possible":30}] }"#,
        )
        .unwrap();
        assert_eq!(grade.score, 70);
        assert_eq!(grade.maximum, 100);
        assert_eq!(grade.criteria[0].path, "report");
        assert_eq!(grade.criteria[1].earned, 0);
        assert!(!serde_json::to_string(&grade).unwrap().contains("private"));
    }

    fn row(result: &str) -> PracticalSourceRow {
        PracticalSourceRow {
            assessed_count: 3,
            latest_attempt_id: "attempt-3".to_owned(),
            submitted_at: "2026-11-29 12:00:00".to_owned(),
            result: result.to_owned(),
        }
    }

    #[test]
    fn summarizes_valid_result_and_preserves_zero_earned_unmet_criterion() {
        let (record, unmet) = practical_record(row(r#"{"score":70,"maximum":100,"criteria":[
                {"path":"release","earned":70,"possible":70},
                {"path":"checksum","earned":0,"possible":30}
            ]}"#))
        .unwrap();

        assert_eq!(record.assessed_count, 3);
        assert_eq!(record.latest_attempt_id, "attempt-3");
        assert_eq!(record.score, 70);
        assert_eq!(record.maximum, 100);
        assert_eq!(record.criteria_met, 1);
        assert_eq!(record.criteria_total, 2);
        assert_eq!(
            unmet,
            Some(UnmetCriterion {
                ordinal: 2,
                path: "checksum".to_owned(),
                earned: 0,
                possible: 30,
            })
        );
    }

    #[test]
    fn accepts_fully_met_result_without_an_unmet_criterion() {
        let (record, unmet) = practical_record(row(
            r#"{"score":100,"maximum":100,"criteria":[{"path":"release","earned":100,"possible":100}]}"#,
        ))
        .unwrap();

        assert_eq!(record.criteria_met, 1);
        assert_eq!(record.criteria_total, 1);
        assert_eq!(unmet, None);
    }

    #[test]
    fn exposes_all_unmet_criteria_with_their_original_positions() {
        let result = practical_assessment(
            r#"{"score":5,"maximum":12,"criteria":[
                {"path":"release","earned":3,"possible":3},
                {"path":"checksum","earned":2,"possible":5},
                {"path":"manifest","earned":0,"possible":4}
            ]}"#,
        )
        .unwrap();
        assert_eq!(result.criteria_total, 3);
        assert_eq!((result.score, result.maximum), (5, 12));
        assert_eq!(
            result
                .unmet
                .iter()
                .map(|criterion| criterion.ordinal)
                .collect::<Vec<_>>(),
            vec![2, 3]
        );
    }

    #[test]
    fn rejects_malformed_or_out_of_range_json_numbers() {
        for result in [
            r#"{"score":-1,"maximum":1,"criteria":[{"path":"f","earned":0,"possible":1}]}"#,
            r#"{"score":0.5,"maximum":1,"criteria":[{"path":"f","earned":0,"possible":1}]}"#,
            r#"{"score":"0","maximum":1,"criteria":[{"path":"f","earned":0,"possible":1}]}"#,
            r#"{"score":0,"maximum":4294967296,"criteria":[{"path":"f","earned":0,"possible":1}]}"#,
        ] {
            assert_eq!(
                practical_record(row(result)).unwrap_err(),
                PracticalError::MalformedResult
            );
        }
    }

    #[test]
    fn rejects_empty_and_invalid_criteria() {
        assert_eq!(
            practical_record(row(r#"{"score":0,"maximum":0,"criteria":[]}"#)).unwrap_err(),
            PracticalError::EmptyCriteria
        );
        for result in [
            r#"{"score":0,"maximum":0,"criteria":[{"path":"f","earned":0,"possible":0}]}"#,
            r#"{"score":2,"maximum":1,"criteria":[{"path":"f","earned":2,"possible":1}]}"#,
            r#"{"score":0,"maximum":1,"criteria":[{"path":"","earned":0,"possible":1}]}"#,
        ] {
            assert_eq!(
                practical_record(row(result)).unwrap_err(),
                PracticalError::InvalidCriterion
            );
        }
    }

    #[test]
    fn rejects_checked_total_overflow() {
        assert_eq!(
            practical_record(row(r#"{"score":0,"maximum":4294967295,"criteria":[
                    {"path":"first","earned":0,"possible":4294967295},
                    {"path":"second","earned":0,"possible":1}
                ]}"#,))
            .unwrap_err(),
            PracticalError::TotalOverflow
        );
    }

    #[test]
    fn rejects_reported_score_or_maximum_that_disagrees_with_criteria() {
        for result in [
            r#"{"score":9,"maximum":10,"criteria":[{"path":"f","earned":8,"possible":10}]}"#,
            r#"{"score":8,"maximum":11,"criteria":[{"path":"f","earned":8,"possible":10}]}"#,
        ] {
            assert_eq!(
                practical_record(row(result)).unwrap_err(),
                PracticalError::ScoreMismatch
            );
        }
    }

    #[test]
    fn rejects_invalid_assessed_count() {
        let mut source =
            row(r#"{"score":1,"maximum":1,"criteria":[{"path":"f","earned":1,"possible":1}]}"#);
        source.assessed_count = 0;
        assert_eq!(
            practical_record(source).unwrap_err(),
            PracticalError::InvalidAssessedCount
        );
    }
}
