use crate::assessment::{
    SingleChoiceEvaluator, SingleChoiceGrading, SingleChoiceOption, SingleChoicePrompt,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AccessProfile {
    TimedPractice,
    StrictClosedBook,
}

impl AccessProfile {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "timed-practice/1" => Some(Self::TimedPractice),
            "strict-theory-closed-book/1" => Some(Self::StrictClosedBook),
            _ => None,
        }
    }

    /// Practical blueprints use their own closed-book identifier because the
    /// permitted surface differs: the attempt's terminal stays available.
    pub fn parse_practical(value: &str) -> Option<Self> {
        match value {
            "timed-practice/1" => Some(Self::TimedPractice),
            "strict-practical-closed-book/1" => Some(Self::StrictClosedBook),
            _ => None,
        }
    }
}

/// The trusted PostgreSQL grading adapter is the sole caller that decodes this material.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GradingInput {
    ordinal: i32,
    prompt_id: String,
    stem: String,
    options: Vec<SingleChoiceOption>,
    correct_option_id: String,
    correct_feedback: String,
    incorrect_feedback: String,
    selected: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ExamResult {
    pub score: u32,
    pub maximum: u32,
    pub items: Vec<ExamItemResult>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct ObjectiveQualification {
    pub points_hundredths: u16,
    pub minimum_hundredths: u16,
    pub qualifies: bool,
}

impl ExamResult {
    /// Reports a 0–100 objective score while retaining the original answer evidence.
    /// Qualification uses the exact fraction, before rounding the displayed score.
    pub fn objective_qualification(
        &self,
        minimum_hundredths: u16,
    ) -> Result<ObjectiveQualification, InvalidExamSnapshot> {
        if !(1..=10_000).contains(&minimum_hundredths)
            || !(1..=50).contains(&self.maximum)
            || self.score > self.maximum
        {
            return Err(InvalidExamSnapshot);
        }
        let scaled = self.score * 10_000;
        Ok(ObjectiveQualification {
            points_hundredths: ((scaled + self.maximum / 2) / self.maximum) as u16,
            minimum_hundredths,
            qualifies: scaled >= u32::from(minimum_hundredths) * self.maximum,
        })
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ExamItemResult {
    pub ordinal: i32,
    pub stem: String,
    pub selected: Option<String>,
    pub correct: String,
    pub earned: u32,
    pub feedback: Option<String>,
}

#[derive(Debug)]
pub struct InvalidExamSnapshot;

pub fn grade(inputs: Vec<GradingInput>) -> Result<ExamResult, InvalidExamSnapshot> {
    if !(1..=50).contains(&inputs.len()) {
        return Err(InvalidExamSnapshot);
    }
    let maximum = inputs.len() as u32;
    let mut score = 0;
    let mut items = Vec::with_capacity(inputs.len());
    for (index, input) in inputs.into_iter().enumerate() {
        if input.ordinal != index as i32 + 1 {
            return Err(InvalidExamSnapshot);
        }
        let grading = SingleChoiceGrading::new(
            &input.correct_option_id,
            input.correct_feedback,
            input.incorrect_feedback,
        )
        .map_err(|_| InvalidExamSnapshot)?;
        let evaluator = SingleChoiceEvaluator::new(
            SingleChoicePrompt {
                id: input.prompt_id,
                stem: input.stem,
                options: input.options,
            },
            grading,
        )
        .map_err(|_| InvalidExamSnapshot)?;
        let prompt = evaluator.prompt();
        let option_text = |id: &str| {
            prompt
                .options
                .iter()
                .find(|option| option.id == id)
                .map(|option| option.text.clone())
                .ok_or(InvalidExamSnapshot)
        };
        let (selected, earned, feedback) = match input.selected {
            Some(selected) => {
                let result = evaluator
                    .evaluate(&selected)
                    .map_err(|_| InvalidExamSnapshot)?;
                (
                    Some(option_text(&selected)?),
                    result.score,
                    Some(result.feedback.message),
                )
            }
            None => (None, 0, None),
        };
        score += earned;
        items.push(ExamItemResult {
            ordinal: input.ordinal,
            stem: prompt.stem.clone(),
            selected,
            correct: option_text(&input.correct_option_id)?,
            earned,
            feedback,
        });
    }
    Ok(ExamResult {
        score,
        maximum,
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_book_identifiers_are_specific_to_the_exam_kind() {
        assert!(matches!(
            AccessProfile::parse_practical("strict-practical-closed-book/1"),
            Some(AccessProfile::StrictClosedBook)
        ));
        assert!(matches!(
            AccessProfile::parse_practical("timed-practice/1"),
            Some(AccessProfile::TimedPractice)
        ));
        assert!(AccessProfile::parse_practical("strict-theory-closed-book/1").is_none());
        assert!(AccessProfile::parse("strict-practical-closed-book/1").is_none());
    }

    #[test]
    fn objective_threshold_compares_the_exact_fraction_at_the_boundary() {
        let half = grade(vec![item(1, Some("b")), item(2, None)]).unwrap();
        let at_boundary = half.objective_qualification(5000).unwrap();
        assert_eq!(at_boundary.points_hundredths, 5000);
        assert!(at_boundary.qualifies);
        assert!(!half.objective_qualification(5001).unwrap().qualifies);
        let missed = grade(vec![item(1, Some("a")), item(2, None)]).unwrap();
        assert_eq!(
            missed
                .objective_qualification(5000)
                .unwrap()
                .points_hundredths,
            0
        );
        assert!(!missed.objective_qualification(5000).unwrap().qualifies);

        let two_thirds =
            grade(vec![item(1, Some("b")), item(2, Some("b")), item(3, None)]).unwrap();
        let rounded = two_thirds.objective_qualification(6667).unwrap();
        assert_eq!(rounded.points_hundredths, 6667);
        assert!(!rounded.qualifies);
        assert!(two_thirds.objective_qualification(6666).unwrap().qualifies);
        assert!(two_thirds.objective_qualification(0).is_err());
        assert!(two_thirds.objective_qualification(10_001).is_err());
    }

    fn item(ordinal: i32, selected: Option<&str>) -> GradingInput {
        GradingInput {
            ordinal,
            prompt_id: "question".into(),
            stem: "Explain the choice".into(),
            options: vec![
                SingleChoiceOption {
                    id: "a".into(),
                    text: "First".into(),
                },
                SingleChoiceOption {
                    id: "b".into(),
                    text: "Second".into(),
                },
            ],
            correct_option_id: "b".into(),
            correct_feedback: "Correct explanation".into(),
            incorrect_feedback: "Incorrect explanation".into(),
            selected: selected.map(str::to_owned),
        }
    }

    #[test]
    fn scores_answers_in_order_and_marks_unanswered_without_feedback() {
        let result = grade(vec![item(1, Some("b")), item(2, None), item(3, Some("a"))]).unwrap();
        assert_eq!((result.score, result.maximum), (1, 3));
        assert_eq!(result.items[0].selected.as_deref(), Some("Second"));
        assert_eq!(
            result.items[0].feedback.as_deref(),
            Some("Correct explanation")
        );
        assert!(result.items[1].selected.is_none());
        assert!(result.items[1].feedback.is_none());
        assert_eq!(result.items[1].correct, "Second");
        assert_eq!(
            result.items[2].feedback.as_deref(),
            Some("Incorrect explanation")
        );
    }

    #[test]
    fn refuses_corrupt_snapshot_without_partial_result() {
        assert!(grade(vec![]).is_err());
        assert!(grade(vec![item(1, Some("b")), item(3, None)]).is_err());
        assert!(grade(vec![item(1, Some("missing"))]).is_err());
    }
}
