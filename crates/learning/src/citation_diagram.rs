//! Deterministic native evidence maps for completed grounded claims.

use serde_json::{Value, json};
use std::fmt;

pub const POLICY: &str = "citation-map/1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Excalidraw,
    DrawIo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvidenceMap<'a> {
    pub claim_heading: &'a str,
    pub claim: &'a str,
    pub quote_heading: &'a str,
    pub quote: &'a str,
    pub source: &'a str,
    pub relationship: &'a str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiagramError {
    Empty(&'static str),
    TooLong {
        field: &'static str,
        max_chars: usize,
    },
    InvalidCharacter(&'static str),
}

impl fmt::Display for DiagramError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty(field) => write!(formatter, "{field} must not be empty"),
            Self::TooLong { field, max_chars } => {
                write!(formatter, "{field} exceeds {max_chars} characters")
            }
            Self::InvalidCharacter(field) => {
                write!(
                    formatter,
                    "{field} contains a character unsafe for a native diagram"
                )
            }
        }
    }
}

impl std::error::Error for DiagramError {}

const CLAIM_X: f64 = 56.0;
const QUOTATION_X: f64 = 584.0;
const TOP: f64 = 100.0;
const CLAIM_WIDTH: f64 = 400.0;
const QUOTATION_WIDTH: f64 = 520.0;
const INNER_PADDING: f64 = 24.0;
const HEADING_SIZE: f64 = 24.0;
const BODY_SIZE: f64 = 19.0;
const SOURCE_SIZE: f64 = 16.0;
const LINE_HEIGHT: f64 = 1.25;

pub fn render(map: &EvidenceMap<'_>, format: Format) -> Result<String, DiagramError> {
    validate(map)?;
    Ok(match format {
        Format::Excalidraw => render_excalidraw(map),
        Format::DrawIo => render_drawio(map),
    })
}

fn validate(map: &EvidenceMap<'_>) -> Result<(), DiagramError> {
    for (field, value, max_chars) in [
        ("claim_heading", map.claim_heading, 200),
        ("claim", map.claim, 4_000),
        ("quote_heading", map.quote_heading, 200),
        ("quote", map.quote, 4_000),
        ("source", map.source, 1_000),
        ("relationship", map.relationship, 200),
    ] {
        if value.trim().is_empty() {
            return Err(DiagramError::Empty(field));
        }
        if value.chars().count() > max_chars {
            return Err(DiagramError::TooLong { field, max_chars });
        }
        if value.chars().any(is_invalid_diagram_character) {
            return Err(DiagramError::InvalidCharacter(field));
        }
    }
    Ok(())
}

fn is_invalid_diagram_character(character: char) -> bool {
    let code = character as u32;
    (character.is_control() && !matches!(character, '\t' | '\n' | '\r'))
        || (0xfdd0..=0xfdef).contains(&code)
        || code & 0xffff == 0xfffe
        || code & 0xffff == 0xffff
}

#[derive(Clone)]
struct TextLayout<'a> {
    original: &'a str,
    displayed: String,
    height: f64,
}

impl<'a> TextLayout<'a> {
    fn new(original: &'a str, columns: usize, font_size: f64) -> Self {
        let displayed = wrap_text(original, columns);
        let lines = displayed.split('\n').count().max(1) as f64;
        Self {
            original,
            displayed,
            height: lines * font_size * LINE_HEIGHT,
        }
    }
}

fn wrap_text(input: &str, columns: usize) -> String {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    normalized
        .split('\n')
        .flat_map(|line| wrap_line(line, columns))
        .collect::<Vec<_>>()
        .join("\n")
}

fn wrap_line(line: &str, columns: usize) -> Vec<String> {
    if line.is_empty() {
        return vec![String::new()];
    }

    let mut lines = Vec::new();
    let mut current = String::new();
    for word in line.split_whitespace() {
        let separator = usize::from(!current.is_empty());
        if current.chars().count() + separator + word.chars().count() <= columns {
            if separator == 1 {
                current.push(' ');
            }
            current.push_str(word);
            continue;
        }
        if !current.is_empty() {
            lines.push(std::mem::take(&mut current));
        }
        let mut chunk = String::new();
        for character in word.chars() {
            chunk.push(character);
            if chunk.chars().count() == columns {
                lines.push(std::mem::take(&mut chunk));
            }
        }
        current = chunk;
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn render_excalidraw(map: &EvidenceMap<'_>) -> String {
    let claim_heading = TextLayout::new(map.claim_heading, 29, HEADING_SIZE);
    let claim = TextLayout::new(map.claim, 42, BODY_SIZE);
    let quotation_heading = TextLayout::new(map.quote_heading, 39, HEADING_SIZE);
    let quotation = TextLayout::new(map.quote, 56, BODY_SIZE);
    let source = TextLayout::new(map.source, 68, SOURCE_SIZE);
    let relationship = TextLayout::new(map.relationship, 18, SOURCE_SIZE);

    let claim_height =
        (INNER_PADDING + claim_heading.height + 14.0 + claim.height + INNER_PADDING).max(180.0);
    let quotation_height = (INNER_PADDING
        + quotation_heading.height
        + 14.0
        + quotation.height
        + 20.0
        + source.height
        + INNER_PADDING)
        .max(220.0);

    let claim_middle = TOP + claim_height / 2.0;
    let quotation_middle = TOP + quotation_height / 2.0;
    let arrow_x = CLAIM_X + CLAIM_WIDTH;
    let arrow_width = QUOTATION_X - arrow_x;
    let arrow_dy = quotation_middle - claim_middle;
    let label_width = 56.0;
    let label_x = arrow_x + (arrow_width - label_width) / 2.0;
    let label_y = (claim_middle + quotation_middle) / 2.0 - relationship.height - 8.0;

    let elements = vec![
        rectangle(
            "claim-box",
            "claim-node",
            CLAIM_X,
            TOP,
            CLAIM_WIDTH,
            claim_height,
            "#e7f5ff",
            101,
            "a0",
        ),
        rectangle(
            "quotation-box",
            "quotation-node",
            QUOTATION_X,
            TOP,
            QUOTATION_WIDTH,
            quotation_height,
            "#ebfbee",
            102,
            "a1",
        ),
        arrow(arrow_x, claim_middle, arrow_width, arrow_dy, 103, "a2"),
        text_element(
            "claim-heading",
            Some("claim-node"),
            CLAIM_X + INNER_PADDING,
            TOP + INNER_PADDING,
            CLAIM_WIDTH - INNER_PADDING * 2.0,
            &claim_heading,
            HEADING_SIZE,
            "#0b3d62",
            104,
            "a3",
        ),
        text_element(
            "claim-text",
            Some("claim-node"),
            CLAIM_X + INNER_PADDING,
            TOP + INNER_PADDING + claim_heading.height + 14.0,
            CLAIM_WIDTH - INNER_PADDING * 2.0,
            &claim,
            BODY_SIZE,
            "#1b1b1f",
            105,
            "a4",
        ),
        text_element(
            "quotation-heading",
            Some("quotation-node"),
            QUOTATION_X + INNER_PADDING,
            TOP + INNER_PADDING,
            QUOTATION_WIDTH - INNER_PADDING * 2.0,
            &quotation_heading,
            HEADING_SIZE,
            "#245c35",
            106,
            "a5",
        ),
        text_element(
            "quotation-text",
            Some("quotation-node"),
            QUOTATION_X + INNER_PADDING,
            TOP + INNER_PADDING + quotation_heading.height + 14.0,
            QUOTATION_WIDTH - INNER_PADDING * 2.0,
            &quotation,
            BODY_SIZE,
            "#1b1b1f",
            107,
            "a6",
        ),
        text_element(
            "source-text",
            Some("quotation-node"),
            QUOTATION_X + INNER_PADDING,
            TOP + INNER_PADDING + quotation_heading.height + 14.0 + quotation.height + 20.0,
            QUOTATION_WIDTH - INNER_PADDING * 2.0,
            &source,
            SOURCE_SIZE,
            "#495057",
            108,
            "a7",
        ),
        text_element(
            "citation-label",
            None,
            label_x,
            label_y,
            label_width,
            &relationship,
            SOURCE_SIZE,
            "#343a40",
            109,
            "a8",
        ),
    ];

    json!({
        "type": "excalidraw",
        "version": 2,
        "source": "https://excalidraw.com",
        "elements": elements,
        "appState": {
            "gridSize": 20,
            "viewBackgroundColor": "#ffffff"
        },
        "files": {}
    })
    .to_string()
}

#[allow(clippy::too_many_arguments)]
fn rectangle(
    id: &'static str,
    group: &'static str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    background: &'static str,
    seed: u32,
    index: &'static str,
) -> Value {
    json!({
        "id": id,
        "type": "rectangle",
        "x": x,
        "y": y,
        "width": width,
        "height": height,
        "angle": 0,
        "strokeColor": "#343a40",
        "backgroundColor": background,
        "fillStyle": "solid",
        "strokeWidth": 2,
        "strokeStyle": "solid",
        "roughness": 0,
        "opacity": 100,
        "groupIds": [group],
        "frameId": null,
        "index": index,
        "roundness": { "type": 3 },
        "seed": seed,
        "version": 1,
        "versionNonce": seed + 10_000,
        "isDeleted": false,
        "boundElements": [{ "id": "citation-arrow", "type": "arrow" }],
        "updated": 0,
        "created": null,
        "link": null,
        "locked": false
    })
}

fn arrow(x: f64, y: f64, width: f64, dy: f64, seed: u32, index: &'static str) -> Value {
    json!({
        "id": "citation-arrow",
        "type": "arrow",
        "x": x,
        "y": y,
        "width": width,
        "height": dy.abs(),
        "angle": 0,
        "strokeColor": "#495057",
        "backgroundColor": "transparent",
        "fillStyle": "solid",
        "strokeWidth": 2,
        "strokeStyle": "solid",
        "roughness": 0,
        "opacity": 100,
        "groupIds": [],
        "frameId": null,
        "index": index,
        "roundness": { "type": 2 },
        "seed": seed,
        "version": 1,
        "versionNonce": seed + 10_000,
        "isDeleted": false,
        "boundElements": [{ "id": "citation-label", "type": "text" }],
        "updated": 0,
        "created": null,
        "link": null,
        "locked": false,
        "points": [[0, 0], [width, dy]],
        "lastCommittedPoint": null,
        "startBinding": {
            "elementId": "claim-box",
            "focus": 0,
            "gap": 1
        },
        "endBinding": {
            "elementId": "quotation-box",
            "focus": 0,
            "gap": 1
        },
        "startArrowhead": null,
        "endArrowhead": "arrow",
        "elbowed": false
    })
}

#[allow(clippy::too_many_arguments)]
fn text_element(
    id: &'static str,
    group: Option<&'static str>,
    x: f64,
    y: f64,
    width: f64,
    layout: &TextLayout<'_>,
    font_size: f64,
    color: &'static str,
    seed: u32,
    index: &'static str,
) -> Value {
    let container_id = (id == "citation-label").then_some("citation-arrow");
    json!({
        "id": id,
        "type": "text",
        "x": x,
        "y": y,
        "width": width,
        "height": layout.height,
        "angle": 0,
        "strokeColor": color,
        "backgroundColor": "transparent",
        "fillStyle": "solid",
        "strokeWidth": 1,
        "strokeStyle": "solid",
        "roughness": 0,
        "opacity": 100,
        "groupIds": group.as_slice(),
        "frameId": null,
        "index": index,
        "roundness": null,
        "seed": seed,
        "version": 1,
        "versionNonce": seed + 10_000,
        "isDeleted": false,
        "boundElements": null,
        "updated": 0,
        "created": null,
        "link": null,
        "locked": false,
        "fontSize": font_size,
        "fontFamily": 2,
        "text": layout.displayed,
        "textAlign": "left",
        "verticalAlign": "top",
        "containerId": container_id,
        "originalText": layout.original,
        "autoResize": false,
        "lineHeight": LINE_HEIGHT
    })
}

fn render_drawio(map: &EvidenceMap<'_>) -> String {
    let claim_lines = wrap_text(map.claim, 42).split('\n').count();
    let quote_lines = wrap_text(map.quote, 56).split('\n').count();
    let source_lines = wrap_text(map.source, 68).split('\n').count();
    let claim_height = (80 + claim_lines * 25).max(180);
    let quotation_height = (120 + (quote_lines + source_lines) * 25).max(220);
    let claim_value = xml_escape_attribute(&format!("{}\n{}", map.claim_heading, map.claim));
    let quotation_value = xml_escape_attribute(&format!(
        "{}\n{}\n\n{}",
        map.quote_heading, map.quote, map.source
    ));
    let relationship = xml_escape_attribute(map.relationship);

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<mxfile host=\"app.diagrams.net\" agent=\"{POLICY}\" compressed=\"false\">\
<diagram id=\"evidence-map\" name=\"Evidence map\">\
<mxGraphModel dx=\"1360\" dy=\"768\" grid=\"1\" gridSize=\"10\" guides=\"1\" tooltips=\"1\" connect=\"1\" arrows=\"1\" fold=\"1\" page=\"1\" pageScale=\"1\" pageWidth=\"1400\" pageHeight=\"900\" math=\"0\" shadow=\"0\">\
<root>\
<mxCell id=\"0\"/>\
<mxCell id=\"1\" parent=\"0\"/>\
<mxCell id=\"claim\" value=\"{claim_value}\" style=\"rounded=1;whiteSpace=wrap;html=0;align=left;verticalAlign=top;spacing=18;fontSize=18;strokeWidth=2;fillColor=#e7f5ff;strokeColor=#343a40;\" parent=\"1\" vertex=\"1\"><mxGeometry x=\"{CLAIM_X}\" y=\"{TOP}\" width=\"{CLAIM_WIDTH}\" height=\"{claim_height}\" as=\"geometry\"/></mxCell>\
<mxCell id=\"quotation\" value=\"{quotation_value}\" style=\"rounded=1;whiteSpace=wrap;html=0;align=left;verticalAlign=top;spacing=18;fontSize=18;strokeWidth=2;fillColor=#ebfbee;strokeColor=#343a40;\" parent=\"1\" vertex=\"1\"><mxGeometry x=\"{QUOTATION_X}\" y=\"{TOP}\" width=\"{QUOTATION_WIDTH}\" height=\"{quotation_height}\" as=\"geometry\"/></mxCell>\
<mxCell id=\"citation\" value=\"{relationship}\" style=\"edgeStyle=orthogonalEdgeStyle;rounded=1;html=0;endArrow=block;\" parent=\"1\" source=\"claim\" target=\"quotation\" edge=\"1\"><mxGeometry relative=\"1\" as=\"geometry\"/></mxCell>\
</root>\
</mxGraphModel>\
</diagram>\
</mxfile>"
    )
}

fn xml_escape_attribute(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len());
    for character in input.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            '\n' => escaped.push_str("&#10;"),
            '\r' => escaped.push_str("&#13;"),
            '\t' => escaped.push_str("&#9;"),
            _ => escaped.push(character),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn evidence() -> EvidenceMap<'static> {
        EvidenceMap {
            claim_heading: "Completed claim",
            claim: "Packet filters evaluate traffic against ordered rules.",
            quote_heading: "Verified quotation",
            quote: "Rules are evaluated in order.\nThe first matching rule decides the action.",
            source: "Example Security Guide, revision 2026-04",
            relationship: "cites",
        }
    }

    #[test]
    fn excalidraw_is_a_deterministic_editable_native_scene() {
        let first = render(&evidence(), Format::Excalidraw).unwrap();
        let second = render(&evidence(), Format::Excalidraw).unwrap();
        assert_eq!(first, second);

        let document: Value = serde_json::from_str(&first).unwrap();
        assert_eq!(document["type"], "excalidraw");
        assert_eq!(document["version"], 2);
        assert!(document["appState"].is_object());
        assert!(document["files"].is_object());

        let elements = document["elements"].as_array().unwrap();
        let ids = elements
            .iter()
            .map(|element| element["id"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            ids,
            [
                "claim-box",
                "quotation-box",
                "citation-arrow",
                "claim-heading",
                "claim-text",
                "quotation-heading",
                "quotation-text",
                "source-text",
                "citation-label",
            ]
        );
        assert_eq!(
            elements.iter().filter(|e| e["type"] == "rectangle").count(),
            2
        );
        assert_eq!(elements.iter().filter(|e| e["type"] == "arrow").count(), 1);
        assert_eq!(elements.iter().filter(|e| e["type"] == "text").count(), 6);

        let arrow = elements
            .iter()
            .find(|e| e["id"] == "citation-arrow")
            .unwrap();
        assert_eq!(arrow["startBinding"]["elementId"], "claim-box");
        assert_eq!(arrow["endBinding"]["elementId"], "quotation-box");
        assert_eq!(arrow["endArrowhead"], "arrow");
        assert_eq!(arrow["boundElements"][0]["id"], "citation-label");
        assert_eq!(arrow["link"], Value::Null);

        let label = elements
            .iter()
            .find(|e| e["id"] == "citation-label")
            .unwrap();
        assert_eq!(label["containerId"], "citation-arrow");

        let quote = elements
            .iter()
            .find(|e| e["id"] == "quotation-text")
            .unwrap();
        assert_eq!(quote["originalText"], evidence().quote);
        assert!(quote["text"].as_str().unwrap().contains('\n'));
        assert!(quote["height"].as_f64().unwrap() > 40.0);
    }

    #[test]
    fn drawio_is_a_deterministic_editable_graph_with_plain_text_labels() {
        let first = render(&evidence(), Format::DrawIo).unwrap();
        let second = render(&evidence(), Format::DrawIo).unwrap();
        assert_eq!(first, second);
        assert!(first.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
        assert!(first.contains("<mxfile"));
        assert!(first.contains("<mxGraphModel"));
        assert!(first.contains("<mxCell id=\"0\"/>"));
        assert!(first.contains("<mxCell id=\"1\" parent=\"0\"/>"));
        assert_eq!(first.matches("vertex=\"1\"").count(), 2);
        assert_eq!(first.matches("edge=\"1\"").count(), 1);
        assert!(first.contains("id=\"claim\""));
        assert!(first.contains("id=\"quotation\""));
        assert!(first.contains(
            "id=\"citation\" value=\"cites\" style=\"edgeStyle=orthogonalEdgeStyle;rounded=1;html=0;endArrow=block;\" parent=\"1\" source=\"claim\" target=\"quotation\" edge=\"1\""
        ));
        assert!(first.contains("Completed claim&#10;Packet filters"));
        assert!(first.contains("Verified quotation&#10;Rules are evaluated"));
        assert!(first.contains("Example Security Guide, revision 2026-04"));
        assert!(!first.contains("html=1"));
        assert!(!first.contains("href="));
    }

    #[test]
    fn untrusted_markup_bidi_unicode_and_line_breaks_remain_inert_text() {
        let map = EvidenceMap {
            claim_heading: "<script>\u{202e}ادعاء</script>",
            claim: "A & B\n\"quoted\" <img src=x onerror=alert(1)>",
            quote_heading: "Citação",
            quote: "日本語 & العربية\r\njavascript:alert(1)",
            source: "</mxCell><mxCell id='owned'>",
            relationship: "<b onclick='alert(1)'>cites</b>",
        };

        let json = render(&map, Format::Excalidraw).unwrap();
        let document: Value = serde_json::from_str(&json).unwrap();
        let original_texts = document["elements"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|element| element["originalText"].as_str())
            .collect::<Vec<_>>();
        for expected in [
            map.claim_heading,
            map.claim,
            map.quote_heading,
            map.quote,
            map.source,
            map.relationship,
        ] {
            assert!(original_texts.contains(&expected));
        }
        assert!(
            document["elements"]
                .as_array()
                .unwrap()
                .iter()
                .all(|element| element["link"].is_null())
        );

        let xml = render(&map, Format::DrawIo).unwrap();
        assert!(!xml.contains("<script>"));
        assert!(!xml.contains("<img"));
        assert!(!xml.contains("</mxCell><mxCell id='owned'>"));
        assert!(!xml.contains("<b onclick="));
        assert!(xml.contains("&lt;script&gt;\u{202e}ادعاء&lt;/script&gt;"));
        assert!(
            xml.contains("A &amp; B&#10;&quot;quoted&quot; &lt;img src=x onerror=alert(1)&gt;")
        );
        assert!(xml.contains("日本語 &amp; العربية&#13;&#10;javascript:alert(1)"));
        assert!(!xml.contains("href="));
    }

    #[test]
    fn rejects_empty_oversized_and_xml_invalid_fields_for_both_formats() {
        for format in [Format::Excalidraw, Format::DrawIo] {
            let mut map = evidence();
            map.claim = " \n\t ";
            assert_eq!(render(&map, format), Err(DiagramError::Empty("claim")));

            let oversized = "x".repeat(4_001);
            map = evidence();
            map.quote = &oversized;
            assert_eq!(
                render(&map, format),
                Err(DiagramError::TooLong {
                    field: "quote",
                    max_chars: 4_000,
                })
            );

            map = evidence();
            map.source = "invalid\u{0000}source";
            assert_eq!(
                render(&map, format),
                Err(DiagramError::InvalidCharacter("source"))
            );

            map = evidence();
            map.relationship = "invalid\u{fdd0}label";
            assert_eq!(
                render(&map, format),
                Err(DiagramError::InvalidCharacter("relationship"))
            );
        }
    }
}
