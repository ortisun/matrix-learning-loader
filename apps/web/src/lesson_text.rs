use leptos::prelude::*;

enum Block {
    Paragraph(String),
    Example(String),
    Flow {
        caption: String,
        steps: Vec<FlowStep>,
    },
}

struct FlowStep {
    title: String,
    detail: String,
}

fn opening_fence(line: &str) -> Option<&str> {
    line.strip_prefix("```").filter(|language| {
        language
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
    })
}

fn flow(text: &str) -> Option<Block> {
    let mut lines = text.lines();
    let caption = lines.next()?.trim();
    if caption.is_empty() {
        return None;
    }
    let steps = lines
        .map(|line| {
            let (title, detail) = line.split_once('|')?;
            let title = title.trim();
            let detail = detail.trim();
            (!title.is_empty() && !detail.is_empty()).then(|| FlowStep {
                title: title.to_owned(),
                detail: detail.to_owned(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    if !(2..=8).contains(&steps.len()) {
        return None;
    }
    Some(Block::Flow {
        caption: caption.to_owned(),
        steps,
    })
}

fn finish_paragraph(blocks: &mut Vec<Block>, lines: &mut Vec<&str>) {
    if !lines.is_empty() {
        blocks.push(Block::Paragraph(lines.join("\n")));
        lines.clear();
    }
}

fn blocks(body: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut lines = Vec::new();
    let mut fence = None;
    for line in body.lines() {
        let marker = line.trim_end();
        if let Some((_, language)) = fence {
            if marker == "```" {
                let text = lines.join("\n");
                blocks.push(if language == "flow" {
                    flow(&text).unwrap_or(Block::Example(text))
                } else {
                    Block::Example(text)
                });
                lines.clear();
                fence = None;
            } else {
                lines.push(line);
            }
        } else if let Some(language) = opening_fence(marker) {
            finish_paragraph(&mut blocks, &mut lines);
            fence = Some((line, language));
        } else if marker.is_empty() {
            finish_paragraph(&mut blocks, &mut lines);
        } else {
            lines.push(line);
        }
    }
    if let Some((unclosed, _)) = fence {
        lines.insert(0, unclosed);
    }
    finish_paragraph(&mut blocks, &mut lines);
    blocks
}

pub(super) fn render_lesson_text(body: &str) -> impl IntoView {
    blocks(body)
        .into_iter()
        .map(|block| match block {
            Block::Paragraph(text) => view! { <p>{text}</p> }.into_any(),
            Block::Example(text) => {
                view! { <pre tabindex="0"><code>{text}</code></pre> }.into_any()
            }
            Block::Flow { caption, steps } => view! {
                <figure class="lesson-flow">
                    <figcaption>{caption}</figcaption>
                    <ol class="lesson-flow-steps">
                        {steps.into_iter().map(|step| view! {
                            <li><strong>{step.title}</strong><span>{step.detail}</span></li>
                        }).collect_view()}
                    </ol>
                </figure>
            }
            .into_any(),
        })
        .collect_view()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_flow_fence_becomes_a_captioned_ordered_sequence() {
        let parsed = blocks(
            "Before.\n\n```flow\nVerify <before staging>\nPin artifact | Version and platform\nCompare bytes | Full trusted digest\n```\n\nAfter.",
        );

        assert_eq!(parsed.len(), 3);
        let Block::Flow { caption, steps } = &parsed[1] else {
            panic!("flow fence was not parsed")
        };
        assert_eq!(caption, "Verify <before staging>");
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].title, "Pin artifact");
        assert_eq!(steps[0].detail, "Version and platform");
    }

    #[test]
    fn malformed_flow_fence_falls_back_to_an_escaped_code_example() {
        let parsed = blocks("```flow\nCaption\nMissing delimiter\n```");

        assert!(matches!(
            parsed.as_slice(),
            [Block::Example(text)] if text == "Caption\nMissing delimiter"
        ));
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn rendered_flow_uses_figure_list_semantics_and_escapes_authored_text() {
        let html = view! {
            <div>{render_lesson_text(
                "```flow\nVerify <candidate> & reference\nStage | Keep <bytes> inert\nCompare | Match A&B exactly\n```"
            )}</div>
        }
        .to_html();

        assert!(html.contains("<figure class=\"lesson-flow\">"));
        assert!(html.contains("<figcaption>Verify &lt;candidate&gt; &amp; reference</figcaption>"));
        assert!(html.contains("<ol class=\"lesson-flow-steps\">"));
        assert!(html.contains("<strong>Stage</strong><span>Keep &lt;bytes&gt; inert</span>"));
        assert!(!html.contains("<candidate>"));
        assert!(!html.contains("<bytes>"));
    }

    #[test]
    fn binary_integrity_revision_two_has_a_five_step_flow_in_both_locales() {
        let lessons = [
            (
                include_str!(
                    "../../../content/programs/cncf/cks/lessons/binary-integrity-r2.en-US.json"
                ),
                "Verify integrity before staging",
            ),
            (
                include_str!(
                    "../../../content/programs/cncf/cks/lessons/binary-integrity-r2.pt-BR.json"
                ),
                "Verifique a integridade antes de preparar o binário",
            ),
        ];

        for (lesson, expected_caption) in lessons {
            let lesson: serde_json::Value = serde_json::from_str(lesson).unwrap();
            assert_eq!(lesson["revision"], 2);
            let flow = blocks(lesson["body"].as_str().unwrap())
                .into_iter()
                .find_map(|block| match block {
                    Block::Flow { caption, steps } => Some((caption, steps)),
                    _ => None,
                })
                .expect("localized lesson flow");
            assert_eq!(flow.0, expected_caption);
            assert_eq!(flow.1.len(), 5);
        }
    }
}
