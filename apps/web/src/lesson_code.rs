//! Code blocks in lessons: numbered line markers, light syntax colouring for
//! YAML, shell and JSON, and rendering with line numbers, file tabs and a copy
//! button. Line numbers and markers are drawn by CSS, so the code element's
//! text stays exactly the code and copies cleanly.

use crate::Locale;
use leptos::prelude::*;

#[derive(Debug, PartialEq)]
pub(crate) struct CodeFile {
    pub language: Option<String>,
    pub file: Option<String>,
    pub text: String,
    /// What the reader should conclude from the code.
    pub caption: Option<String>,
}

/// A trailing `# (n)` or `// (n)` comment marks a line for the numbered list
/// that follows the block. Returns the code without the marker and `n`.
pub(crate) fn marker(line: &str) -> Option<(&str, u8)> {
    let trimmed = line.trim_end();
    let inner = trimmed.strip_suffix(')')?;
    let open = inner.rfind('(')?;
    let number: u8 = inner[open + 1..]
        .parse()
        .ok()
        .filter(|n| (1..=20).contains(n))?;
    if !inner[open + 1..].bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let before = inner[..open].trim_end();
    let code = before
        .strip_suffix("//")
        .or_else(|| before.strip_suffix('#'))?;
    Some((code.trim_end(), number))
}

pub(crate) fn has_markers(text: &str) -> bool {
    text.lines().any(|line| marker(line).is_some())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    Plain,
    Key,
    Text,
    Comment,
    Flag,
}

impl Tone {
    fn class(self) -> Option<&'static str> {
        match self {
            Self::Plain => None,
            Self::Key => Some("tok-k"),
            Self::Text => Some("tok-s"),
            Self::Comment => Some("tok-c"),
            Self::Flag => Some("tok-f"),
        }
    }
}

type Tokens = Vec<(Tone, String)>;

fn push(tokens: &mut Tokens, tone: Tone, text: &str) {
    if text.is_empty() {
        return;
    }
    match tokens.last_mut() {
        Some((last, existing)) if *last == tone => existing.push_str(text),
        _ => tokens.push((tone, text.to_owned())),
    }
}

/// End of a quoted string starting at `start` (the quote), or the line end.
fn quoted_end(line: &str, start: usize) -> usize {
    let quote = line.as_bytes()[start];
    let mut escaped = false;
    for (offset, byte) in line.bytes().enumerate().skip(start + 1) {
        if escaped {
            escaped = false;
        } else if byte == b'\\' && quote == b'"' {
            escaped = true;
        } else if byte == quote {
            return offset + 1;
        }
    }
    line.len()
}

fn yaml(line: &str) -> Tokens {
    let mut tokens = Vec::new();
    let body = line.trim_start();
    push(&mut tokens, Tone::Plain, &line[..line.len() - body.len()]);
    let mut rest = body;
    if rest.starts_with('#') {
        push(&mut tokens, Tone::Comment, rest);
        return tokens;
    }
    while let Some(after) = rest.strip_prefix("- ") {
        push(&mut tokens, Tone::Plain, "- ");
        rest = after;
    }
    let key_end = rest.find(':').filter(|&colon| {
        colon > 0
            && !rest[..colon].contains([' ', '"', '\'', '#', '{', '['])
            && rest[colon + 1..]
                .chars()
                .next()
                .is_none_or(char::is_whitespace)
    });
    if let Some(colon) = key_end {
        push(&mut tokens, Tone::Key, &rest[..colon]);
        push(&mut tokens, Tone::Plain, ":");
        rest = &rest[colon + 1..];
    }
    let value = rest.trim_start();
    push(&mut tokens, Tone::Plain, &rest[..rest.len() - value.len()]);
    let (end, tone) = if value.starts_with(['"', '\'']) {
        (quoted_end(value, 0), Tone::Text)
    } else {
        (value.find(" #").unwrap_or(value.len()), Tone::Plain)
    };
    push(&mut tokens, tone, &value[..end]);
    let tail = &value[end..];
    match tail.find('#') {
        Some(at) => {
            push(&mut tokens, Tone::Plain, &tail[..at]);
            push(&mut tokens, Tone::Comment, &tail[at..]);
        }
        None => push(&mut tokens, Tone::Plain, tail),
    }
    tokens
}

fn shell(line: &str) -> Tokens {
    let mut tokens = Vec::new();
    // An indented line continues the command above it.
    let mut command = !line.starts_with(char::is_whitespace);
    let mut index = 0;
    let bytes = line.as_bytes();
    if let Some(rest) = line.strip_prefix("$ ") {
        push(&mut tokens, Tone::Comment, "$ ");
        index = line.len() - rest.len();
    }
    while index < line.len() {
        let byte = bytes[index];
        if byte.is_ascii_whitespace() {
            let end = line[index..]
                .find(|c: char| !c.is_whitespace())
                .map_or(line.len(), |offset| index + offset);
            push(&mut tokens, Tone::Plain, &line[index..end]);
            index = end;
            continue;
        }
        if byte == b'#' {
            push(&mut tokens, Tone::Comment, &line[index..]);
            break;
        }
        if byte == b'"' || byte == b'\'' {
            let end = quoted_end(line, index);
            push(&mut tokens, Tone::Text, &line[index..end]);
            // `NAME="value" command`: the assignment is not the command.
            command = command && index > 0 && bytes[index - 1] == b'=';
            index = end;
            continue;
        }
        let end = line[index..]
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
            .map_or(line.len(), |offset| index + offset);
        let word = &line[index..end];
        let tone = if matches!(word, "|" | "||" | "&&" | ";" | "\\") {
            command = true;
            Tone::Plain
        } else if command && !word.contains('=') {
            command = false;
            Tone::Key
        } else if word.starts_with('-') && word.len() > 1 {
            Tone::Flag
        } else {
            Tone::Plain
        };
        push(&mut tokens, tone, word);
        index = end;
    }
    tokens
}

fn json(line: &str) -> Tokens {
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < line.len() {
        let rest = &line[index..];
        if rest.starts_with('"') {
            let end = quoted_end(line, index);
            let is_key = line[end..].trim_start().starts_with(':');
            push(
                &mut tokens,
                if is_key { Tone::Key } else { Tone::Text },
                &line[index..end],
            );
            index = end;
        } else {
            let next = rest.find('"').map_or(line.len(), |offset| index + offset);
            push(&mut tokens, Tone::Plain, &line[index..next]);
            index = next;
        }
    }
    tokens
}

/// Colour one line. Unknown languages stay plain.
pub(crate) fn tokens(language: Option<&str>, line: &str) -> Tokens {
    match language.map(str::to_ascii_lowercase).as_deref() {
        Some("yaml" | "yml") => yaml(line),
        Some("bash" | "sh" | "shell" | "zsh") => shell(line),
        // In a terminal transcript only the lines with a prompt are commands.
        Some("console") if line.starts_with("$ ") => shell(line),
        Some("json") => json(line),
        _ => {
            let mut plain = Vec::new();
            push(&mut plain, Tone::Plain, line);
            plain
        }
    }
}

fn code_lines(file: &CodeFile, locale: Locale) -> AnyView {
    let language = file.language.as_deref();
    let mut views = Vec::new();
    for (index, line) in file.text.split('\n').enumerate() {
        if index > 0 {
            views.push("\n".into_any());
        }
        let (code, number) = match marker(line) {
            Some((code, number)) => (code, Some(number)),
            None => (line, None),
        };
        let parts = tokens(language, code)
            .into_iter()
            .map(|(tone, text)| match tone.class() {
                Some(class) => view! { <span class=class>{text}</span> }.into_any(),
                None => text.into_any(),
            })
            .collect_view();
        let badge = number.map(|number| {
            view! {
                <span class="code-marker" role="img" data-n=number.to_string()
                    aria-label=format!("{} {number}", locale.text("Marker", "Marcador"))></span>
            }
        });
        views.push(
            view! { <span class="code-line" class:marked=number.is_some()>{parts}{badge}</span> }
                .into_any(),
        );
    }
    views.into_iter().collect_view().into_any()
}

fn pre(file: &CodeFile, locale: Locale) -> AnyView {
    view! { <pre tabindex="0"><code>{code_lines(file, locale)}</code></pre> }.into_any()
}

fn copy_button(locale: Locale) -> AnyView {
    view! {
        <button type="button" class="code-copy" data-copied=locale.text("Copied", "Copiado") hidden>
            <svg viewBox="0 0 24 24" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2"></rect>
                <path d="M5 15V6a2 2 0 0 1 2-2h9"></path></svg>
            <span>{locale.text("Copy", "Copiar")}</span>
        </button>
    }
    .into_any()
}

fn caption(file: &CodeFile) -> Option<AnyView> {
    let parts = crate::lesson_text::inline(file.caption.as_deref()?);
    Some(crate::lesson_text::render_inline(parts))
}

/// One code block, labelled with its file name or language.
pub(crate) fn render_code(file: CodeFile, locale: Locale) -> AnyView {
    let label = file
        .file
        .clone()
        .or_else(|| file.language.clone())
        .map(|label| {
            view! { <span class="code-label" class:code-file=file.file.is_some()>{label}</span> }
        });
    // A `text` block is a sum, a layout or a sketch: nothing to name or copy.
    let plain = file.file.is_none() && file.language.as_deref() == Some("text");
    view! {
        <figure class="lesson-code" data-language=file.language.clone()>
            {(!plain).then(|| view! { <div class="code-head">{label}{copy_button(locale)}</div> })}
            {pre(&file, locale)}
            {caption(&file).map(|caption| view! { <figcaption class="lesson-caption">{caption}</figcaption> })}
        </figure>
    }
    .into_any()
}

/// Consecutive named code blocks: one tab per file. Without JavaScript every
/// file shows under its own name.
pub(crate) fn render_group(files: Vec<CodeFile>, locale: Locale, key: usize) -> AnyView {
    let tabs = files
        .iter()
        .enumerate()
        .map(|(index, file)| {
            let selected = index == 0;
            view! {
                <button type="button" role="tab" id=format!("code-{key}-tab-{index}")
                    aria-controls=format!("code-{key}-{index}")
                    aria-selected=if selected { "true" } else { "false" }
                    tabindex=if selected { "0" } else { "-1" }>{file.file.clone()}</button>
            }
        })
        .collect_view();
    let panels = files
        .into_iter()
        .enumerate()
        .map(|(index, file)| {
            view! {
                <div class="code-panel" id=format!("code-{key}-{index}")
                    aria-labelledby=format!("code-{key}-tab-{index}")>
                    <p class="code-panel-file">{file.file.clone()}</p>
                    {pre(&file, locale)}
                    {caption(&file).map(|caption| view! { <p class="lesson-caption">{caption}</p> })}
                </div>
            }
        })
        .collect_view();
    view! {
        <figure class="lesson-code code-group">
            <div class="code-head">
                <div class="code-tabs" role="tablist" aria-label=locale.text("Files", "Arquivos") hidden>{tabs}</div>
                {copy_button(locale)}
            </div>
            {panels}
        </figure>
    }
    .into_any()
}

/// Text of the first rendered code element with tags and comments removed,
/// as the browser's `textContent` would read it (entities stay escaped).
#[cfg(all(test, feature = "ssr"))]
pub(crate) fn code_text(html: &str) -> Option<String> {
    let start = html.find("<pre tabindex=\"0\"><code>")? + "<pre tabindex=\"0\"><code>".len();
    let end = start + html[start..].find("</code></pre>")?;
    let mut text = String::new();
    let mut inside = false;
    for character in html[start..end].chars() {
        match character {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => text.push(character),
            _ => {}
        }
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tones(tokens: Tokens) -> Vec<(Tone, &'static str)> {
        tokens
            .into_iter()
            .map(|(tone, text)| (tone, &*text.leak()))
            .collect()
    }

    #[test]
    fn markers_are_trailing_numbered_comments() {
        assert_eq!(
            marker("    tier: payments # (1)"),
            Some(("    tier: payments", 1))
        );
        assert_eq!(
            marker("kubectl get pods  // (12)"),
            Some(("kubectl get pods", 12))
        );
        assert_eq!(marker("echo '(1)'"), None);
        assert_eq!(marker("value: (1)"), None);
        assert_eq!(marker("# (0)"), None);
        assert!(has_markers("a: b\nc: d # (2)"));
    }

    #[test]
    fn output_and_continued_lines_are_not_commands() {
        assert_eq!(
            tones(super::tokens(Some("console"), "web-1   1/1   Running")),
            vec![(Tone::Plain, "web-1   1/1   Running")]
        );
        assert_eq!(
            tones(super::tokens(Some("console"), "$ ls")),
            vec![(Tone::Comment, "$ "), (Tone::Key, "ls")]
        );
        assert_eq!(
            tones(shell("  cause=\"4.2: fixes fees\" --overwrite")),
            vec![
                (Tone::Plain, "  cause="),
                (Tone::Text, "\"4.2: fixes fees\""),
                (Tone::Plain, " "),
                (Tone::Flag, "--overwrite"),
            ]
        );
    }

    #[test]
    fn yaml_keys_strings_and_comments() {
        assert_eq!(
            tones(yaml("  - name: \"web\" # front")),
            vec![
                (Tone::Plain, "  - "),
                (Tone::Key, "name"),
                (Tone::Plain, ": "),
                (Tone::Text, "\"web\""),
                (Tone::Plain, " "),
                (Tone::Comment, "# front"),
            ]
        );
        assert_eq!(
            tones(yaml("apiVersion: networking.k8s.io/v1")),
            vec![
                (Tone::Key, "apiVersion"),
                (Tone::Plain, ": networking.k8s.io/v1")
            ]
        );
        assert_eq!(tones(yaml("# note")), vec![(Tone::Comment, "# note")]);
        assert_eq!(
            tones(yaml("url: http://x")),
            vec![(Tone::Key, "url"), (Tone::Plain, ": http://x")]
        );
    }

    #[test]
    fn shell_commands_flags_and_strings() {
        assert_eq!(
            tones(shell("$ kubectl -n shop get pods | grep 'a b'")),
            vec![
                (Tone::Comment, "$ "),
                (Tone::Key, "kubectl"),
                (Tone::Plain, " "),
                (Tone::Flag, "-n"),
                (Tone::Plain, " shop get pods | "),
                (Tone::Key, "grep"),
                (Tone::Plain, " "),
                (Tone::Text, "'a b'"),
            ]
        );
        assert_eq!(
            tones(shell("FOO=1 make # build")),
            vec![
                (Tone::Plain, "FOO=1 "),
                (Tone::Key, "make"),
                (Tone::Plain, " "),
                (Tone::Comment, "# build")
            ]
        );
    }

    #[test]
    fn json_keys_and_strings() {
        assert_eq!(
            tones(json("{\"kind\": \"Pod\", \"n\": 1}")),
            vec![
                (Tone::Plain, "{"),
                (Tone::Key, "\"kind\""),
                (Tone::Plain, ": "),
                (Tone::Text, "\"Pod\""),
                (Tone::Plain, ", "),
                (Tone::Key, "\"n\""),
                (Tone::Plain, ": 1}"),
            ]
        );
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn code_text_stays_exact_and_markers_are_drawn() {
        let file = CodeFile {
            language: Some("yaml".into()),
            file: Some("policy.yaml".into()),
            text: "a: <b>\n\n  c: d # (1)".into(),
            caption: None,
        };
        let html = render_code(file, Locale::Portuguese).to_html();
        assert!(html.contains("class=\"code-label code-file\">policy.yaml"));
        assert!(html.contains("&lt;b&gt;"));
        assert!(html.contains("data-n=\"1\""));
        assert!(html.contains("aria-label=\"Marcador 1\""));
        assert!(!html.contains("# (1)"));
        assert!(html.contains("Copiar"));
    }
}
