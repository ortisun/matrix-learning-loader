//! Charts drawn from a small table in a ```` ```chart ```` fence, in lessons
//! and notebook notes. The fence names the kind on its first line, then
//! takes optional `title:` and `unit:` lines and one `label, value` row per
//! line. Commas, semicolons or tabs separate a label from its value, and a
//! decimal comma is accepted, so a spreadsheet export pastes as is.
//!
//! ```text
//! bar
//! title: CKA exam weights
//! unit: %
//! Troubleshooting, 30
//! Cluster architecture, 25
//! ```

use serde::{Deserialize, Serialize};

pub const MAX_ROWS: usize = 24;
pub const MAX_LABEL: usize = 60;
pub const MAX_TITLE: usize = 120;
pub const MAX_UNIT: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChartKind {
    Bar,
    Line,
    Pie,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chart {
    pub kind: ChartKind,
    pub title: Option<String>,
    pub unit: Option<String>,
    pub rows: Vec<(String, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartError {
    /// The first line is not `bar`, `line` or `pie`.
    Kind,
    /// A row has no label, no value or a value that is not a number.
    Row,
    /// No rows, or more than `MAX_ROWS`.
    Size,
    /// A label, title or unit is too long.
    Length,
    /// A pie needs positive slices.
    Negative,
}

fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    let normalized = if text.contains(',') && !text.contains('.') {
        text.replace(',', ".")
    } else {
        text.replace(',', "")
    };
    normalized
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

/// Splits a row at its last separator, so labels may contain other text.
fn row(line: &str) -> Option<(String, f64)> {
    // "Storage, 10,5": with commas as separators, digits around a final
    // comma with no space are a decimal comma.
    if !line.contains(['\t', ';'])
        && let Some((head, fraction)) = line.rsplit_once(',')
        && let Some((label, whole)) = head.rsplit_once(',')
        && !whole.ends_with(' ')
        && !fraction.starts_with(' ')
        && !whole.trim().is_empty()
        && whole
            .trim()
            .trim_start_matches('-')
            .bytes()
            .all(|byte| byte.is_ascii_digit())
        && !fraction.is_empty()
        && fraction.bytes().all(|byte| byte.is_ascii_digit())
        && !label.trim().is_empty()
        && let Some(value) = number(&format!("{}.{fraction}", whole.trim()))
    {
        return Some((label.trim().to_owned(), value));
    }
    for separator in ['\t', ';', ','] {
        if let Some((label, value)) = line.rsplit_once(separator)
            && let Some(value) = number(value)
        {
            let label = label.trim().trim_end_matches([',', ';']).trim();
            if !label.is_empty() {
                return Some((label.to_owned(), value));
            }
        }
    }
    None
}

pub fn parse(text: &str) -> Result<Chart, ChartError> {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let kind = match lines.next().map(str::to_ascii_lowercase).as_deref() {
        Some("bar") => ChartKind::Bar,
        Some("line") => ChartKind::Line,
        Some("pie") => ChartKind::Pie,
        _ => return Err(ChartError::Kind),
    };
    let mut chart = Chart {
        kind,
        title: None,
        unit: None,
        rows: Vec::new(),
    };
    for line in lines {
        if let Some(title) = line.strip_prefix("title:") {
            chart.title = Some(title.trim().to_owned()).filter(|title| !title.is_empty());
        } else if let Some(unit) = line.strip_prefix("unit:") {
            chart.unit = Some(unit.trim().to_owned()).filter(|unit| !unit.is_empty());
        } else {
            chart.rows.push(row(line).ok_or(ChartError::Row)?);
        }
    }
    if chart.rows.is_empty() || chart.rows.len() > MAX_ROWS {
        return Err(ChartError::Size);
    }
    let long = |text: &Option<String>, max: usize| {
        text.as_ref().is_some_and(|text| text.chars().count() > max)
    };
    if long(&chart.title, MAX_TITLE)
        || long(&chart.unit, MAX_UNIT)
        || chart
            .rows
            .iter()
            .any(|(label, _)| label.chars().count() > MAX_LABEL)
    {
        return Err(ChartError::Length);
    }
    if kind == ChartKind::Pie && chart.rows.iter().any(|(_, value)| *value <= 0.0) {
        return Err(ChartError::Negative);
    }
    Ok(chart)
}

/// The fence body for a chart, the inverse of `parse`.
pub fn fence_body(chart: &Chart) -> String {
    let kind = match chart.kind {
        ChartKind::Bar => "bar",
        ChartKind::Line => "line",
        ChartKind::Pie => "pie",
    };
    let mut lines = vec![kind.to_owned()];
    if let Some(title) = &chart.title {
        lines.push(format!("title: {title}"));
    }
    if let Some(unit) = &chart.unit {
        lines.push(format!("unit: {unit}"));
    }
    lines.extend(
        chart
            .rows
            .iter()
            .map(|(label, value)| format!("{label}, {value}")),
    );
    lines.join("\n")
}

/// A chart from a CSV export: the first column holds labels, the last
/// column holds values, and a first row without a number is a header that
/// names the unit when it is short.
pub fn from_csv(kind: ChartKind, title: Option<String>, csv: &str) -> Result<Chart, ChartError> {
    let mut lines = csv
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .peekable();
    let mut unit = None;
    if let Some(first) = lines.peek()
        && row(first).is_none()
    {
        let header = lines.next().unwrap_or_default();
        unit = header
            .rsplit([',', ';', '\t'])
            .next()
            .map(|name| name.trim().trim_matches('"').to_owned())
            .filter(|name| !name.is_empty() && name.chars().count() <= MAX_UNIT);
    }
    let mut body = vec![match kind {
        ChartKind::Bar => "bar".to_owned(),
        ChartKind::Line => "line".to_owned(),
        ChartKind::Pie => "pie".to_owned(),
    }];
    if let Some(title) = &title {
        body.push(format!("title: {title}"));
    }
    if let Some(unit) = &unit {
        body.push(format!("unit: {unit}"));
    }
    for line in lines {
        let fields: Vec<&str> = line
            .split([',', ';', '\t'])
            .map(|field| field.trim().trim_matches('"'))
            .collect();
        let (Some(label), Some(value)) = (fields.first(), fields.last()) else {
            return Err(ChartError::Row);
        };
        if fields.len() < 2 {
            return Err(ChartError::Row);
        }
        body.push(format!("{label}; {value}"));
    }
    parse(&body.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fences_parse_kinds_titles_units_and_rows() {
        let chart = parse("bar\ntitle: CKA weights\nunit: %\nTroubleshooting, 30\nCluster architecture; 25\nStorage\t10,5").unwrap();
        assert_eq!(chart.kind, ChartKind::Bar);
        assert_eq!(chart.title.as_deref(), Some("CKA weights"));
        assert_eq!(chart.unit.as_deref(), Some("%"));
        assert_eq!(
            chart.rows,
            vec![
                ("Troubleshooting".into(), 30.0),
                ("Cluster architecture".into(), 25.0),
                ("Storage".into(), 10.5)
            ]
        );
        assert_eq!(parse(&fence_body(&chart)), Ok(chart));
    }

    #[test]
    fn labels_may_contain_commas_before_a_semicolon() {
        let chart = parse("line\nWeek 1, review; 1,200.5\nWeek 2, 980.5").unwrap();
        assert_eq!(chart.rows[0], ("Week 1, review".into(), 1200.5));
        assert_eq!(chart.rows[1], ("Week 2".into(), 980.5));
        let decimal = parse("bar\nStorage, 10,5\nA, 1, 5").unwrap();
        assert_eq!(
            decimal.rows[0],
            ("Storage".into(), 10.5),
            "a decimal comma after a comma separator"
        );
        assert_eq!(
            decimal.rows[1],
            ("A, 1".into(), 5.0),
            "spaced commas separate fields"
        );
    }

    #[test]
    fn invalid_fences_are_rejected() {
        assert_eq!(parse("donut\na, 1"), Err(ChartError::Kind));
        assert_eq!(parse("bar\nno value here"), Err(ChartError::Row));
        assert_eq!(parse("bar\ntitle: empty"), Err(ChartError::Size));
        let many = (0..=MAX_ROWS)
            .map(|index| format!("r{index}, 1"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(parse(&format!("bar\n{many}")), Err(ChartError::Size));
        assert_eq!(
            parse(&format!("bar\n{}, 1", "x".repeat(MAX_LABEL + 1))),
            Err(ChartError::Length)
        );
        assert_eq!(parse("pie\na, 2\nb, 0"), Err(ChartError::Negative));
        assert_eq!(parse("bar\na, NaN"), Err(ChartError::Row));
    }

    #[test]
    fn csv_exports_become_charts() {
        let chart = from_csv(
            ChartKind::Pie,
            Some("Domains".into()),
            "Domain,Weight %\n\"Troubleshooting\",30\nStorage,10\n",
        )
        .unwrap();
        assert_eq!(chart.kind, ChartKind::Pie);
        assert_eq!(chart.unit.as_deref(), Some("Weight %"));
        assert_eq!(
            chart.rows,
            vec![("Troubleshooting".into(), 30.0), ("Storage".into(), 10.0)]
        );
        let no_header = from_csv(ChartKind::Bar, None, "a;1\nb;2").unwrap();
        assert_eq!(no_header.unit, None);
        assert_eq!(no_header.rows.len(), 2);
        assert_eq!(
            from_csv(ChartKind::Bar, None, "only-one-column\n3"),
            Err(ChartError::Row)
        );
    }
}
