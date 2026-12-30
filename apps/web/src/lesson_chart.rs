//! Draws a `learning_domain::chart::Chart` from a ```` ```chart ```` fence:
//! bars as a list of proportional bars, a line and a pie as SVG. Every chart
//! also carries its numbers as a table for screen readers.

use crate::Locale;
use learning_domain::chart::{Chart, ChartKind};
use leptos::prelude::*;

/// Up to two decimals, without trailing zeros, with the locale's separator.
pub fn number(locale: Locale, value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.').to_owned();
    match locale {
        Locale::English => text,
        Locale::Portuguese => text.replace('.', ","),
    }
}

fn with_unit(locale: Locale, value: f64, unit: Option<&str>) -> String {
    match unit {
        Some("%") => format!("{}%", number(locale, value)),
        Some(unit) => format!("{} {unit}", number(locale, value)),
        None => number(locale, value),
    }
}

fn bars(locale: Locale, chart: &Chart) -> AnyView {
    let peak = chart
        .rows
        .iter()
        .map(|(_, value)| value.abs())
        .fold(0.0_f64, f64::max)
        .max(f64::EPSILON);
    let unit = chart.unit.as_deref();
    view! {
        <ol class="chart-bars" aria-hidden="true">
            {chart.rows.iter().map(|(label, value)| view! {
                <li>
                    <span class="chart-label">{label.clone()}</span>
                    <span class="chart-track"><span class="chart-bar" data-negative=(*value < 0.0).to_string()
                        style=format!("width:{:.1}%", value.abs() / peak * 100.0)></span></span>
                    <span class="chart-value">{with_unit(locale, *value, unit)}</span>
                </li>
            }).collect_view()}
        </ol>
    }
    .into_any()
}

fn line(locale: Locale, chart: &Chart) -> AnyView {
    const LEFT: f64 = 52.0;
    const WIDTH: f64 = 568.0;
    const TOP: f64 = 16.0;
    const HEIGHT: f64 = 150.0;
    let values = chart.rows.iter().map(|(_, value)| *value);
    let high = values.clone().fold(f64::MIN, f64::max);
    let low = values.fold(f64::MAX, f64::min).min(0.0);
    let span = (high - low).max(f64::EPSILON);
    let count = chart.rows.len();
    let x = |index: usize| {
        if count == 1 {
            LEFT + WIDTH / 2.0
        } else {
            LEFT + index as f64 / (count - 1) as f64 * WIDTH
        }
    };
    let y = |value: f64| TOP + (high - value) / span * HEIGHT;
    let points = chart
        .rows
        .iter()
        .enumerate()
        .map(|(index, (_, value))| format!("{:.1},{:.1}", x(index), y(*value)))
        .collect::<Vec<_>>()
        .join(" ");
    // Every label when they fit, otherwise the first, middle and last.
    let shown = |index: usize| count <= 8 || index == 0 || index == count - 1 || index == count / 2;
    let unit = chart.unit.as_deref();
    view! {
        <svg class="chart-line" viewBox="0 0 640 200" aria-hidden="true">
            <line class="chart-axis" x1=LEFT y1=TOP + HEIGHT x2=LEFT + WIDTH y2=TOP + HEIGHT></line>
            <g class="chart-tick" text-anchor="end">
                <text x=LEFT - 8.0 y=format!("{:.1}", TOP + 4.0)>{with_unit(locale, high, unit)}</text>
                <text x=LEFT - 8.0 y=format!("{:.1}", TOP + HEIGHT + 4.0)>{with_unit(locale, low, unit)}</text>
            </g>
            <polyline class="chart-path" points=points></polyline>
            {chart.rows.iter().enumerate().map(|(index, (label, value))| view! {
                <circle class="chart-point" cx=format!("{:.1}", x(index)) cy=format!("{:.1}", y(*value)) r="4"></circle>
                {shown(index).then(|| view! {
                    <text class="chart-tick" x=format!("{:.1}", x(index)) y="190" text-anchor="middle">{label.clone()}</text>
                })}
            }).collect_view()}
        </svg>
    }
    .into_any()
}

fn pie(locale: Locale, chart: &Chart) -> AnyView {
    let total: f64 = chart.rows.iter().map(|(_, value)| *value).sum();
    let mut start = -std::f64::consts::FRAC_PI_2;
    let slices = chart
        .rows
        .iter()
        .enumerate()
        .map(|(index, (_, value))| {
            let share = value / total;
            let end = start + share * std::f64::consts::TAU;
            let (outer, inner) = (90.0, 52.0);
            let point = |radius: f64, angle: f64| (100.0 + radius * angle.cos(), 100.0 + radius * angle.sin());
            let large = if share > 0.5 { 1 } else { 0 };
            let path = if share >= 0.9999 {
                "M 100 10 A 90 90 0 1 1 99.99 10 L 99.99 48 A 52 52 0 1 0 100 48 Z".to_owned()
            } else {
                let (a, b) = (point(outer, start), point(outer, end));
                let (c, d) = (point(inner, end), point(inner, start));
                format!(
                    "M {:.2} {:.2} A {outer} {outer} 0 {large} 1 {:.2} {:.2} L {:.2} {:.2} A {inner} {inner} 0 {large} 0 {:.2} {:.2} Z",
                    a.0, a.1, b.0, b.1, c.0, c.1, d.0, d.1
                )
            };
            start = end;
            view! { <path class=format!("chart-slice s{}", index % 6 + 1) d=path></path> }
        })
        .collect_view();
    let unit = chart.unit.as_deref();
    view! {
        <div class="chart-pie">
            <svg viewBox="0 0 200 200" aria-hidden="true">{slices}</svg>
            <ul class="chart-legend" aria-hidden="true">
                {chart.rows.iter().enumerate().map(|(index, (label, value))| view! {
                    <li><span class=format!("chart-swatch s{}", index % 6 + 1)></span>
                        <span class="chart-label">{label.clone()}</span>
                        <span class="chart-value">{format!("{} · {}%", with_unit(locale, *value, unit),
                            number(locale, value / total * 100.0))}</span></li>
                }).collect_view()}
            </ul>
        </div>
    }
    .into_any()
}

pub fn figure(locale: Locale, chart: Chart) -> AnyView {
    let kind = match chart.kind {
        ChartKind::Bar => "bar",
        ChartKind::Line => "line",
        ChartKind::Pie => "pie",
    };
    let caption = chart.title.clone().unwrap_or_else(|| {
        match chart.kind {
            ChartKind::Bar => locale.text("Bar chart", "Gráfico de barras"),
            ChartKind::Line => locale.text("Line chart", "Gráfico de linhas"),
            ChartKind::Pie => locale.text("Pie chart", "Gráfico de pizza"),
        }
        .to_owned()
    });
    let drawing = match chart.kind {
        ChartKind::Bar => bars(locale, &chart),
        ChartKind::Line => line(locale, &chart),
        ChartKind::Pie => pie(locale, &chart),
    };
    let unit = chart.unit.clone();
    view! {
        <figure class="lesson-chart" data-chart=kind>
            <figcaption>{crate::lesson_text::rich_text(&caption)}</figcaption>
            {drawing}
            // A table ignores a 1px width, so the wrapper hides it.
            <div class="visually-hidden">
                <table>
                    <caption>{caption}</caption>
                    <thead><tr><th scope="col">{locale.text("Label", "Rótulo")}</th>
                        <th scope="col">{unit.clone().unwrap_or_else(|| locale.text("Value", "Valor").to_owned())}</th></tr></thead>
                    <tbody>{chart.rows.into_iter().map(|(label, value)| view! {
                        <tr><th scope="row">{label}</th><td>{number(locale, value)}</td></tr>
                    }).collect_view()}</tbody>
                </table>
            </div>
        </figure>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use learning_domain::chart::parse;

    #[test]
    fn every_kind_draws_and_keeps_its_numbers_in_a_table() {
        let bar = figure(
            Locale::Portuguese,
            parse("bar\ntitle: Pesos\nunit: %\nTroubleshooting, 30\nStorage, 10,5").unwrap(),
        )
        .to_html();
        assert!(bar.contains("data-chart=\"bar\"") && bar.contains("<figcaption>Pesos<"));
        assert!(bar.contains("width:100.0%") && bar.contains("width:35.0%"));
        assert!(bar.contains("10,5%"));
        assert!(bar.contains("<th scope=\"row\">Storage</th><td>10,5</td>"));
        let line = figure(
            Locale::English,
            parse("line\nWeek 1, 3\nWeek 2, 5\nWeek 3, 4").unwrap(),
        )
        .to_html();
        assert!(line.contains("class=\"chart-path\"") && line.contains("Line chart"));
        assert_eq!(line.matches("class=\"chart-point\"").count(), 3);
        let pie = figure(Locale::English, parse("pie\nA, 1\nB, 3").unwrap()).to_html();
        assert_eq!(pie.matches("class=\"chart-slice").count(), 2);
        assert!(pie.contains("3 · 75%"));
        let whole = figure(Locale::English, parse("pie\nAll, 5").unwrap()).to_html();
        assert!(
            whole.contains("100%"),
            "a single slice still draws a full ring"
        );
    }
}
