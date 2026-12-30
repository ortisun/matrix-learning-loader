//! What the copy button puts on the clipboard. The code of a file is copied as
//! it is. Commands go without their comments: an interactive zsh, the default
//! terminal of macOS, does not know comments and runs `#` as a command.

/// Languages of blocks that a reader pastes in a terminal.
pub(crate) fn is_terminal(language: &str) -> bool {
    matches!(language, "bash" | "sh" | "shell" | "zsh" | "console")
}

#[derive(Clone, Copy, PartialEq)]
enum Inside {
    Parenthesis,
    Double,
    Single,
}

/// The text to paste: the commands, without the prompts and the outputs of a
/// transcript, and without comments.
pub(crate) fn commands(text: &str) -> String {
    if !text.lines().any(|line| line.starts_with("$ ")) {
        return without_comments(text);
    }
    let mut kept: Vec<&str> = Vec::new();
    let (mut open, mut documents) = (Vec::new(), Vec::new());
    let mut continues = false;
    for line in text.lines() {
        let command = match line.strip_prefix("$ ") {
            Some(command) => command,
            None if continues => line,
            None => continue,
        };
        kept.push(command);
        if documents
            .first()
            .is_some_and(|(end, _): &(String, bool)| end == command)
        {
            documents.remove(0);
        } else if documents.is_empty() {
            comment_start(command, &mut open, &mut documents);
        }
        continues = command.ends_with('\\') || !open.is_empty() || !documents.is_empty();
    }
    without_comments(&kept.join("\n"))
}

/// The commands without their comments. A `#` inside quotes, inside a word or
/// in a here-document is code and stays. Text that does not close what it opens
/// comes back unchanged.
pub(crate) fn without_comments(text: &str) -> String {
    let mut open: Vec<Inside> = Vec::new();
    let mut documents: Vec<(String, bool)> = Vec::new();
    let mut kept: Vec<&str> = Vec::new();
    for line in text.split('\n') {
        if let Some((end, tabs)) = documents.first() {
            let candidate = if *tabs {
                line.trim_start_matches('\t')
            } else {
                line
            };
            if candidate == end {
                documents.remove(0);
            }
            kept.push(line);
            continue;
        }
        match comment_start(line, &mut open, &mut documents) {
            Some(at) if line[..at].trim().is_empty() => {}
            Some(at) => kept.push(line[..at].trim_end()),
            None => kept.push(line),
        }
    }
    if open.is_empty() && documents.is_empty() {
        kept.join("\n")
    } else {
        text.to_owned()
    }
}

/// Reads one line, updating what is still open at its end. Returns where its
/// comment starts.
fn comment_start(
    line: &str,
    open: &mut Vec<Inside>,
    documents: &mut Vec<(String, bool)>,
) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let inside = open.last().copied();
        let byte = bytes[index];
        if inside == Some(Inside::Single) {
            if byte == b'\'' {
                open.pop();
            }
            index += 1;
            continue;
        }
        match byte {
            b'\\' => index += 1,
            b'"' if inside == Some(Inside::Double) => {
                open.pop();
            }
            b'"' => open.push(Inside::Double),
            b'$' if bytes.get(index + 1) == Some(&b'(') => {
                open.push(Inside::Parenthesis);
                index += 1;
            }
            _ if inside == Some(Inside::Double) => {}
            b'\'' => open.push(Inside::Single),
            b'(' => open.push(Inside::Parenthesis),
            b')' if inside == Some(Inside::Parenthesis) => {
                open.pop();
            }
            b'#' if index == 0 || b" \t;&|()".contains(&bytes[index - 1]) => return Some(index),
            b'<' if bytes[index..].starts_with(b"<<<") => index += 2,
            b'<' if bytes[index..].starts_with(b"<<") => {
                let rest = &line[index + 2..];
                let tabs = rest.starts_with('-');
                let word: String = rest
                    .trim_start_matches('-')
                    .trim_start()
                    .chars()
                    .take_while(|c| !c.is_whitespace() && !";&|)<>".contains(*c))
                    .filter(|c| !matches!(c, '\'' | '"' | '\\'))
                    .collect();
                // `$((1 << 4))` shifts a number and opens nothing.
                if word.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
                    documents.push((word, tabs));
                }
                index += 1;
            }
            _ => {}
        }
        index += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_leave_and_the_commands_stay() {
        let text = "# a note\nask() {  # ask <policy>: one question\n  curl -s \"$1\"; }\nsleep 2 # wait\nask x";
        assert_eq!(
            without_comments(text),
            "ask() {\n  curl -s \"$1\"; }\nsleep 2\nask x"
        );
    }

    #[test]
    fn a_hash_that_is_code_stays() {
        for text in [
            "echo \"# title\" '# x' ${name#pod/} $# a#b \\# c",
            "awk '/x/ {\n  # sums the column\n  n += $2 }' log",
            "echo \"$(grep '# (' notes | wc -l) # lines\"",
            "cat > run.sh <<'END'\n#!/bin/sh\n# starts\nEND\nsh run.sh",
            "cat <<-END\n\t# kept\n\tEND\ngrep x <<< \"# y\"",
            "echo $((1 << 4))\necho 2",
        ] {
            assert_eq!(without_comments(text), text);
        }
    }

    #[test]
    fn an_apostrophe_in_a_comment_opens_nothing() {
        assert_eq!(
            without_comments("run # the reader's shell\necho 'a # b' # c"),
            "run\necho 'a # b'"
        );
        assert_eq!(
            without_comments("cat <<END # note\n# kept\nEND\ntrue # gone"),
            "cat <<END\n# kept\nEND\ntrue"
        );
    }

    #[test]
    fn a_transcript_gives_only_its_commands() {
        assert_eq!(
            commands(
                "$ kubectl get pods # all\nNAME  READY\nweb   1/1\n$ curl -s \\\n  http://web\nhello"
            ),
            "kubectl get pods\ncurl -s \\\n  http://web"
        );
        assert_eq!(
            commands("$ cat <<END\n$1 is text\nEND\n$1 is text\n$ true"),
            "cat <<END\n$1 is text\nEND\ntrue"
        );
        assert_eq!(commands("make # all"), "make");
    }

    #[test]
    fn only_terminal_languages_change() {
        assert!(["bash", "sh", "console"].into_iter().all(is_terminal));
        assert!(!["yaml", "python", "c", "text"].into_iter().any(is_terminal));
    }

    #[test]
    fn unfinished_text_is_copied_as_it_is() {
        assert_eq!(
            without_comments("echo 'a # b\ntrue # c"),
            "echo 'a # b\ntrue # c"
        );
    }
}
