//! The learner's home data from `workspace.home_dashboard` (study time, cards
//! due, studied programs, the lesson to resume, recent mistakes) and the date
//! helpers of the home. Today (`today_page`) builds the session from it.

use crate::{Link, Locale};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StudyDay {
    pub date: String,
    pub seconds: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Study {
    pub today: i64,
    pub last_30: i64,
    pub previous_30: i64,
    pub streak: i64,
    pub best_streak: i64,
    pub active_days: i64,
    #[serde(default)]
    pub days: Vec<StudyDay>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cards {
    pub due: i64,
    pub total: i64,
    pub reviews_30: i64,
    pub again_30: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LessonRef {
    pub edition: String,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub program: String,
    pub name: String,
    pub version: String,
    pub focus: bool,
    pub lessons: i64,
    pub started: i64,
    /// Lessons the learner marked as completed (filled in by the server).
    #[serde(default)]
    pub completed: i64,
    #[serde(default)]
    pub last: Option<LessonRef>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Domain {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub weight: Option<f64>,
    pub lessons: i64,
    pub started: i64,
    #[serde(default)]
    pub earned: Option<f64>,
    #[serde(default)]
    pub possible: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ExamScore {
    pub title: String,
    pub submitted_at: String,
    pub score: f64,
    pub maximum: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Resume {
    pub edition: String,
    pub title: String,
    pub program_name: String,
    #[serde(default)]
    pub seconds: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ActiveLab {
    pub id: String,
    pub title: String,
    pub state: String,
    pub expires_at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mistake {
    pub id: String,
    pub question: String,
    #[serde(default)]
    pub category: Option<String>,
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    #[serde(default)]
    pub target_date: Option<String>,
    pub daily_minutes: i64,
}

/// Readiness of the focus program, from the readiness evaluation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadinessSummary {
    pub title: String,
    /// 0–100, absent until coverage and every signal reach their minimum.
    pub percent: Option<u8>,
    pub assessed: u32,
    pub total: u32,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct HomeDashboard {
    pub today: String,
    pub study: Study,
    pub cards: Cards,
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub domains: Vec<Domain>,
    #[serde(default)]
    pub exams: Vec<ExamScore>,
    #[serde(default)]
    pub resume: Option<Resume>,
    #[serde(default)]
    pub lab: Option<ActiveLab>,
    #[serde(default)]
    pub mistakes: Vec<Mistake>,
    #[serde(default)]
    pub plan: Option<Plan>,
    #[serde(skip_deserializing, default)]
    pub readiness: Option<ReadinessSummary>,
    #[serde(skip_deserializing, default)]
    pub programs: Vec<Link>,
    #[serde(skip_deserializing, default)]
    pub can_manage: bool,
    #[serde(skip_deserializing, default)]
    pub can_review: bool,
}

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

pub fn parse_date(value: &str) -> Option<i64> {
    let mut parts = value.get(..10)?.split('-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;
    Some(days_from_civil(year, month, day))
}

/// Monday is 0.
fn weekday(days: i64) -> i64 {
    (days + 3).rem_euclid(7)
}

const WEEKDAYS: [(&str, &str); 7] = [
    ("Monday", "segunda"),
    ("Tuesday", "terça"),
    ("Wednesday", "quarta"),
    ("Thursday", "quinta"),
    ("Friday", "sexta"),
    ("Saturday", "sábado"),
    ("Sunday", "domingo"),
];
const MONTHS: [(&str, &str); 12] = [
    ("January", "janeiro"),
    ("February", "fevereiro"),
    ("March", "março"),
    ("April", "abril"),
    ("May", "maio"),
    ("June", "junho"),
    ("July", "julho"),
    ("August", "agosto"),
    ("September", "setembro"),
    ("October", "outubro"),
    ("November", "novembro"),
    ("December", "dezembro"),
];

/// "Wednesday, December 2" / "quarta, 2 de dezembro".
pub fn long_date(locale: Locale, days: i64) -> String {
    let (_, month, day) = civil_from_days(days);
    let (english_day, portuguese_day) = WEEKDAYS[weekday(days) as usize];
    let (english_month, portuguese_month) = MONTHS[(month - 1) as usize];
    match locale {
        Locale::English => format!("{english_day}, {english_month} {day}"),
        Locale::Portuguese => format!("{portuguese_day}, {day} de {portuguese_month}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_helpers_round_trip() {
        let day = days_from_civil(2026, 12, 2);
        assert_eq!(civil_from_days(day), (2026, 12, 2));
        assert_eq!(parse_date("2026-12-02"), Some(day));
        assert_eq!(weekday(day), 2, "2 December 2026 is a Wednesday");
        assert_eq!(long_date(Locale::Portuguese, day), "quarta, 2 de dezembro");
        assert_eq!(long_date(Locale::English, day), "Wednesday, December 2");
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
    }
}
