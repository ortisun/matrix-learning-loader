//! Lesson markup: paragraphs, `##`/`###` headings, lists, callouts, tables,
//! figures, fenced code and step flows, with inline emphasis, code and HTTPS
//! links. Everything else is text. See docs/content-authoring.
//!
//! Code fences may name a file (` ```yaml policy.yaml `); consecutive named
//! fences become one block with a tab per file. A trailing `# (n)` comment
//! marks a line, and an ordered list right after the block explains the
//! markers. See `lesson_code`.
//!
//! The learner page lifts two blocks into the lesson header: the opening
//! paragraph before the first `##` section (the lead) and the first
//! `> [!OBJECTIVES]` list.

use crate::lesson_code::{self, CodeFile};
use leptos::prelude::*;
use std::cell::Cell;

#[derive(Debug, PartialEq)]
pub(crate) enum Inline {
    Text(String),
    /// Bold text; it may hold code, emphasis and links.
    Strong(Vec<Inline>),
    /// Italic text; it may hold code, bold and links.
    Emphasis(Vec<Inline>),
    Code(String),
    /// A link whose label may hold code and emphasis, but no other link.
    Link {
        label: Vec<Inline>,
        href: String,
    },
}

#[derive(Debug, PartialEq)]
pub(crate) enum Block {
    Heading {
        level: u8,
        id: String,
        text: String,
    },
    Paragraph(Vec<Inline>),
    /// Lines that start with `>` and name no callout: somebody else's words.
    Quote(Vec<Block>),
    List {
        ordered: bool,
        /// The number of an ordered list's first item, so numbered statements
        /// split by paragraphs ("1.", then "2.") keep their numbers.
        start: usize,
        items: Vec<Vec<Inline>>,
    },
    Callout {
        kind: CalloutKind,
        title: Option<String>,
        body: Vec<Block>,
    },
    Table {
        head: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    Figure {
        alt: String,
        asset: String,
        caption: Option<String>,
        /// Position among the lesson's top-level figures, from 1.
        number: Option<usize>,
    },
    Code(CodeFile),
    /// Consecutive named code blocks, shown as tabs.
    CodeGroup(Vec<CodeFile>),
    /// The ordered list that explains a code block's markers.
    CodeNotes(Vec<Vec<Inline>>),
    Flow {
        caption: Option<String>,
        steps: Vec<(String, String)>,
    },
    /// An interactive simulation (ADR 0014).
    Simulation(crate::lesson_simulation::Simulation),
    /// A chart drawn from a small table (`learning_domain::chart`).
    Chart(learning_domain::chart::Chart),
    /// Typeset mathematics, as MathML (`lesson_formula`).
    Formula(String),
    /// A table, formula, chart or simulation with the caption line that follows it.
    Captioned {
        caption: String,
        block: Box<Block>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CalloutKind {
    Note,
    Tip,
    Warning,
    Exam,
    Career,
    DeepDive,
    Objectives,
    /// A question to answer before reading on; its body stays closed.
    Pause,
}

impl CalloutKind {
    fn parse(marker: &str) -> Option<Self> {
        Some(match marker {
            "NOTE" => Self::Note,
            "TIP" => Self::Tip,
            "WARNING" => Self::Warning,
            "EXAM" => Self::Exam,
            "CAREER" => Self::Career,
            "DEEP-DIVE" => Self::DeepDive,
            "OBJECTIVES" => Self::Objectives,
            "PAUSE" => Self::Pause,
            _ => return None,
        })
    }

    fn class(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Tip => "tip",
            Self::Warning => "warning",
            Self::Exam => "exam",
            Self::Career => "career",
            Self::DeepDive => "deep-dive",
            Self::Objectives => "objectives",
            Self::Pause => "pause",
        }
    }

    fn label(self, locale: crate::Locale) -> &'static str {
        match self {
            Self::Note => locale.text("Note", "Nota"),
            Self::Tip => locale.text("Tip", "Dica"),
            Self::Warning => locale.text("Watch out", "Atenção"),
            Self::Exam => locale.text("Exam tip", "Dica de exame"),
            Self::Career => locale.text("On the job", "Na carreira"),
            Self::DeepDive => locale.text("Deep dive", "Aprofundamento"),
            Self::Objectives => objectives_label(locale),
            Self::Pause => locale.text("Pause and think", "Pare e pense"),
        }
    }
}

pub(crate) fn objectives_label(locale: crate::Locale) -> &'static str {
    locale.text(
        "By the end you will be able to",
        "Ao final você será capaz de",
    )
}

pub(crate) struct Document {
    pub blocks: Vec<Block>,
    pub toc: Vec<(String, String)>,
    pub words: usize,
}

/// The parts of a lesson body that the learner page shows in its header.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Front {
    pub lead: Option<Vec<Inline>>,
    pub objectives: Vec<Vec<Inline>>,
}

impl Document {
    /// Remove the lead and the first objectives list from the body. The lead
    /// is the opening paragraph when a `##` section follows it, so a short
    /// lesson without sections keeps its only paragraph in the body.
    pub(crate) fn take_front(&mut self) -> Front {
        let mut front = Front::default();
        let has_section = self
            .blocks
            .iter()
            .any(|block| matches!(block, Block::Heading { level: 2, .. }));
        if has_section
            && matches!(self.blocks.first(), Some(Block::Paragraph(_)))
            && let Block::Paragraph(parts) = self.blocks.remove(0)
        {
            front.lead = Some(parts);
        }
        let found = self.blocks.iter().position(|block| {
            matches!(block, Block::Callout { kind: CalloutKind::Objectives, body, .. }
                if body.iter().any(|inner| matches!(inner, Block::List { .. })))
        });
        if let Some(position) = found
            && let Block::Callout { body, .. } = self.blocks.remove(position)
        {
            for block in body {
                if let Block::List { items, .. } = block {
                    front.objectives.extend(items);
                }
            }
        }
        front
    }
}

pub(crate) fn parse(body: &str) -> Document {
    let mut slugs = Vec::new();
    let mut blocks = blocks(&body.lines().collect::<Vec<_>>(), &mut slugs, true, figure);
    let mut figures = 0;
    for block in &mut blocks {
        if let Block::Figure { number, .. } = block {
            figures += 1;
            *number = Some(figures);
        }
    }
    let toc = blocks
        .iter()
        .filter_map(|block| match block {
            Block::Heading { level: 2, id, text } => Some((id.clone(), plain_text(&inline(text)))),
            _ => None,
        })
        .collect();
    Document {
        blocks,
        toc,
        words: body.split_whitespace().count(),
    }
}

/// The words of inline markup without the markup, for places that show
/// plain text such as the table of contents.
pub(crate) fn plain_text(parts: &[Inline]) -> String {
    parts
        .iter()
        .map(|part| match part {
            Inline::Text(text) | Inline::Code(text) => text.clone(),
            Inline::Strong(parts) | Inline::Emphasis(parts) => plain_text(parts),
            Inline::Link { label, .. } => plain_text(label),
        })
        .collect()
}

/// A lesson's lead and learning objectives as plain text, and its reading
/// minutes: what the guided session shows as the lesson's concept card.
pub fn digest(body: &str) -> (Option<String>, Vec<String>, usize) {
    let mut document = parse(body);
    let words = document.words;
    let front = document.take_front();
    (
        front.lead.map(|lead| plain_text(&lead)),
        front
            .objectives
            .iter()
            .map(|item| plain_text(item))
            .collect(),
        reading_minutes(words),
    )
}

/// Reading time at 220 words per minute, at least one minute.
pub fn reading_minutes(words: usize) -> usize {
    words.div_ceil(220).max(1)
}

fn slug(text: &str, used: &mut Vec<String>) -> String {
    let mut base = String::new();
    for character in text.chars().flat_map(char::to_lowercase) {
        if character.is_ascii_alphanumeric() {
            base.push(character);
        } else if !base.ends_with('-') && !base.is_empty() {
            base.push('-');
        }
    }
    let base = base
        .trim_end_matches('-')
        .chars()
        .take(60)
        .collect::<String>();
    let base = if base.is_empty() {
        "section".to_owned()
    } else {
        base
    };
    let mut candidate = base.clone();
    let mut suffix = 2;
    while used.contains(&candidate) {
        candidate = format!("{base}-{suffix}");
        suffix += 1;
    }
    used.push(candidate.clone());
    candidate
}

/// Opening fence with an optional language and file name: ` ```yaml a.yaml `.
#[allow(clippy::type_complexity)]
fn opening_fence(line: &str) -> Option<(Option<String>, Option<String>)> {
    let info = line.strip_prefix("```")?;
    let mut words = info.split_whitespace();
    let language = words.next();
    let file = words.next();
    let valid_language = language.is_none_or(|language| {
        language
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
    });
    let valid_file = file.is_none_or(|file| {
        file.len() <= 80
            && file
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._-/".contains(&byte))
    });
    (valid_language && valid_file && words.next().is_none() && !info.starts_with(' '))
        .then(|| (language.map(str::to_owned), file.map(str::to_owned)))
}

/// The caption line written right after a code block, table, chart or
/// simulation: `: The floor held, so the shop still answers.`
fn caption_line<'a>(lines: &[&'a str], index: &mut usize) -> Option<&'a str> {
    let caption = lines.get(*index)?.trim_end().strip_prefix(": ")?.trim();
    if caption.is_empty() {
        return None;
    }
    *index += 1;
    Some(caption)
}

fn marked(block: &Block) -> bool {
    match block {
        Block::Code(file) => lesson_code::has_markers(&file.text),
        Block::CodeGroup(files) => files
            .iter()
            .any(|file| lesson_code::has_markers(&file.text)),
        _ => false,
    }
}

/// Group consecutive named code blocks and attach marker explanations.
fn arrange(blocks: Vec<Block>) -> Vec<Block> {
    let mut output: Vec<Block> = Vec::new();
    for block in blocks {
        let block = match (output.last_mut(), block) {
            (Some(Block::CodeGroup(files)), Block::Code(file)) if file.file.is_some() => {
                files.push(file);
                continue;
            }
            (Some(last @ Block::Code(CodeFile { file: Some(_), .. })), Block::Code(file))
                if file.file.is_some() =>
            {
                if let Block::Code(first) = std::mem::replace(last, Block::CodeGroup(Vec::new())) {
                    *last = Block::CodeGroup(vec![first, file]);
                }
                continue;
            }
            (
                Some(last),
                Block::List {
                    ordered: true,
                    items,
                    ..
                },
            ) if marked(last) => Block::CodeNotes(items),
            (_, block) => block,
        };
        output.push(block);
    }
    output
}

fn list_item(line: &str) -> Option<(bool, &str)> {
    if let Some(rest) = line.strip_prefix("- ") {
        return Some((false, rest));
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    (digits > 0 && digits <= 3)
        .then(|| line[digits..].strip_prefix(". "))
        .flatten()
        .map(|rest| (true, rest))
}

/// Splits a table row into cells. As in GitHub-flavoured Markdown, `\|`
/// is a literal pipe inside a cell (also inside a code span), so commands
/// such as `ps aux \| grep kubelet` can appear in a table.
fn table_cells(line: &str) -> Option<Vec<String>> {
    let inner = line.trim().strip_prefix('|')?.strip_suffix('|')?;
    // A trailing `\|` escapes the closing pipe, so the row has no end.
    if inner.ends_with('\\') {
        return None;
    }
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut characters = inner.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\\' if characters.peek() == Some(&'|') => {
                cell.push('|');
                characters.next();
            }
            '|' => cells.push(std::mem::take(&mut cell).trim().to_owned()),
            _ => cell.push(character),
        }
    }
    cells.push(cell.trim().to_owned());
    Some(cells)
}

fn separator(line: &str) -> bool {
    table_cells(line).is_some_and(|cells| {
        !cells.is_empty()
            && cells
                .iter()
                .all(|cell| !cell.is_empty() && cell.chars().all(|c| matches!(c, '-' | ':')))
    })
}

fn figure(line: &str) -> Option<Block> {
    figure_named(line, learning_domain::authoring::valid_figure_name)
}

fn figure_named(line: &str, valid_name: fn(&str) -> bool) -> Option<Block> {
    let rest = line.strip_prefix("![")?;
    let (alt, rest) = rest.split_once("](asset:")?;
    let inner = rest.strip_suffix(')')?;
    let (asset, caption) = match inner.split_once(" \"") {
        Some((asset, caption)) => (asset, Some(caption.strip_suffix('"')?.to_owned())),
        None => (inner, None),
    };
    let valid = valid_name(asset);
    (valid && !alt.trim().is_empty()).then(|| Block::Figure {
        alt: alt.trim().to_owned(),
        asset: asset.to_owned(),
        caption: caption.filter(|caption| !caption.trim().is_empty()),
        number: None,
    })
}

/// A figure line of a question stem: an SVG, or a PNG cut from an exam paper.
fn question_figure(line: &str) -> Option<Block> {
    figure_named(line, learning_domain::authoring::valid_question_figure_name)
}

fn flow(text: &str) -> Option<Block> {
    let first = text.lines().next()?.trim();
    if first.is_empty() {
        return None;
    }
    // A flow without a title starts at its first step.
    let caption = (!first.contains('|')).then(|| first.to_owned());
    let steps = text
        .lines()
        .skip(usize::from(caption.is_some()))
        .map(|line| {
            let (title, detail) = line.split_once('|')?;
            let (title, detail) = (title.trim(), detail.trim());
            (!title.is_empty() && !detail.is_empty()).then(|| (title.to_owned(), detail.to_owned()))
        })
        .collect::<Option<Vec<_>>>()?;
    (2..=8)
        .contains(&steps.len())
        .then_some(Block::Flow { caption, steps })
}

/// Older lessons use a short standalone line as a section title.
fn legacy_heading(paragraph: &[&str]) -> bool {
    let [line] = paragraph else { return false };
    let line = line.trim();
    let count = line.chars().count();
    (3..=72).contains(&count)
        && !line.ends_with(['.', ':', ';', ',', '?', '!'])
        && line.chars().next().is_some_and(char::is_uppercase)
        && !line.contains("  ")
}

/// `figure_of` reads a figure line: lessons accept SVG, question stems PNG too.
fn blocks(
    lines: &[&str],
    slugs: &mut Vec<String>,
    top_level: bool,
    figure_of: fn(&str) -> Option<Block>,
) -> Vec<Block> {
    let mut output = Vec::new();
    let mut paragraph: Vec<&str> = Vec::new();
    let mut index = 0;
    let flush = |paragraph: &mut Vec<&str>, output: &mut Vec<Block>, slugs: &mut Vec<String>| {
        if paragraph.is_empty() {
            return;
        }
        if top_level && legacy_heading(paragraph) {
            let text = paragraph[0].trim().to_owned();
            output.push(Block::Heading {
                level: 2,
                id: slug(&text, slugs),
                text,
            });
        } else {
            output.push(Block::Paragraph(inline(&paragraph.join("\n"))));
        }
        paragraph.clear();
    };
    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim_end();
        if let Some((language, file)) = opening_fence(trimmed) {
            flush(&mut paragraph, &mut output, slugs);
            let start = index + 1;
            let mut end = start;
            while end < lines.len() && lines[end].trim_end() != "```" {
                end += 1;
            }
            let text = lines[start..end.min(lines.len())].join("\n");
            index = end + 1;
            let special = match language.as_deref() {
                Some("flow") => flow(&text),
                Some("formula") => crate::lesson_formula::mathml(&text).map(Block::Formula),
                Some("chart") => learning_domain::chart::parse(&text).ok().map(Block::Chart),
                Some("simulation") => {
                    crate::lesson_simulation::parse_simulation(&text).map(Block::Simulation)
                }
                _ => None,
            };
            let caption = caption_line(lines, &mut index).map(str::to_owned);
            output.push(match (special, caption) {
                (Some(block), Some(caption)) => Block::Captioned {
                    caption,
                    block: Box::new(block),
                },
                (Some(block), None) => block,
                (None, caption) => Block::Code(CodeFile {
                    language: language.filter(|language| language != "flow"),
                    file,
                    text,
                    caption,
                }),
            });
            continue;
        }
        if trimmed.is_empty() {
            flush(&mut paragraph, &mut output, slugs);
            index += 1;
            continue;
        }
        if paragraph.is_empty() {
            if let Some(text) = trimmed
                .strip_prefix("## ")
                .or_else(|| trimmed.strip_prefix("### "))
            {
                let level = if trimmed.starts_with("## ") { 2 } else { 3 };
                let text = text.trim().to_owned();
                output.push(Block::Heading {
                    level,
                    id: slug(&text, slugs),
                    text,
                });
                index += 1;
                continue;
            }
            if let Some(block) = figure_of(trimmed) {
                output.push(block);
                index += 1;
                continue;
            }
            if let Some(marker) = trimmed.strip_prefix("> [!")
                && let Some((kind, title)) = marker.split_once(']').and_then(|(kind, title)| {
                    CalloutKind::parse(kind).map(|kind| (kind, title.trim()))
                })
            {
                index += 1;
                let body = quoted(lines, &mut index);
                output.push(Block::Callout {
                    kind,
                    title: (!title.is_empty()).then(|| title.to_owned()),
                    body: blocks(&body, slugs, false, figure_of),
                });
                continue;
            }
            if trimmed.starts_with("> ") {
                let body = quoted(lines, &mut index);
                output.push(Block::Quote(blocks(&body, slugs, false, figure_of)));
                continue;
            }
            if let Some(head) = table_cells(trimmed)
                && lines.get(index + 1).is_some_and(|next| separator(next))
            {
                let mut rows = Vec::new();
                index += 2;
                while let Some(cells) = lines.get(index).and_then(|line| table_cells(line)) {
                    rows.push(cells.iter().map(|cell| inline(cell)).collect());
                    index += 1;
                }
                let table = Block::Table {
                    head: head.iter().map(|cell| inline(cell)).collect(),
                    rows,
                };
                output.push(match caption_line(lines, &mut index) {
                    Some(caption) => Block::Captioned {
                        caption: caption.to_owned(),
                        block: Box::new(table),
                    },
                    None => table,
                });
                continue;
            }
            if let Some((ordered, _)) = list_item(trimmed) {
                let start = trimmed
                    .split_once(". ")
                    .and_then(|(number, _)| number.parse().ok())
                    .filter(|_| ordered)
                    .unwrap_or(1);
                let mut items = Vec::new();
                while let Some((kind, text)) =
                    lines.get(index).and_then(|line| list_item(line.trim_end()))
                {
                    if kind != ordered {
                        break;
                    }
                    items.push(inline(text));
                    index += 1;
                }
                output.push(Block::List {
                    ordered,
                    start,
                    items,
                });
                continue;
            }
        }
        paragraph.push(line);
        index += 1;
    }
    flush(&mut paragraph, &mut output, slugs);
    arrange(output)
}

/// The lines from `index` on that start with `>`, without that mark.
fn quoted<'a>(lines: &[&'a str], index: &mut usize) -> Vec<&'a str> {
    let mut body = Vec::new();
    while let Some(rest) = lines
        .get(*index)
        .and_then(|line| line.trim_end().strip_prefix('>'))
    {
        body.push(rest.strip_prefix(' ').unwrap_or(rest));
        *index += 1;
    }
    body
}

/// One inline token at the start of `rest`, with the text that follows it.
fn inline_token<'a>(
    rest: &'a str,
    character: char,
    after: &'a str,
    links: bool,
) -> Option<(Inline, &'a str)> {
    match character {
        '`' => {
            let (code, tail) = after.split_once('`').filter(|(code, _)| !code.is_empty())?;
            Some((Inline::Code(code.to_owned()), tail))
        }
        '*' if rest.starts_with("**") => {
            let (strong, tail) = rest[2..]
                .split_once("**")
                .filter(|(s, _)| !s.trim().is_empty())?;
            Some((Inline::Strong(parse_inline(strong, links)), tail))
        }
        '*' if after.chars().next().is_some_and(|c| !c.is_whitespace()) => {
            let (emphasis, tail) = after.split_once('*').filter(|(e, _)| !e.ends_with(' '))?;
            Some((Inline::Emphasis(parse_inline(emphasis, links)), tail))
        }
        '[' if links => {
            let (label, tail) = after.split_once("](")?;
            let (href, tail) = tail.split_once(')')?;
            (!label.is_empty()
                && !label.contains(']')
                && href.starts_with("https://")
                && !href.contains(char::is_whitespace))
            .then(|| {
                (
                    Inline::Link {
                        label: parse_inline(label, false),
                        href: href.to_owned(),
                    },
                    tail,
                )
            })
        }
        _ => None,
    }
}

pub(crate) fn inline(text: &str) -> Vec<Inline> {
    parse_inline(text, true)
}

/// Inline markup; `links` is false inside a link label, where a nested link
/// would be invalid HTML.
fn parse_inline(text: &str, links: bool) -> Vec<Inline> {
    let mut output = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    let push_plain = |plain: &mut String, output: &mut Vec<Inline>| {
        if !plain.is_empty() {
            output.push(Inline::Text(std::mem::take(plain)));
        }
    };
    while let Some(character) = rest.chars().next() {
        let after = &rest[character.len_utf8()..];
        if let Some((part, tail)) = inline_token(rest, character, after, links) {
            push_plain(&mut plain, &mut output);
            output.push(part);
            rest = tail;
            continue;
        }
        plain.push(character);
        rest = after;
    }
    push_plain(&mut plain, &mut output);
    output
}

/// Text written with inline markup (code, bold, italic, links), as question
/// stems, options, feedback and flashcards are.
pub(crate) fn rich_text(text: &str) -> AnyView {
    render_inline(inline(text))
}

pub(crate) fn render_inline(parts: Vec<Inline>) -> AnyView {
    parts
        .into_iter()
        .map(|part| match part {
            Inline::Text(text) => text.into_any(),
            Inline::Strong(parts) => view! { <strong>{render_inline(parts)}</strong> }.into_any(),
            Inline::Emphasis(parts) => view! { <em>{render_inline(parts)}</em> }.into_any(),
            Inline::Code(text) => view! { <code>{text}</code> }.into_any(),
            Inline::Link { label, href } => view! {
                <a class="external" href=href target="_blank" rel="noopener noreferrer">{render_inline(label)}</a>
            }
            .into_any(),
        })
        .collect_view()
        .into_any()
}

/// Whether a question stem is a short document rather than one line of
/// inline text. Exam questions transcribed from public papers keep their
/// paragraphs, numbered statements, tables and figures.
pub(crate) fn stem_has_blocks(stem: &str) -> bool {
    stem.contains('\n')
}

/// A question stem as blocks: paragraphs, lists, tables, code and figures
/// served from `/question-assets`. A one-line stem renders as one paragraph.
pub(crate) fn stem_blocks(stem: &str, locale: crate::Locale) -> AnyView {
    let mut slugs = Vec::new();
    let parsed = blocks(
        &stem.lines().collect::<Vec<_>>(),
        &mut slugs,
        false,
        question_figure,
    );
    let render = Render::new(locale, "/question-assets", "");
    view! { <div class="question-stem">{render_blocks(parsed, &render)}</div> }.into_any()
}

/// The part of a stem shown before a single-choice `<fieldset>`: nothing for
/// an inline stem, which is the legend itself, or the stem's blocks, since a
/// legend holds only phrasing content.
pub(crate) fn stem_before(stem: &str, locale: crate::Locale) -> Option<AnyView> {
    stem_has_blocks(stem).then(|| stem_blocks(stem, locale))
}

/// The legend of a single-choice `<fieldset>`: the inline stem, or, when the
/// stem is shown before the fieldset, a label for its answer options.
pub(crate) fn stem_legend(stem: &str, locale: crate::Locale) -> AnyView {
    if stem_has_blocks(stem) {
        locale.text("Answer options", "Alternativas").into_any()
    } else {
        rich_text(stem)
    }
}

/// What rendering needs besides the blocks.
pub(crate) struct Render<'a> {
    pub locale: crate::Locale,
    /// URL prefix for figure files.
    pub assets: &'a str,
    /// Prefix for figure numbers, such as `3.4.` for lesson 3.4.
    pub figures: &'a str,
    groups: Cell<usize>,
}

impl<'a> Render<'a> {
    pub(crate) fn new(locale: crate::Locale, assets: &'a str, figures: &'a str) -> Self {
        Self {
            locale,
            assets,
            figures,
            groups: Cell::new(0),
        }
    }
}

fn render_block(block: Block, render: &Render) -> AnyView {
    let locale = render.locale;
    match block {
        Block::Heading { level: 2, id, text } => {
            view! { <h2 id=id>{render_inline(inline(&text))}</h2> }.into_any()
        }
        Block::Heading { id, text, .. } => {
            view! { <h3 id=id>{render_inline(inline(&text))}</h3> }.into_any()
        }
        Block::Paragraph(parts) => view! { <p>{render_inline(parts)}</p> }.into_any(),
        Block::Quote(body) => view! {
            <blockquote class="lesson-quote">
                {body.into_iter().map(|block| render_block(block, render)).collect_view()}
            </blockquote>
        }
        .into_any(),
        Block::List {
            ordered: true,
            start,
            items,
        } => view! {
            <ol start=(start != 1).then(|| start.to_string())>{items.into_iter().map(|item| view! { <li>{render_inline(item)}</li> }).collect_view()}</ol>
        }
        .into_any(),
        Block::List { items, .. } => view! {
            <ul>{items.into_iter().map(|item| view! { <li>{render_inline(item)}</li> }).collect_view()}</ul>
        }
        .into_any(),
        Block::CodeNotes(items) => view! {
            <ol class="code-notes" aria-label=locale.text("Markers", "Marcadores")>
                {items.into_iter().map(|item| view! { <li><span>{render_inline(item)}</span></li> }).collect_view()}
            </ol>
        }
        .into_any(),
        Block::Callout {
            kind: CalloutKind::Pause,
            title,
            body,
        } => view! {
            <aside class="lesson-callout pause">
                <p class="lesson-callout-label">
                    <span>{CalloutKind::Pause.label(locale)}</span>
                    {title.map(|title| view! { <strong>{render_inline(inline(&title))}</strong> })}
                </p>
                <details>
                    <summary>{locale.text("Show the answer", "Ver a resposta")}</summary>
                    {body.into_iter().map(|block| render_block(block, render)).collect_view()}
                </details>
            </aside>
        }
        .into_any(),
        Block::Callout { kind, title, body } => view! {
            <aside class=format!("lesson-callout {}", kind.class())>
                <p class="lesson-callout-label">
                    <span>{kind.label(locale)}</span>
                    {title.map(|title| view! { <strong>{render_inline(inline(&title))}</strong> })}
                </p>
                {body.into_iter().map(|block| render_block(block, render)).collect_view()}
            </aside>
        }
        .into_any(),
        Block::Table { head, rows } => view! {
            <div class="lesson-table" tabindex="0">
                <table>
                    <thead><tr>{head.into_iter().map(|cell| view! { <th scope="col">{render_inline(cell)}</th> }).collect_view()}</tr></thead>
                    <tbody>{rows.into_iter().map(|row| view! {
                        <tr>{row.into_iter().map(|cell| view! { <td>{render_inline(cell)}</td> }).collect_view()}</tr>
                    }).collect_view()}</tbody>
                </table>
            </div>
        }
        .into_any(),
        Block::Figure { alt, asset, caption, number } => {
            let label = number.map(|number| {
                format!("{} {}{number}", locale.text("Figure", "Figura"), render.figures)
            });
            let labelled = label.is_some();
            let caption = (label.is_some() || caption.is_some()).then(|| {
                view! {
                    <figcaption>
                        {label.map(|label| view! { <strong>{label}</strong> })}
                        {caption.map(|caption| view! { {labelled.then_some(" · ")}{rich_text(&caption)} })}
                    </figcaption>
                }
            });
            view! {
                <figure class="lesson-figure">
                    <img src=format!("{}/{asset}", render.assets) alt=alt decoding="async"/>
                    {caption}
                </figure>
            }
            .into_any()
        }
        Block::Code(file) => lesson_code::render_code(file, locale),
        Block::Captioned { caption, block } => view! {
            <figure class="lesson-captioned">
                {render_block(*block, render)}
                <figcaption class="lesson-caption">{render_inline(inline(&caption))}</figcaption>
            </figure>
        }
        .into_any(),
        Block::CodeGroup(files) => {
            let key = render.groups.get() + 1;
            render.groups.set(key);
            lesson_code::render_group(files, locale, key)
        }
        Block::Simulation(crate::lesson_simulation::Simulation::Rolling(update)) => {
            simulation_figure(locale, update)
        }
        Block::Formula(math) => {
            view! { <div class="lesson-formula" tabindex="0" inner_html=math></div> }.into_any()
        }
        Block::Chart(chart) => crate::lesson_chart::figure(locale, chart),
        Block::Simulation(crate::lesson_simulation::Simulation::Network(network)) => {
            network_figure(locale, network)
        }
        Block::Flow { caption, steps } => view! {
            <figure class="lesson-flow">
                {caption.map(|caption| view! { <figcaption>{rich_text(&caption)}</figcaption> })}
                <ol class="lesson-flow-steps">
                    {steps.into_iter().map(|(title, detail)| view! {
                        <li><strong>{rich_text(&title)}</strong><span>{rich_text(&detail)}</span></li>
                    }).collect_view()}
                </ol>
            </figure>
        }
        .into_any(),
    }
}

fn simulation_figure(
    locale: crate::Locale,
    update: learning_domain::simulation::RollingUpdate,
) -> AnyView {
    let steps = crate::lesson_simulation::steps_html(locale, &update);
    let number = |label: &'static str, name: &'static str, value: u32, min: u32| {
        view! {
            <label>{label}<input type="number" name=name min=min max="10" value=value.to_string() required/></label>
        }
    };
    view! {
        <figure class="lesson-simulation" data-simulation="rolling-update"
            data-replicas=update.replicas.to_string() data-max-surge=update.max_surge.to_string()
            data-max-unavailable=update.max_unavailable.to_string()
            data-readiness-fails=update.readiness_fails.to_string()>
            <figcaption>{locale.text("Simulation · Deployment rolling update", "Simulação · rolling update de um Deployment")}</figcaption>
            <form class="sim-controls" hidden>
                {number(locale.text("Replicas", "Réplicas"), "replicas", update.replicas, 1)}
                {number("maxSurge", "max-surge", update.max_surge, 0)}
                {number("maxUnavailable", "max-unavailable", update.max_unavailable, 0)}
                <label class="sim-check"><input type="checkbox" name="readiness-fails" checked=update.readiness_fails/>
                    {locale.text("Readiness probe fails", "Readiness probe falha")}</label>
                <div class="sim-nav">
                    <button type="button" data-sim="prev">{locale.text("Previous step", "Passo anterior")}</button>
                    <button type="button" class="primary" data-sim="next">{locale.text("Next step", "Próximo passo")}</button>
                    <span class="sim-position" role="status" aria-live="polite"></span>
                </div>
                <p class="sim-error" role="alert" hidden>{locale.text(
                    "maxSurge and maxUnavailable cannot both be 0, and neither can exceed the replicas.",
                    "maxSurge e maxUnavailable não podem ser ambos 0 nem passar do número de réplicas.")}</p>
            </form>
            <ol class="sim-steps" inner_html=steps></ol>
            <ul class="sim-legend" aria-label=locale.text("Pod states", "Estados dos Pods")>
                <li><span class="sim-pod run1"></span>{locale.text("Running v1", "Rodando v1")}</li>
                <li><span class="sim-pod run2"></span>{locale.text("Running v2", "Rodando v2")}</li>
                <li><span class="sim-pod creating"></span>{locale.text("Creating", "Criando")}</li>
                <li><span class="sim-pod notready"></span>{locale.text("Not ready", "Não pronto")}</li>
                <li><span class="sim-pod term"></span>{locale.text("Terminating", "Encerrando")}</li>
            </ul>
            <p class="sim-note">{locale.text(
                "Simplified model: new Pods become ready in one step and no Pod fails after starting. Nothing runs on a cluster.",
                "Modelo simplificado: Pods novos ficam prontos em um passo e nenhum falha depois de subir. Nada roda num cluster.")}</p>
        </figure>
    }
    .into_any()
}

fn network_figure(
    locale: crate::Locale,
    network: learning_domain::simulation::network_policy::Network,
) -> AnyView {
    let rows = crate::lesson_simulation::verdict_rows(locale, &network);
    let spec = crate::lesson_simulation::network_spec(&network);
    let caption = format!(
        "{} {}:{}",
        locale.text("Requests to", "Requisições para"),
        network.target,
        network.port
    );
    view! {
        <figure class="lesson-simulation" data-simulation="network-policy" data-spec=spec>
            <figcaption>{locale.text("Simulation · NetworkPolicy", "Simulação · NetworkPolicy")}</figcaption>
            <fieldset class="sim-policies">
                <legend>{locale.text("Policies applied", "Políticas aplicadas")}</legend>
                {network.policies.iter().enumerate().map(|(index, policy)| view! {
                    <label><input type="checkbox" name="policy" value=index.to_string() checked=policy.enabled disabled/>
                        <code>{policy.name.clone()}</code>
                        <small>{crate::lesson_simulation::describe_policy(locale, policy)}</small></label>
                }).collect_view()}
            </fieldset>
            <div class="lesson-table" tabindex="0">
                <table class="sim-verdicts">
                    <caption>{caption}</caption>
                    <thead><tr>
                        <th scope="col">{locale.text("Source", "Origem")}</th>
                        <th scope="col">{locale.text("Result", "Resultado")}</th>
                        <th scope="col">{locale.text("Why", "Por quê")}</th>
                    </tr></thead>
                    <tbody inner_html=rows></tbody>
                </table>
            </div>
            <p class="sim-note">{locale.text(
                "Ingress rules only. The model assumes a network plugin that enforces NetworkPolicy; nothing runs on a cluster.",
                "Só regras de entrada. O modelo supõe um plugin de rede que aplica NetworkPolicy; nada roda num cluster.")}</p>
        </figure>
    }
    .into_any()
}

/// Render parsed blocks.
pub(crate) fn render_blocks(blocks: Vec<Block>, render: &Render) -> AnyView {
    blocks
        .into_iter()
        .map(|block| render_block(block, render))
        .collect_view()
        .into_any()
}

/// Render a lesson body outside the learner page, such as an authoring or
/// review preview. Figures load from the given edition.
#[cfg_attr(not(feature = "ssr"), allow(dead_code))]
pub(super) fn render_lesson_text(
    body: &str,
    locale: crate::Locale,
    edition: &str,
) -> impl IntoView {
    let assets = format!("/lesson-assets/{edition}");
    render_blocks(parse(body).blocks, &Render::new(locale, &assets, ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rich_markup_into_blocks_and_table_of_contents() {
        let document = parse(
            "## Why DNS matters\n\nA **resolver** asks `8.8.8.8`; see [RFC 1034](https://www.rfc-editor.org/rfc/rfc1034).\n\n- one\n- two\n\n1. first\n2. second\n\n> [!TIP] Shortcut\n> Use `dig +trace`.\n\n| Record | Meaning |\n|---|---|\n| A | IPv4 |\n\n![Resolution path](asset:dns-path.svg \"How a query travels\")\n\n```bash\ndig example.com\n```\n\n### Caching\n\n## Why DNS matters",
        );
        assert_eq!(
            document.toc,
            vec![
                ("why-dns-matters".to_owned(), "Why DNS matters".to_owned()),
                ("why-dns-matters-2".to_owned(), "Why DNS matters".to_owned()),
            ]
        );
        assert!(
            matches!(&document.blocks[1], Block::Paragraph(parts) if parts.contains(&Inline::Strong(vec![Inline::Text("resolver".into())]))
            && parts.contains(&Inline::Link { label: vec![Inline::Text("RFC 1034".into())], href: "https://www.rfc-editor.org/rfc/rfc1034".into() }))
        );
        assert!(
            matches!(&document.blocks[2], Block::List { ordered: false, items, .. } if items.len() == 2)
        );
        assert!(
            matches!(&document.blocks[3], Block::List { ordered: true, items, .. } if items.len() == 2)
        );
        assert!(
            matches!(&document.blocks[4], Block::Callout { kind: CalloutKind::Tip, title: Some(title), .. } if title == "Shortcut")
        );
        assert!(matches!(&document.blocks[5], Block::Table { rows, .. } if rows.len() == 1));
        assert!(
            matches!(&document.blocks[6], Block::Figure { asset, caption: Some(_), .. } if asset == "dns-path.svg")
        );
        assert!(
            matches!(&document.blocks[7], Block::Code(CodeFile { language: Some(language), .. }) if language == "bash")
        );
        assert!(matches!(
            &document.blocks[8],
            Block::Heading { level: 3, .. }
        ));
    }

    #[test]
    fn escaped_pipes_stay_inside_their_table_cell() {
        let document =
            parse("| Command | Use |\n|---|---|\n| `ps aux \\| grep kubelet` | find the kubelet |");
        let Block::Table { head, rows } = &document.blocks[0] else {
            panic!("expected a table, got {:?}", document.blocks);
        };
        assert_eq!(head.len(), 2);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].len(), 2);
        assert_eq!(
            rows[0][0],
            vec![Inline::Code("ps aux | grep kubelet".into())]
        );
    }

    #[test]
    fn rejects_unsafe_links_and_assets_as_plain_text() {
        let parts = inline("[x](javascript:alert(1)) and [y](http://insecure.example)");
        assert!(parts.iter().all(|part| matches!(part, Inline::Text(_))));
        assert!(figure("![a](asset:../secret.svg)").is_none());
        assert!(figure("![a](asset:pic.png)").is_none());
        assert!(figure("![](asset:pic.svg)").is_none());
    }

    #[test]
    fn legacy_short_lines_become_headings_but_sentences_do_not() {
        let document = parse(
            "Learning goal and scope\n\nThis is a sentence.\n\nReason about directions before writing YAML\n\nShort line ending with colon:",
        );
        assert_eq!(document.toc.len(), 2);
        assert_eq!(document.blocks.len(), 4);
        assert!(matches!(&document.blocks[1], Block::Paragraph(_)));
        assert!(matches!(&document.blocks[3], Block::Paragraph(_)));
    }

    #[test]
    fn lead_and_objectives_move_to_the_header() {
        let mut document = parse(
            "Opening *idea*.\n\n> [!OBJECTIVES]\n> - Explain isolation\n> - Write a policy\n\n## First\n\nBody.",
        );
        let front = document.take_front();
        assert_eq!(
            front.lead,
            Some(vec![
                Inline::Text("Opening ".into()),
                Inline::Emphasis(vec![Inline::Text("idea".into())]),
                Inline::Text(".".into())
            ])
        );
        assert_eq!(front.objectives.len(), 2);
        assert!(matches!(
            &document.blocks[0],
            Block::Heading { level: 2, .. }
        ));
        assert_eq!(document.blocks.len(), 2);

        let mut short = parse("Synthetic paragraph.");
        assert_eq!(short.take_front(), Front::default());
        assert_eq!(short.blocks.len(), 1);
    }

    #[test]
    fn named_fences_group_into_tabs_and_markers_get_notes() {
        let document = parse(
            "```yaml allow.yaml\nkind: NetworkPolicy # (1)\n```\n\n```yaml deny.yaml\nkind: NetworkPolicy\n```\n\n1. The kind.\n\n```bash\nkubectl get pods\n```\n\n1. Not a note.\n\n```yaml one.yaml\na: b\n```\n\n![A](asset:a.svg)\n\n> [!TIP]\n> ![B](asset:b.svg)\n\n![C](asset:c.svg \"Third\")",
        );
        assert!(matches!(&document.blocks[0], Block::CodeGroup(files)
            if files.len() == 2 && files[1].file.as_deref() == Some("deny.yaml")));
        assert!(matches!(&document.blocks[1], Block::CodeNotes(items) if items.len() == 1));
        assert!(matches!(
            &document.blocks[2],
            Block::Code(CodeFile { file: None, .. })
        ));
        assert!(
            matches!(&document.blocks[3], Block::List { ordered: true, .. }),
            "no markers, no notes"
        );
        assert!(
            matches!(&document.blocks[4], Block::Code(CodeFile { file: Some(file), .. }) if file == "one.yaml")
        );
        assert!(matches!(
            &document.blocks[5],
            Block::Figure {
                number: Some(1),
                ..
            }
        ));
        assert!(matches!(&document.blocks[6], Block::Callout { body, .. }
            if matches!(&body[0], Block::Figure { number: None, .. })));
        assert!(matches!(
            &document.blocks[7],
            Block::Figure {
                number: Some(2),
                ..
            }
        ));
        assert_eq!(opening_fence("```yaml a b"), None);
        assert_eq!(opening_fence("```yaml ../x;rm"), None);
        assert_eq!(opening_fence("```"), Some((None, None)));
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn groups_render_tabs_and_figures_are_numbered_by_lesson() {
        let document = parse(
            "```yaml a.yaml\nx: 1\n```\n```yaml b.yaml\ny: 2\n```\n\n![Path](asset:p.svg \"How it flows\")",
        );
        let html = render_blocks(
            document.blocks,
            &Render::new(crate::Locale::Portuguese, "/assets", "3.4."),
        )
        .to_html();
        assert!(html.contains("role=\"tablist\" aria-label=\"Arquivos\""));
        assert!(html.contains("id=\"code-1-tab-1\" aria-controls=\"code-1-1\""));
        assert!(
            html.replace("<!>", "")
                .contains("<strong>Figura 3.4.1</strong> · How it flows")
        );
    }

    #[test]
    fn code_inside_bold_italic_and_link_labels_is_code() {
        assert_eq!(
            inline(
                "End scripts with **`exec` first.** Then [`kubectl expose`](https://k8s.io/x) or *`hostPath`*."
            ),
            vec![
                Inline::Text("End scripts with ".into()),
                Inline::Strong(vec![
                    Inline::Code("exec".into()),
                    Inline::Text(" first.".into())
                ]),
                Inline::Text(" Then ".into()),
                Inline::Link {
                    label: vec![Inline::Code("kubectl expose".into())],
                    href: "https://k8s.io/x".into()
                },
                Inline::Text(" or ".into()),
                Inline::Emphasis(vec![Inline::Code("hostPath".into())]),
                Inline::Text(".".into()),
            ]
        );
        assert_eq!(
            inline("**[a [b](https://x.y) c](https://k8s.io)**"),
            vec![Inline::Strong(inline(
                "[a [b](https://x.y) c](https://k8s.io)"
            ))],
            "the bold text parses like any other text"
        );
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn headings_and_callout_titles_render_inline_code() {
        let source = "Lead.\n\n## Use `exec` in scripts\n\n### User namespaces: `hostUsers: false`\n\n> [!WARNING] Decide before `kubeadm init`\n> Text.";
        let document = parse(source);
        assert_eq!(document.toc[0].1, "Use exec in scripts");
        let html = render_lesson_text(source, crate::Locale::English, "e1").to_html();
        assert!(html.contains(">Use <code>exec</code> in scripts<!></h2>"));
        assert!(html.contains("User namespaces: <code>hostUsers: false</code><!></h3>"));
        assert!(html.contains("<strong>Decide before <code>kubeadm init</code><!></strong>"));
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn figure_and_flow_captions_render_inline_code() {
        let html = super::render_lesson_text(
            "```flow\nAsk `kubectl`\nThe `API` | reads `etcd`\nEnd | done\n```\n\n![Alt](asset:a.svg \"Stop at `-k`.\")",
            crate::Locale::English,
            "e",
        )
        .to_html();
        for expected in [
            "Ask <code>kubectl</code></figcaption>",
            "<strong>The <code>API</code></strong>",
            "reads <code>etcd</code>",
            "Stop at <code>-k</code>.",
        ] {
            assert!(
                html.replace("<!>", "").contains(expected),
                "{expected}: {html}"
            );
        }
    }

    #[test]
    fn a_flow_without_a_title_keeps_its_first_step() {
        let html = super::render_lesson_text(
            "```flow\nAsk | who is it\nDecide | may it\n```",
            crate::Locale::English,
            "e",
        )
        .to_html();
        assert_eq!(html.matches("<li>").count(), 2, "{html}");
        assert!(!html.contains("figcaption"), "{html}");
    }

    #[test]
    fn a_marker_note_keeps_inline_code_in_one_line_of_text() {
        // The note is a two-column grid (number, text): its text must be one
        // grid item, or each code span lands in a cell of its own.
        let html = render_lesson_text(
            "```yaml crd.yaml\nscope: Namespaced # (1)\n```\n\n1. `Namespaced` or `Cluster`. A cluster-scoped type has one name space.",
            crate::Locale::English,
            "e1",
        )
        .to_html();
        assert!(html.contains(
            "<li><span><code>Namespaced</code> or <code>Cluster</code>. A cluster-scoped type"
        ));
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn chart_fences_draw_charts_and_invalid_ones_stay_code() {
        let html = render_lesson_text(
            "```chart\nbar\ntitle: Weights\nTroubleshooting, 30\nStorage, 10\n```\n\n```chart\ndonut\na, 1\n```",
            crate::Locale::English,
            "e1",
        )
        .to_html();
        assert_eq!(html.matches("class=\"lesson-chart\"").count(), 1);
        assert!(html.contains("<figcaption>Weights<"));
        assert!(
            html.contains("donut"),
            "an invalid chart shows as its source"
        );
    }

    #[test]
    fn simulation_fences_render_the_full_scenario() {
        let html = render_lesson_text(
            "```simulation\nrolling-update\nreplicas: 3\nmax-surge: 1\nmax-unavailable: 0\n```\n\n```simulation\nrolling-update\nmax-surge: 0\nmax-unavailable: 0\n```",
            crate::Locale::English,
            "edition",
        )
        .to_html();
        assert_eq!(
            html.matches("class=\"lesson-simulation\"").count(),
            1,
            "an invalid fence stays code"
        );
        assert!(html.contains("data-replicas=\"3\""));
        assert!(
            html.contains("<form hidden class=\"sim-controls\"")
                || html.contains("<form class=\"sim-controls\" hidden")
        );
        assert!(html.contains("Rollout complete"));
        assert!(html.contains("<pre tabindex=\"0\"><code>"));
    }

    #[test]
    fn package_lessons_parse_and_their_simulations_are_valid() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs");
        for vendor in std::fs::read_dir(&root).unwrap() {
            for program in std::fs::read_dir(vendor.unwrap().path()).unwrap() {
                let Ok(entries) = std::fs::read_dir(program.unwrap().path().join("lessons")) else {
                    continue;
                };
                for entry in entries {
                    let path = entry.unwrap().path();
                    let lesson: serde_json::Value =
                        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
                    let body = lesson["body"].as_str().unwrap();
                    let document = parse(body);
                    let fences = body.matches("```simulation").count();
                    let simulations = document
                        .blocks
                        .iter()
                        .filter(|block| match block {
                            Block::Captioned { block, .. } => {
                                matches!(**block, Block::Simulation(_))
                            }
                            block => matches!(block, Block::Simulation(_)),
                        })
                        .count();
                    assert_eq!(
                        simulations,
                        fences,
                        "{}: an invalid simulation fence",
                        path.display()
                    );
                }
            }
        }
    }

    #[test]
    fn quoted_lines_become_a_quotation() {
        let html = stem_blocks(
            "The rule says:\n\n> **Pulled.** Agents pull.\n\nThen text.",
            crate::Locale::Portuguese,
        )
        .to_html();
        assert!(html.contains("<blockquote"), "{html}");
        assert!(!html.contains("&gt;"), "{html}");
    }

    #[test]
    fn numbered_statements_split_by_paragraphs_keep_their_numbers() {
        let html = stem_blocks(
            "Analise:\n\n1. Primeira situação.\n\n2. Segunda situação.",
            crate::Locale::Portuguese,
        )
        .to_html();
        assert!(html.contains("<ol><li>Primeira"), "{html}");
        assert!(html.contains("<ol start=\"2\"><li>Segunda"), "{html}");
    }

    #[test]
    fn multi_line_stems_render_tables_statements_and_question_figures() {
        let stem = "Considere os saldos.\n\n| Conta | Saldo |\n|---|---|\n| Caixa | R$ 10,00 |\n\nI. O caixa é ativo.\n\n![Evolução do preço](asset:cfc-2025-1-q12.png \"Preço da ação\")\n\nEstá correto o que se afirma em";
        assert!(stem_has_blocks(stem));
        let html = stem_blocks(stem, crate::Locale::Portuguese).to_html();
        assert!(html.starts_with("<div class=\"question-stem\">"), "{html}");
        assert!(html.contains("<td>R$ 10,00"), "{html}");
        assert!(
            html.contains("<p>I. O caixa é ativo."),
            "a statement is not a heading: {html}"
        );
        assert!(
            html.replace("<!>", "")
                .contains(">Preço da ação</figcaption>"),
            "{html}"
        );
        assert!(
            html.contains("src=\"/question-assets/cfc-2025-1-q12.png\""),
            "{html}"
        );
        assert_eq!(
            stem_legend(stem, crate::Locale::Portuguese).to_html(),
            "Alternativas"
        );
        let inline = "Which **one** is exact?";
        assert!(!stem_has_blocks(inline));
        assert!(stem_before(inline, crate::Locale::English).is_none());
        assert!(
            stem_legend(inline, crate::Locale::English)
                .to_html()
                .contains("<strong>one")
        );
    }

    #[test]
    fn existing_fenced_examples_and_flows_still_render() {
        let html = render_lesson_text(
            "Intro.\n\n```flow\nCaption\nA | first\nB | second\n```\n\n```\nplain\n```",
            crate::Locale::English,
            "edition",
        )
        .to_html();
        assert!(html.contains("lesson-flow"));
        assert_eq!(lesson_code::code_text(&html).as_deref(), Some("plain"));
        assert_eq!(reading_minutes(0), 1);
        assert_eq!(reading_minutes(441), 3);
    }

    #[test]
    fn captions_follow_code_tables_and_simulations() {
        let body = "```bash\nkubectl get pods\n```\n: Three `v1` Pods still serve.\n\n| a |\n|---|\n| b |\n: One row.\n\n```yaml a.yaml\nx: 1 # (1)\n```\n: First file.\n```yaml b.yaml\ny: 2\n```\n\n1. The marked line.\n\n```bash\ntrue\n```\n\n: not a caption";
        let document = parse(body);
        assert!(
            matches!(&document.blocks[0], Block::Code(CodeFile { caption: Some(caption), .. }) if caption == "Three `v1` Pods still serve.")
        );
        assert!(
            matches!(&document.blocks[1], Block::Captioned { block, .. } if matches!(**block, Block::Table { .. }))
        );
        assert!(matches!(&document.blocks[2], Block::CodeGroup(files)
            if files.len() == 2 && files[0].caption.is_some() && files[1].caption.is_none()));
        assert!(matches!(&document.blocks[3], Block::CodeNotes(_)));
        assert!(matches!(
            &document.blocks[4],
            Block::Code(CodeFile { caption: None, .. })
        ));
        assert!(matches!(&document.blocks[5], Block::Paragraph(_)));
        let html = render_lesson_text(body, crate::Locale::English, "e1").to_html();
        assert!(
            html.contains("<figcaption class=\"lesson-caption\">Three <code>v1</code> Pods"),
            "{html}"
        );
    }

    #[test]
    fn a_pause_keeps_its_answer_closed() {
        let html = render_lesson_text(
            "> [!PAUSE] How many Pods?\n> Five: `4 + 1`.",
            crate::Locale::Portuguese,
            "e1",
        )
        .to_html();
        let question = html.find("How many Pods?").unwrap();
        let closed = html.find("<details>").unwrap();
        assert!(question < closed && closed < html.find("Five").unwrap());
        assert!(html.contains("Pare e pense") && html.contains("Ver a resposta"));
    }
}

/// Every lesson in the content packages renders without leftover markup:
/// backticks, bold markers or link syntax showing as text mean the renderer
/// missed a form the authors used.
#[cfg(all(test, feature = "ssr"))]
mod package_lessons {
    use leptos::prelude::RenderHtml;
    use std::path::{Path, PathBuf};

    fn lesson_files() -> Vec<PathBuf> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs");
        let mut files = Vec::new();
        for vendor in std::fs::read_dir(root).unwrap().flatten() {
            for program in std::fs::read_dir(vendor.path()).unwrap().flatten() {
                let lessons = program.path().join("lessons");
                for entry in std::fs::read_dir(lessons).into_iter().flatten().flatten() {
                    files.push(entry.path());
                }
            }
        }
        files
    }

    /// The text outside `<code>` and `<pre>` elements, with tags removed.
    fn prose(html: &str) -> String {
        let mut text = String::new();
        let mut inside_code = 0;
        let mut rest = html;
        while let Some(start) = rest.find('<') {
            if inside_code == 0 {
                text.push_str(&rest[..start]);
            }
            let end = start + rest[start..].find('>').unwrap();
            let tag = &rest[start..=end];
            if tag.starts_with("<code") || tag.starts_with("<pre") {
                inside_code += 1;
            } else if tag.starts_with("</code") || tag.starts_with("</pre") {
                inside_code -= 1;
            }
            text.push(' ');
            rest = &rest[end + 1..];
        }
        text
    }

    #[test]
    fn every_package_lesson_renders_without_leftover_markup() {
        let files = lesson_files();
        assert!(files.len() > 100, "the packages hold the published lessons");
        let mut leftovers = Vec::new();
        for path in files {
            let json: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let body = json["body"].as_str().unwrap_or_default();
            let html = super::render_lesson_text(body, crate::Locale::English, "e").to_html();
            if html.contains("data-language=\"formula\"") {
                leftovers.push(format!("{} has a broken formula", path.display()));
            }
            let text = prose(&html);
            for marker in ["`", "**", "](", "[!", "```"] {
                if text.contains(marker) {
                    leftovers.push(format!("{} shows {marker}", path.display()));
                }
            }
        }
        assert!(leftovers.is_empty(), "{leftovers:#?}");
    }
}
