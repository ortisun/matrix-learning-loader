//! Notebook rules (ADR 0015).

pub const MAX_TAGS: usize = 12;

/// Tags from what the learner typed: separated by commas or spaces, an
/// optional leading `#`, lowercased, duplicates removed in order. Each tag
/// uses `a-z`, digits and `-`, starts with a letter or digit and has at most
/// 40 characters. Returns `None` for an invalid tag or more than 12 tags.
pub fn parse_tags(input: &str) -> Option<Vec<String>> {
    let mut tags: Vec<String> = Vec::new();
    for raw in input.split(|c: char| c == ',' || c.is_whitespace()) {
        let tag = raw.trim().trim_start_matches('#').to_lowercase();
        if tag.is_empty() {
            continue;
        }
        let valid = tag.len() <= 40
            && tag
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            && tag
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !valid {
            return None;
        }
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    (tags.len() <= MAX_TAGS).then_some(tags)
}

/// The title shown for a note: its own, else the lesson's, else its first
/// non-empty line without Markdown heading marks, shortened.
pub fn display_title(title: Option<&str>, lesson: Option<&str>, body: &str) -> String {
    if let Some(title) = title.map(str::trim).filter(|title| !title.is_empty()) {
        return title.to_owned();
    }
    if let Some(lesson) = lesson.map(str::trim).filter(|lesson| !lesson.is_empty()) {
        return lesson.to_owned();
    }
    let line = body
        .lines()
        .map(|line| line.trim().trim_start_matches('#').trim())
        .find(|line| !line.is_empty())
        .unwrap_or("");
    if line.chars().count() > 80 {
        format!("{}…", line.chars().take(80).collect::<String>().trim_end())
    } else {
        line.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_normalized() {
        assert_eq!(
            parse_tags("#etcd, Control-Plane  exame,etcd"),
            Some(vec!["etcd".into(), "control-plane".into(), "exame".into()])
        );
        assert_eq!(parse_tags("   "), Some(vec![]));
        assert_eq!(parse_tags("ok -bad"), None);
        assert_eq!(parse_tags("ação"), None);
        let thirteen: Vec<String> = (0..13).map(|n| format!("t{n}")).collect();
        assert_eq!(parse_tags(&thirteen.join(" ")), None);
        assert_eq!(parse_tags(&"x".repeat(41)), None);
    }

    #[test]
    fn titles_fall_back_to_the_lesson_then_the_first_line() {
        assert_eq!(
            display_title(Some(" Mine "), Some("Lesson"), "Body"),
            "Mine"
        );
        assert_eq!(display_title(None, Some("DNS"), "Body"), "DNS");
        assert_eq!(display_title(None, None, "\n## Heading\ntext"), "Heading");
        assert!(display_title(None, None, &"w".repeat(100)).ends_with('…'));
    }
}
