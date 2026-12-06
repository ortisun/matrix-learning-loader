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

/// The largest file the notebook imports, the same as a note's body.
pub const IMPORT_LIMIT: usize = 65536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportError {
    /// Not a `.md`, `.markdown`, `.txt` or `.csv` file.
    Kind,
    /// Empty, too long, not UTF-8 text, or a CSV that is not a chart table.
    Content,
}

/// A title and Markdown body for a new note from an imported file, for the
/// learner to review before saving. A Markdown file keeps its first `# `
/// heading as the title; a CSV becomes a ```` ```chart ```` fence.
pub fn imported_note(
    file_name: &str,
    bytes: &[u8],
    chart: crate::chart::ChartKind,
) -> Result<(String, String), ImportError> {
    let lower = file_name.to_ascii_lowercase();
    let (stem, extension) = lower
        .rsplit_once('.')
        .map(|(_, extension)| {
            (
                &file_name[..file_name.len() - extension.len() - 1],
                extension,
            )
        })
        .ok_or(ImportError::Kind)?;
    if !matches!(extension, "md" | "markdown" | "txt" | "csv") {
        return Err(ImportError::Kind);
    }
    if bytes.is_empty() || bytes.len() > IMPORT_LIMIT {
        return Err(ImportError::Content);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ImportError::Content)?;
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    if text.contains('\0') || text.trim().is_empty() {
        return Err(ImportError::Content);
    }
    let fallback: String = stem
        .replace(['_', '-'], " ")
        .trim()
        .chars()
        .take(160)
        .collect();
    if extension == "csv" {
        let chart = crate::chart::from_csv(
            chart,
            Some(fallback.clone()).filter(|title| !title.is_empty()),
            &text,
        )
        .map_err(|_| ImportError::Content)?;
        return Ok((
            fallback,
            format!("```chart\n{}\n```\n", crate::chart::fence_body(&chart)),
        ));
    }
    let mut lines = text.lines();
    let first = lines
        .by_ref()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default();
    match first.strip_prefix("# ") {
        Some(heading) if heading.trim().chars().count() <= 160 => {
            let body = lines.collect::<Vec<_>>().join("\n").trim().to_owned();
            if body.is_empty() {
                return Err(ImportError::Content);
            }
            Ok((heading.trim().to_owned(), body))
        }
        _ => Ok((fallback, text.trim().to_owned())),
    }
}

/// A note as a Markdown file: its title as the first heading, then its body.
pub fn exported_note(title: Option<&str>, body: &str) -> String {
    // Browsers submit textareas with CRLF line endings.
    let body = body.replace("\r\n", "\n");
    let body = body.as_str();
    match title.map(str::trim).filter(|title| !title.is_empty()) {
        Some(title) => format!("# {title}\n\n{}\n", body.trim_end()),
        None => format!("{}\n", body.trim_end()),
    }
}

/// A document title as the learner typed it: trimmed, at most 160 characters
/// and without NUL. A blank title leaves the document untitled (`Some(None)`);
/// `None` means it cannot be saved.
pub fn parse_title(input: &str) -> Option<Option<String>> {
    let title = input.trim();
    (title.chars().count() <= 160 && !title.contains('\0'))
        .then(|| (!title.is_empty()).then(|| title.to_owned()))
}

/// The stem of a downloaded document's file name: the title's lowercase
/// ASCII words joined by hyphens, at most 60 characters, or `fallback`.
pub fn file_stem(title: &str, fallback: &str) -> String {
    let slug = title
        .chars()
        .map(|character| {
            let plain = match character {
                'á' | 'à' | 'â' | 'ã' | 'Á' | 'À' | 'Â' | 'Ã' => 'a',
                'é' | 'ê' | 'É' | 'Ê' => 'e',
                'í' | 'Í' => 'i',
                'ó' | 'ô' | 'õ' | 'Ó' | 'Ô' | 'Õ' => 'o',
                'ú' | 'ü' | 'Ú' | 'Ü' => 'u',
                'ç' | 'Ç' => 'c',
                other => other,
            };
            if plain.is_ascii_alphanumeric() {
                plain.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug: String = slug.chars().take(60).collect();
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        fallback.to_owned()
    } else {
        slug.to_owned()
    }
}

/// A file name for an exported note: lowercase words joined by hyphens.
pub fn export_file_name(title: &str) -> String {
    format!("{}.md", file_stem(title, "note"))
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

    #[test]
    fn imported_files_become_note_drafts() {
        use crate::chart::ChartKind;
        let (title, body) = imported_note(
            "etcd-backup.md",
            b"# Backup do etcd\n\nUse `etcdctl snapshot save`.\n",
            ChartKind::Bar,
        )
        .unwrap();
        assert_eq!(title, "Backup do etcd");
        assert_eq!(body, "Use `etcdctl snapshot save`.");
        let (title, body) = imported_note(
            "plain_notes.TXT",
            b"\xef\xbb\xbfline one\r\nline two",
            ChartKind::Bar,
        )
        .unwrap();
        assert_eq!(title, "plain notes");
        assert_eq!(
            body, "line one\nline two",
            "a byte order mark and CRLF are dropped"
        );
        let (title, body) = imported_note(
            "pesos-cka.csv",
            b"Dominio,Peso\nTroubleshooting,30\nStorage,10\n",
            ChartKind::Pie,
        )
        .unwrap();
        assert_eq!(title, "pesos cka");
        assert!(body.starts_with("```chart\npie\ntitle: pesos cka\nunit: Peso\n"));
        assert!(
            crate::chart::parse(
                body.trim()
                    .trim_start_matches("```chart\n")
                    .trim_end_matches("```")
            )
            .is_ok()
        );
        assert_eq!(
            imported_note("diagram.drawio", b"<mxfile/>", ChartKind::Bar),
            Err(ImportError::Kind)
        );
        assert_eq!(
            imported_note("noextension", b"x", ChartKind::Bar),
            Err(ImportError::Kind)
        );
        assert_eq!(
            imported_note("empty.md", b"  \n", ChartKind::Bar),
            Err(ImportError::Content)
        );
        assert_eq!(
            imported_note("bad.md", b"\xff\xfe", ChartKind::Bar),
            Err(ImportError::Content)
        );
        assert_eq!(
            imported_note("only-heading.md", b"# Title\n", ChartKind::Bar),
            Err(ImportError::Content)
        );
        assert_eq!(
            imported_note("words.csv", b"just words\nno numbers", ChartKind::Bar),
            Err(ImportError::Content)
        );
        assert_eq!(
            imported_note("big.md", &vec![b'a'; IMPORT_LIMIT + 1], ChartKind::Bar),
            Err(ImportError::Content)
        );
    }

    #[test]
    fn notes_export_as_markdown_files() {
        assert_eq!(
            exported_note(Some("Pesos"), "Texto\n\n"),
            "# Pesos\n\nTexto\n"
        );
        assert_eq!(exported_note(None, "Texto"), "Texto\n");
        assert_eq!(
            exported_note(Some("T"), "a\r\nb\r\n"),
            "# T\n\na\nb\n",
            "line endings become LF"
        );
        assert_eq!(
            export_file_name("Revisão: Ação & Control-plane!"),
            "revisao-acao-control-plane.md"
        );
        assert_eq!(export_file_name("!!!"), "note.md");
        assert_eq!(
            file_stem("Fluxo · checkout → pagamentos", "drawing"),
            "fluxo-checkout-pagamentos"
        );
        assert_eq!(file_stem("", "drawing"), "drawing");
    }

    #[test]
    fn titles_are_trimmed_bounded_and_optional() {
        assert_eq!(
            parse_title("  Control plane "),
            Some(Some("Control plane".into()))
        );
        assert_eq!(parse_title("   "), Some(None));
        assert_eq!(parse_title(&"x".repeat(160)), Some(Some("x".repeat(160))));
        assert_eq!(parse_title(&"x".repeat(161)), None);
        assert_eq!(parse_title("a\0b"), None);
    }
}
