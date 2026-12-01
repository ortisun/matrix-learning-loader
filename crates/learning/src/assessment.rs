use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fmt};

pub const SINGLE_CHOICE_EXACT_POLICY: &str = "single-choice-exact/1";
const MIN_OPTIONS: usize = 2;
const MAX_OPTIONS: usize = 6;
const MAX_ID_BYTES: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SingleChoiceOption {
    pub id: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SingleChoicePrompt {
    pub id: String,
    pub stem: String,
    pub options: Vec<SingleChoiceOption>,
}

/// Private answer-key material. Deliberately does not implement `Serialize` or `Debug`.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SingleChoiceGrading {
    correct_option_id: String,
    correct_feedback: String,
    incorrect_feedback: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SingleChoiceOutcome {
    Correct,
    Incorrect,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SingleChoiceFeedback {
    pub outcome: SingleChoiceOutcome,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SingleChoiceResult {
    pub policy: String,
    pub prompt_id: String,
    pub selected_option_id: String,
    pub correct_option_id: String,
    pub score: u32,
    pub maximum: u32,
    pub feedback: SingleChoiceFeedback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SingleChoiceError {
    InvalidPromptId,
    InvalidStem,
    InvalidOptionCount,
    InvalidOptionId,
    DuplicateOptionId,
    InvalidOptionText,
    InvalidFeedback,
    AnswerKeyNotFound,
    UnknownSelectedOption,
}

impl fmt::Display for SingleChoiceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidPromptId => "invalid single-choice prompt id",
            Self::InvalidStem => "invalid single-choice prompt stem",
            Self::InvalidOptionCount => "single-choice prompt must have 2 to 6 options",
            Self::InvalidOptionId => "invalid single-choice option id",
            Self::DuplicateOptionId => "duplicate single-choice option id",
            Self::InvalidOptionText => "invalid single-choice option text",
            Self::InvalidFeedback => "invalid single-choice feedback",
            Self::AnswerKeyNotFound => "single-choice answer key does not match an option",
            Self::UnknownSelectedOption => "selected single-choice option does not exist",
        })
    }
}

impl std::error::Error for SingleChoiceError {}

pub struct GradingMaterial<'a> {
    pub correct_option_id: &'a str,
    pub correct_feedback: &'a str,
    pub incorrect_feedback: &'a str,
}

impl SingleChoiceGrading {
    /// Expose the private fields to the trusted authoring persistence adapter.
    pub fn import_material(&self) -> GradingMaterial<'_> {
        GradingMaterial {
            correct_option_id: &self.correct_option_id,
            correct_feedback: &self.correct_feedback,
            incorrect_feedback: &self.incorrect_feedback,
        }
    }

    pub fn new(
        correct_option_id: impl Into<String>,
        correct_feedback: impl Into<String>,
        incorrect_feedback: impl Into<String>,
    ) -> Result<Self, SingleChoiceError> {
        let material = Self {
            correct_option_id: correct_option_id.into(),
            correct_feedback: correct_feedback.into(),
            incorrect_feedback: incorrect_feedback.into(),
        };
        material.validate()?;
        Ok(material)
    }

    fn validate(&self) -> Result<(), SingleChoiceError> {
        if !stable_id(&self.correct_option_id) {
            return Err(SingleChoiceError::InvalidOptionId);
        }
        if !meaningful(&self.correct_feedback) || !meaningful(&self.incorrect_feedback) {
            return Err(SingleChoiceError::InvalidFeedback);
        }
        Ok(())
    }
}

pub struct SingleChoiceEvaluator {
    prompt: SingleChoicePrompt,
    grading: SingleChoiceGrading,
}

impl SingleChoiceEvaluator {
    pub fn new(
        prompt: SingleChoicePrompt,
        grading: SingleChoiceGrading,
    ) -> Result<Self, SingleChoiceError> {
        validate_prompt(&prompt)?;
        grading.validate()?;
        if !prompt
            .options
            .iter()
            .any(|option| option.id == grading.correct_option_id)
        {
            return Err(SingleChoiceError::AnswerKeyNotFound);
        }
        Ok(Self { prompt, grading })
    }

    pub fn prompt(&self) -> &SingleChoicePrompt {
        &self.prompt
    }

    pub fn evaluate(
        &self,
        selected_option_id: &str,
    ) -> Result<SingleChoiceResult, SingleChoiceError> {
        if !self
            .prompt
            .options
            .iter()
            .any(|option| option.id == selected_option_id)
        {
            return Err(SingleChoiceError::UnknownSelectedOption);
        }
        let correct = selected_option_id == self.grading.correct_option_id;
        Ok(SingleChoiceResult {
            policy: SINGLE_CHOICE_EXACT_POLICY.to_owned(),
            prompt_id: self.prompt.id.clone(),
            selected_option_id: selected_option_id.to_owned(),
            correct_option_id: self.grading.correct_option_id.clone(),
            score: if correct { 1 } else { 0 },
            maximum: 1,
            feedback: SingleChoiceFeedback {
                outcome: if correct {
                    SingleChoiceOutcome::Correct
                } else {
                    SingleChoiceOutcome::Incorrect
                },
                message: if correct {
                    self.grading.correct_feedback.clone()
                } else {
                    self.grading.incorrect_feedback.clone()
                },
            },
        })
    }
}

fn validate_prompt(prompt: &SingleChoicePrompt) -> Result<(), SingleChoiceError> {
    if !stable_id(&prompt.id) {
        return Err(SingleChoiceError::InvalidPromptId);
    }
    if !meaningful(&prompt.stem) {
        return Err(SingleChoiceError::InvalidStem);
    }
    if !(MIN_OPTIONS..=MAX_OPTIONS).contains(&prompt.options.len()) {
        return Err(SingleChoiceError::InvalidOptionCount);
    }
    let mut ids = HashSet::with_capacity(prompt.options.len());
    for option in &prompt.options {
        if !stable_id(&option.id) {
            return Err(SingleChoiceError::InvalidOptionId);
        }
        if !ids.insert(option.id.as_str()) {
            return Err(SingleChoiceError::DuplicateOptionId);
        }
        if !meaningful(&option.text) {
            return Err(SingleChoiceError::InvalidOptionText);
        }
    }
    Ok(())
}

fn stable_id(value: &str) -> bool {
    let mut bytes = value.bytes();
    value.len() <= MAX_ID_BYTES
        && bytes
            .next()
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
        && bytes
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
}

fn meaningful(value: &str) -> bool {
    !value.is_empty() && value.trim() == value
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option(id: &str) -> SingleChoiceOption {
        SingleChoiceOption {
            id: id.to_owned(),
            text: format!("Option {id}"),
        }
    }

    fn prompt(ids: &[&str]) -> SingleChoicePrompt {
        SingleChoicePrompt {
            id: "question-1".to_owned(),
            stem: "Which option is exact?".to_owned(),
            options: ids.iter().map(|id| option(id)).collect(),
        }
    }

    fn evaluator() -> SingleChoiceEvaluator {
        SingleChoiceEvaluator::new(
            prompt(&["alpha", "beta", "gamma"]),
            SingleChoiceGrading::new("beta", "Correct.", "Review the lesson.").unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn prompt_serializes_in_declared_order_without_answer_material() {
        let evaluator = evaluator();
        let encoded = serde_json::to_string(evaluator.prompt()).unwrap();
        let decoded: SingleChoicePrompt = serde_json::from_str(&encoded).unwrap();

        assert_eq!(
            decoded
                .options
                .iter()
                .map(|option| option.id.as_str())
                .collect::<Vec<_>>(),
            vec!["alpha", "beta", "gamma"]
        );
        assert!(!encoded.contains("correct_option_id"));
        assert!(!encoded.contains("Review the lesson."));
    }

    #[test]
    fn accepts_two_through_six_unique_ordered_options() {
        for count in MIN_OPTIONS..=MAX_OPTIONS {
            let ids = ["a", "b", "c", "d", "e", "f"];
            let evaluator = SingleChoiceEvaluator::new(
                prompt(&ids[..count]),
                SingleChoiceGrading::new("a", "yes", "no").unwrap(),
            );
            assert!(evaluator.is_ok(), "rejected {count} options");
        }
    }

    #[test]
    fn rejects_option_count_duplicate_ids_and_missing_key() {
        for ids in [&["a"][..], &["a", "b", "c", "d", "e", "f", "g"][..]] {
            assert_eq!(
                SingleChoiceEvaluator::new(
                    prompt(ids),
                    SingleChoiceGrading::new("a", "yes", "no").unwrap(),
                )
                .err()
                .unwrap(),
                SingleChoiceError::InvalidOptionCount
            );
        }
        assert_eq!(
            SingleChoiceEvaluator::new(
                prompt(&["a", "a"]),
                SingleChoiceGrading::new("a", "yes", "no").unwrap(),
            )
            .err()
            .unwrap(),
            SingleChoiceError::DuplicateOptionId
        );
        assert_eq!(
            SingleChoiceEvaluator::new(
                prompt(&["a", "b"]),
                SingleChoiceGrading::new("c", "yes", "no").unwrap(),
            )
            .err()
            .unwrap(),
            SingleChoiceError::AnswerKeyNotFound
        );
    }

    #[test]
    fn rejects_unstable_ids_blank_option_text_and_blank_feedback() {
        for id in [".hidden", "two words", "opção"] {
            assert_eq!(
                SingleChoiceEvaluator::new(
                    prompt(&["a", id]),
                    SingleChoiceGrading::new("a", "yes", "no").unwrap(),
                )
                .err()
                .unwrap(),
                SingleChoiceError::InvalidOptionId
            );
        }
        let mut blank = prompt(&["a", "b"]);
        blank.options[1].text = " ".to_owned();
        assert_eq!(
            SingleChoiceEvaluator::new(blank, SingleChoiceGrading::new("a", "yes", "no").unwrap(),)
                .err()
                .unwrap(),
            SingleChoiceError::InvalidOptionText
        );
        assert_eq!(
            SingleChoiceGrading::new("a", "", "no").err().unwrap(),
            SingleChoiceError::InvalidFeedback
        );
        let deserialized: SingleChoiceGrading = serde_json::from_str(
            r#"{"correct_option_id":"a","correct_feedback":"","incorrect_feedback":"no"}"#,
        )
        .unwrap();
        assert_eq!(
            SingleChoiceEvaluator::new(prompt(&["a", "b"]), deserialized)
                .err()
                .unwrap(),
            SingleChoiceError::InvalidFeedback
        );
    }

    #[test]
    fn exact_policy_scores_correct_and_incorrect_answers_deterministically() {
        let evaluator = evaluator();
        let correct = evaluator.evaluate("beta").unwrap();
        let incorrect = evaluator.evaluate("alpha").unwrap();

        assert_eq!((correct.score, correct.maximum), (1, 1));
        assert_eq!(correct.policy, SINGLE_CHOICE_EXACT_POLICY);
        assert_eq!(correct.feedback.outcome, SingleChoiceOutcome::Correct);
        assert_eq!(correct.feedback.message, "Correct.");
        assert_eq!((incorrect.score, incorrect.maximum), (0, 1));
        assert_eq!(incorrect.policy, SINGLE_CHOICE_EXACT_POLICY);
        assert_eq!(incorrect.feedback.outcome, SingleChoiceOutcome::Incorrect);
        assert_eq!(incorrect.feedback.message, "Review the lesson.");
    }

    #[test]
    fn unknown_or_malformed_submitted_option_is_an_error() {
        let evaluator = evaluator();
        for selected in ["missing", " beta", ""] {
            assert_eq!(
                evaluator.evaluate(selected).unwrap_err(),
                SingleChoiceError::UnknownSelectedOption
            );
        }
    }
}
