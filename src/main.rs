use std::f64::consts::PI;
use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};
use serde_json::Value;

const PALETTE: &[&str] = &[
    "#2563eb", "#10b981", "#f59e0b", "#ef4444", "#8b5cf6", "#06b6d4", "#ec4899", "#84cc16",
];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    #[serde(default)]
    options: Value,
    #[serde(default)]
    data: DataInput,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DataInput {
    #[serde(default)]
    query_context: Option<QueryContext>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueryContext {
    #[serde(default)]
    sql: String,
    #[serde(default)]
    result: Option<QueryResultInput>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueryResultInput {
    #[serde(default)]
    columns: Vec<ColumnMeta>,
    #[serde(default)]
    rows: Vec<Vec<Value>>,
    #[serde(default)]
    total_rows: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ColumnMeta {
    name: String,
    #[serde(default)]
    data_type: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChartSeries {
    name: String,
    values: Vec<Option<f64>>,
    color: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChartPayload {
    chart_type: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    subtitle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    x_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    y_label: Option<String>,
    categories: Vec<String>,
    series: Vec<ChartSeries>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ReportItem {
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    badge: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    meta: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    share: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ReportSection {
    title: String,
    items: Vec<ReportItem>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum ExtView {
    Chart {
        label: String,
        chart: ChartPayload,
    },
    Report {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        summary: Option<String>,
        sections: Vec<ReportSection>,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExtExport {
    label: String,
    file_name: String,
    ext: String,
    content: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Response {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    subtitle: Option<String>,
    views: Vec<ExtView>,
    exports: Vec<ExtExport>,
}

fn cell_text(v: &Value) -> String {
    match v {
        Value::Object(map) => match map.get("type").and_then(Value::as_str) {
            Some("null") => String::new(),
            Some("bytes") => "<bytes>".into(),
            _ => match map.get("value") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Number(n)) => n.to_string(),
                Some(Value::Bool(b)) => b.to_string(),
                _ => String::new(),
            },
        },
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

fn cell_num(v: &Value) -> Option<f64> {
    match v {
        Value::Object(map) => match map.get("type").and_then(Value::as_str) {
            Some("null") | Some("bytes") | Some("bool") => None,
            Some("int") | Some("float") => map.get("value").and_then(Value::as_f64).filter(|n| n.is_finite()),
            _ => map
                .get("value")
                .and_then(|val| val.as_f64().or_else(|| val.as_str().and_then(parse_num_str)))
                .filter(|n| n.is_finite()),
        },
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite()),
        Value::String(s) => parse_num_str(s),
        _ => None,
    }
}

fn parse_num_str(raw: &str) -> Option<f64> {
    let s = raw.trim();
    if s.is_empty() || s.len() > 36 {
        return None;
    }
    let unsigned = s.strip_prefix('-').or_else(|| s.strip_prefix('+')).unwrap_or(s);
    if unsigned.is_empty() {
        return None;
    }
    let (mantissa, exp_opt) = match unsigned.find(['e', 'E']) {
        Some(idx) => (&unsigned[..idx], Some(&unsigned[idx + 1..])),
        None => (unsigned, None),
    };
    if mantissa.is_empty() {
        return None;
    }
    if let Some(exp) = exp_opt {
        let exp_digits = exp.strip_prefix('-').or_else(|| exp.strip_prefix('+')).unwrap_or(exp);
        if exp_digits.is_empty() || !exp_digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
    }
    let (int_part, frac_opt) = match mantissa.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (mantissa, None),
    };
    if int_part.is_empty() && frac_opt.is_none_or(str::is_empty) {
        return None;
    }
    if let Some(frac) = frac_opt {
        if frac.is_empty() || !frac.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
    }
    if int_part.contains(',') {
        if exp_opt.is_some() {
            return None;
        }
        let mut groups = int_part.split(',');
        let first = groups.next()?;
        if first.is_empty() || first.len() > 3 || first.starts_with('0') || !first.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        for g in groups {
            if g.len() != 3 || !g.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
        }
    } else if !int_part.is_empty() {
        if !int_part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        // Reject leading-zero integer codes like "0012" or "02138".
        if int_part.len() > 1 && int_part.starts_with('0') {
            return None;
        }
    }
    let cleaned = if int_part.contains(',') { s.replace(',', "") } else { s.to_string() };
    cleaned.parse::<f64>().ok().filter(|n| n.is_finite())
}

fn looks_numeric_type(dt: &str) -> bool {
    let up = dt.trim().to_uppercase();
    let base = up.split('(').next().unwrap_or(&up).trim();
    let first = base.split_whitespace().next().unwrap_or("");
    matches!(
        first,
        "INT"
            | "INTEGER"
            | "TINYINT"
            | "SMALLINT"
            | "MEDIUMINT"
            | "BIGINT"
            | "INT2"
            | "INT4"
            | "INT8"
            | "INT16"
            | "INT32"
            | "INT64"
            | "SERIAL"
            | "SMALLSERIAL"
            | "BIGSERIAL"
            | "REAL"
            | "MONEY"
            | "SMALLMONEY"
    ) || first.starts_with("NUM")
        || first.starts_with("DEC")
        || first.starts_with("FLOAT")
        || first.starts_with("DOUBLE")
        || base.starts_with("BINARY_FLOAT")
        || base.starts_with("BINARY_DOUBLE")
}

fn looks_date_label(s: &str) -> bool {
    let t = s.trim();
    if t.len() >= 7 && t.len() <= 20 {
        let b = t.as_bytes();
        // YYYY-MM or YYYY/MM or YYYY-MM-DD
        if b.len() >= 7
            && b[0..4].iter().all(u8::is_ascii_digit)
            && (b[4] == b'-' || b[4] == b'/')
            && b[5..7].iter().all(u8::is_ascii_digit)
        {
            return true;
        }
    }
    false
}

fn looks_id_col(name: &str) -> bool {
    let up = name.to_uppercase();
    up == "ID" || up.ends_with("_ID") || up == "RN" || up == "ROWNUM"
}

fn format_compact(v: f64) -> String {
    let abs = v.abs();
    if abs >= 1e9 {
        format!("{:.1}B", v / 1e9)
    } else if abs >= 1e6 {
        format!("{:.1}M", v / 1e6)
    } else if abs >= 1e4 {
        format!("{:.1}K", v / 1e3)
    } else if (v - v.round()).abs() < 1e-9 && abs < 1e12 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.2}")
    }
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn truncate_chars(s: &str, max: usize) -> String {
    let mut chars = s.chars();
    let taken: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        let head: String = taken.chars().take(max.saturating_sub(1)).collect();
        format!("{head}…")
    } else {
        taken
    }
}

fn pick_columns(
    cols: &[ColumnMeta],
    rows: &[Vec<Value>],
    label_opt: Option<&str>,
    values_opt: Option<&str>,
) -> Result<(Option<usize>, Vec<usize>), String> {
    let sample = &rows[..rows.len().min(200)];
    let mut is_numeric = vec![false; cols.len()];
    for (ci, col) in cols.iter().enumerate() {
        let mut non_empty = 0usize;
        let mut numeric = 0usize;
        for row in sample {
            if let Some(v) = row.get(ci) {
                let txt = cell_text(v);
                if !txt.trim().is_empty() {
                    non_empty += 1;
                    if cell_num(v).is_some() {
                        numeric += 1;
                    }
                }
            }
        }
        is_numeric[ci] = if non_empty > 0 {
            numeric * 10 >= non_empty * 8
        } else {
            looks_numeric_type(&col.data_type)
        };
    }

    let find_col = |name: &str| {
        cols.iter()
            .position(|c| c.name.eq_ignore_ascii_case(name.trim()))
    };

    let label_idx = if let Some(req_lbl) = label_opt.map(str::trim).filter(|s| !s.is_empty()) {
        Some(find_col(req_lbl).ok_or_else(|| format!("未找到指定的分类列「{req_lbl}」"))?)
    } else {
        is_numeric
            .iter()
            .position(|&num| !num)
            .or_else(|| if cols.len() >= 2 { Some(0) } else { None })
    };

    let value_indices = if let Some(req_vals) = values_opt.map(str::trim).filter(|s| !s.is_empty()) {
        let mut list = Vec::new();
        for part in req_vals.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let idx = find_col(part).ok_or_else(|| format!("未找到指定的数值列「{part}」"))?;
            if !list.contains(&idx) {
                list.push(idx);
            }
        }
        list
    } else {
        let mut non_id = Vec::new();
        let mut id_fallback = Vec::new();
        for (ci, &num) in is_numeric.iter().enumerate() {
            if !num || Some(ci) == label_idx {
                continue;
            }
            if looks_id_col(&cols[ci].name) {
                id_fallback.push(ci);
            } else {
                non_id.push(ci);
            }
        }
        let mut chosen = if !non_id.is_empty() { non_id } else { id_fallback };
        chosen.truncate(4);
        chosen
    };

    if value_indices.is_empty() {
        return Err("当前查询结果中没有可用于绘图的数值列（请在 SQL 中包含 COUNT / SUM / 金额等数值列，或在选项中指定数值列名）。".into());
    }
    Ok((label_idx, value_indices))
}

fn choose_chart_type(requested: &str, categories: &[String], series: &[ChartSeries]) -> String {
    if matches!(requested, "bar" | "hbar" | "line" | "pie") {
        return requested.to_string();
    }
    let date_hits = categories.iter().filter(|c| looks_date_label(c)).count();
    if categories.len() >= 3 && date_hits * 10 >= categories.len() * 6 {
        return "line".into();
    }
    let all_positive = series
        .first()
        .is_some_and(|s| s.values.iter().all(|v| v.unwrap_or(0.0) >= 0.0) && s.values.iter().any(|v| v.unwrap_or(0.0) > 0.0));
    if series.len() == 1 && categories.len() >= 2 && categories.len() <= 7 && all_positive {
        return "pie".into();
    }
    let max_len = categories.iter().map(|c| c.chars().count()).max().unwrap_or(0);
    if max_len > 10 || categories.len() > 12 {
        return "hbar".into();
    }
    "bar".into()
}

fn render_svg(chart: &ChartPayload) -> String {
    let w = 920.0_f64;
    let h = 520.0_f64;
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" style="font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;background:#ffffff">"##
    );
    svg.push_str(&format!(
        r##"<rect x="0" y="0" width="{w}" height="{h}" fill="#ffffff"/><text x="28" y="34" font-size="17" font-weight="600" fill="#0f172a">{}</text>"##,
        escape_xml(&chart.title)
    ));
    let mut top = 56.0_f64;
    if let Some(sub) = &chart.subtitle {
        svg.push_str(&format!(
            r##"<text x="28" y="54" font-size="12" fill="#64748b">{}</text>"##,
            escape_xml(sub)
        ));
        top = 74.0;
    }

    if chart.chart_type != "pie" && chart.series.len() > 1 {
        let mut lx = 28.0_f64;
        for s in &chart.series {
            svg.push_str(&format!(
                r##"<rect x="{lx:.1}" y="{:.1}" width="10" height="10" rx="2" fill="{}"/><text x="{:.1}" y="{:.1}" font-size="11" fill="#334155">{}</text>"##,
                top - 8.0,
                s.color,
                lx + 15.0,
                top + 1.0,
                escape_xml(&truncate_chars(&s.name, 20))
            ));
            lx += (36.0 + (s.name.chars().count().min(20) as f64) * 7.5).min(165.0);
        }
        top += 22.0;
    }

    let cats = &chart.categories;
    let series = &chart.series;
    let all_vals: Vec<f64> = series.iter().flat_map(|s| s.values.iter().flatten().copied()).collect();
    let max_val = all_vals.iter().copied().fold(0.0_f64, f64::max);
    let min_val = all_vals.iter().copied().fold(0.0_f64, f64::min);
    let span = (max_val - min_val).max(1e-9);

    match chart.chart_type.as_str() {
        "pie" => {
            let vals: Vec<f64> = series[0].values.iter().map(|v| v.unwrap_or(0.0).max(0.0)).collect();
            let total: f64 = vals.iter().sum();
            if total > 0.0 {
                let cx = 290.0_f64;
                let cy = top + (h - top - 24.0) / 2.0;
                let outer_r = ((h - top - 40.0) * 0.44).clamp(60.0, 175.0);
                let inner_r = outer_r * 0.55;
                let mut ang = -PI / 2.0;
                for (i, &v) in vals.iter().enumerate() {
                    if v <= 0.0 {
                        continue;
                    }
                    let sweep = (v / total) * PI * 2.0;
                    let end = ang + sweep;
                    let color = PALETTE[i % PALETTE.len()];
                    if (sweep - PI * 2.0).abs() < 1e-6 {
                        svg.push_str(&format!(
                            r##"<circle cx="{cx:.1}" cy="{cy:.1}" r="{:.1}" fill="none" stroke="{color}" stroke-width="{:.1}"/>"##,
                            (outer_r + inner_r) / 2.0,
                            outer_r - inner_r
                        ));
                    } else {
                        let large = if sweep > PI { 1 } else { 0 };
                        let (x1, y1) = (cx + outer_r * ang.cos(), cy + outer_r * ang.sin());
                        let (x2, y2) = (cx + outer_r * end.cos(), cy + outer_r * end.sin());
                        let (x3, y3) = (cx + inner_r * end.cos(), cy + inner_r * end.sin());
                        let (x4, y4) = (cx + inner_r * ang.cos(), cy + inner_r * ang.sin());
                        svg.push_str(&format!(
                            r##"<path d="M {x1:.1} {y1:.1} A {outer_r:.1} {outer_r:.1} 0 {large} 1 {x2:.1} {y2:.1} L {x3:.1} {y3:.1} A {inner_r:.1} {inner_r:.1} 0 {large} 0 {x4:.1} {y4:.1} Z" fill="{color}" stroke="#ffffff" stroke-width="2"><title>{}: {} ({:.1}%)</title></path>"##,
                            escape_xml(&cats[i]),
                            format_compact(v),
                            v / total * 100.0
                        ));
                    }
                    ang = end;
                }
                svg.push_str(&format!(
                    r##"<text x="{cx:.1}" y="{:.1}" text-anchor="middle" font-size="12" fill="#64748b">总计</text><text x="{cx:.1}" y="{:.1}" text-anchor="middle" font-size="20" font-weight="700" fill="#0f172a">{}</text>"##,
                    cy - 8.0,
                    cy + 16.0,
                    format_compact(total)
                ));
                let mut ly = top + 24.0;
                for (i, cat) in cats.iter().enumerate() {
                    if ly > h - 22.0 {
                        break;
                    }
                    let color = PALETTE[i % PALETTE.len()];
                    let pct = vals[i] / total * 100.0;
                    svg.push_str(&format!(
                        r##"<rect x="540" y="{:.1}" width="10" height="10" rx="2" fill="{color}"/><text x="558" y="{:.1}" font-size="12" fill="#1e293b">{}</text><text x="890" y="{:.1}" text-anchor="end" font-size="12" font-family="ui-monospace,monospace" fill="#475569">{} ({pct:.1}%)</text>"##,
                        ly - 9.0,
                        ly,
                        escape_xml(&truncate_chars(cat, 22)),
                        ly,
                        format_compact(vals[i])
                    ));
                    ly += 25.0;
                }
            } else {
                let cx = w / 2.0;
                let cy = top + (h - top - 24.0) / 2.0;
                svg.push_str(&format!(
                    r##"<text x="{cx:.1}" y="{cy:.1}" text-anchor="middle" dominant-baseline="middle" font-size="14" fill="#64748b">当前数据不含正数值，无法绘制饼图</text>"##
                ));
            }
        }
        "hbar" => {
            let pad_l = 160.0_f64;
            let pad_r = 76.0_f64;
            let pad_b = 36.0_f64;
            let plot_w = w - pad_l - pad_r;
            let plot_h = h - top - pad_b;
            let ticks = 4usize;
            for t in 0..=ticks {
                let val = min_val + span * (t as f64) / (ticks as f64);
                let x = pad_l + plot_w * (t as f64) / (ticks as f64);
                let stroke = if t == 0 { "#cbd5e1" } else { "#e2e8f0" };
                svg.push_str(&format!(
                    r##"<line x1="{x:.1}" y1="{top:.1}" x2="{x:.1}" y2="{:.1}" stroke="{stroke}" stroke-width="1"/><text x="{x:.1}" y="{:.1}" text-anchor="middle" font-size="11" fill="#64748b">{}</text>"##,
                    top + plot_h,
                    top + plot_h + 18.0,
                    format_compact(val)
                ));
            }
            let zero_x = pad_l + ((0.0 - min_val) / span) * plot_w;
            if min_val < 0.0 && max_val > 0.0 {
                svg.push_str(&format!(
                    r##"<line x1="{zero_x:.1}" y1="{top:.1}" x2="{zero_x:.1}" y2="{:.1}" stroke="#94a3b8" stroke-width="1.5"/>"##,
                    top + plot_h
                ));
            }
            let row_h = plot_h / (cats.len().max(1) as f64);
            let group_h = (row_h * 0.72).clamp(6.0, 32.0);
            let bar_h = (group_h / (series.len().max(1) as f64)).max(3.0);
            for (i, cat) in cats.iter().enumerate() {
                let ry = top + (i as f64) * row_h;
                svg.push_str(&format!(
                    r##"<text x="{:.1}" y="{:.1}" text-anchor="end" dominant-baseline="middle" font-size="12" fill="#1e293b">{}</text>"##,
                    pad_l - 10.0,
                    ry + row_h / 2.0,
                    escape_xml(&truncate_chars(cat, 20))
                ));
                let y0 = ry + (row_h - group_h) / 2.0;
                for (si, s) in series.iter().enumerate() {
                    if let Some(v) = s.values[i] {
                        let xv = pad_l + ((v - min_val) / span) * plot_w;
                        let bx = zero_x.min(xv);
                        let bw = (xv - zero_x).abs().max(2.0);
                        let by = y0 + (si as f64) * bar_h;
                        svg.push_str(&format!(
                            r##"<rect x="{bx:.1}" y="{by:.1}" width="{bw:.1}" height="{:.1}" rx="2" fill="{}"><title>{} · {}: {}</title></rect>"##,
                            (bar_h - 1.0).max(2.0),
                            s.color,
                            escape_xml(cat),
                            escape_xml(&s.name),
                            format_compact(v)
                        ));
                        if series.len() == 1 && row_h >= 16.0 {
                            if v < 0.0 {
                                svg.push_str(&format!(
                                    r##"<text x="{:.1}" y="{:.1}" text-anchor="end" dominant-baseline="middle" font-size="11" font-family="ui-monospace,monospace" fill="#475569">{}</text>"##,
                                    bx - 6.0,
                                    by + bar_h / 2.0,
                                    format_compact(v)
                                ));
                            } else {
                                svg.push_str(&format!(
                                    r##"<text x="{:.1}" y="{:.1}" dominant-baseline="middle" font-size="11" font-family="ui-monospace,monospace" fill="#475569">{}</text>"##,
                                    bx + bw + 6.0,
                                    by + bar_h / 2.0,
                                    format_compact(v)
                                ));
                            }
                        }
                    }
                }
            }
        }
        _ => {
            let pad_l = 72.0_f64;
            let pad_r = 28.0_f64;
            let pad_b = 54.0_f64;
            let plot_w = w - pad_l - pad_r;
            let plot_h = h - top - pad_b;
            let ticks = 4usize;
            for t in 0..=ticks {
                let val = min_val + span * (t as f64) / (ticks as f64);
                let y = top + plot_h - plot_h * (t as f64) / (ticks as f64);
                let stroke = if t == 0 { "#cbd5e1" } else { "#e2e8f0" };
                svg.push_str(&format!(
                    r##"<line x1="{pad_l:.1}" y1="{y:.1}" x2="{:.1}" y2="{y:.1}" stroke="{stroke}" stroke-width="1"/><text x="{:.1}" y="{:.1}" text-anchor="end" dominant-baseline="middle" font-size="11" fill="#64748b">{}</text>"##,
                    pad_l + plot_w,
                    pad_l - 10.0,
                    y,
                    format_compact(val)
                ));
            }
            let slot_w = plot_w / (cats.len().max(1) as f64);
            let zero_y = top + plot_h - ((0.0 - min_val) / span) * plot_h;
            if min_val < 0.0 && max_val > 0.0 {
                svg.push_str(&format!(
                    r##"<line x1="{pad_l:.1}" y1="{zero_y:.1}" x2="{:.1}" y2="{zero_y:.1}" stroke="#94a3b8" stroke-width="1.5"/>"##,
                    pad_l + plot_w
                ));
            }
            if chart.chart_type == "bar" {
                let group_w = (slot_w * 0.72).clamp(6.0, 48.0);
                let bar_w = (group_w / (series.len().max(1) as f64)).max(3.0);
                for (i, cat) in cats.iter().enumerate() {
                    let gx = pad_l + (i as f64) * slot_w + (slot_w - group_w) / 2.0;
                    for (si, s) in series.iter().enumerate() {
                        if let Some(v) = s.values[i] {
                            let yv = top + plot_h - ((v - min_val) / span) * plot_h;
                            let by = zero_y.min(yv);
                            let bh = (zero_y - yv).abs().max(2.0);
                            let bx = gx + (si as f64) * bar_w;
                            svg.push_str(&format!(
                                r##"<rect x="{bx:.1}" y="{by:.1}" width="{:.1}" height="{bh:.1}" rx="2" fill="{}"><title>{} · {}: {}</title></rect>"##,
                                (bar_w - 1.0).max(2.0),
                                s.color,
                                escape_xml(cat),
                                escape_xml(&s.name),
                                format_compact(v)
                            ));
                            if series.len() == 1 && cats.len() <= 20 {
                                let label_y = if v < 0.0 { by + bh + 12.0 } else { by - 5.0 };
                                svg.push_str(&format!(
                                    r##"<text x="{:.1}" y="{label_y:.1}" text-anchor="middle" font-size="10" font-family="ui-monospace,monospace" fill="#475569">{}</text>"##,
                                    bx + bar_w / 2.0,
                                    format_compact(v)
                                ));
                            }
                        }
                    }
                }
            } else {
                for s in series {
                    let mut pts = Vec::new();
                    for (i, ov) in s.values.iter().enumerate() {
                        if let Some(v) = ov {
                            let x = pad_l + (i as f64) * slot_w + slot_w / 2.0;
                            let y = top + plot_h - ((v - min_val) / span) * plot_h;
                            pts.push((x, y, i, *v));
                        }
                    }
                    if !pts.is_empty() {
                        let d: String = pts
                            .iter()
                            .enumerate()
                            .map(|(k, (x, y, _, _))| if k == 0 { format!("M {x:.1} {y:.1}") } else { format!("L {x:.1} {y:.1}") })
                            .collect::<Vec<_>>()
                            .join(" ");
                        svg.push_str(&format!(
                            r##"<path d="{d}" fill="none" stroke="{}" stroke-width="2.2" stroke-linejoin="round"/>"##,
                            s.color
                        ));
                        for (x, y, i, v) in pts {
                            svg.push_str(&format!(
                                r##"<circle cx="{x:.1}" cy="{y:.1}" r="3.5" fill="{}"><title>{} · {}: {}</title></circle>"##,
                                s.color,
                                escape_xml(&cats[i]),
                                escape_xml(&s.name),
                                format_compact(v)
                            ));
                        }
                    }
                }
            }
            let step = (((cats.len() as f64) * 66.0) / plot_w).ceil().max(1.0) as usize;
            for (i, cat) in cats.iter().enumerate() {
                if i % step != 0 && i != cats.len() - 1 {
                    continue;
                }
                let x = pad_l + (i as f64) * slot_w + slot_w / 2.0;
                svg.push_str(&format!(
                    r##"<text x="{x:.1}" y="{:.1}" text-anchor="middle" font-size="11" fill="#475569">{}</text>"##,
                    top + plot_h + 20.0,
                    escape_xml(&truncate_chars(cat, 12))
                ));
            }
        }
    }

    svg.push_str("</svg>");
    svg
}

fn render_html_report(chart: &ChartPayload, svg: &str, sql: &str) -> String {
    let mut headers = format!("<th>{}</th>", escape_xml(chart.x_label.as_deref().unwrap_or("分类")));
    for s in &chart.series {
        headers.push_str(&format!("<th>{}</th>", escape_xml(&s.name)));
    }
    let mut rows_html = String::new();
    for (i, cat) in chart.categories.iter().enumerate() {
        rows_html.push_str(&format!("<tr><td>{}</td>", escape_xml(cat)));
        for s in &chart.series {
            let txt = s.values[i].map(format_compact).unwrap_or_else(|| "NULL".into());
            rows_html.push_str(&format!("<td class=\"num\">{}</td>", escape_xml(&txt)));
        }
        rows_html.push_str("</tr>");
    }
    format!(
        r##"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8"/>
<title>{title}</title>
<style>
body{{margin:0;padding:24px;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;background:#f8fafc;color:#0f172a}}
.wrap{{max-width:980px;margin:0 auto;display:flex;flex-direction:column;gap:18px}}
.card{{background:#fff;border:1px solid #e2e8f0;border-radius:10px;padding:18px;box-shadow:0 1px 2px rgba(15,23,42,.04)}}
svg{{max-width:100%;height:auto;display:block}}
pre{{background:#f1f5f9;padding:12px;border-radius:8px;overflow:auto;font-size:12px;margin:0}}
input{{width:260px;padding:6px 10px;border:1px solid #cbd5e1;border-radius:6px;font-size:13px;margin-bottom:10px}}
table{{width:100%;border-collapse:collapse;font-size:13px}}
th,td{{padding:7px 10px;border-bottom:1px solid #e2e8f0;text-align:left}}
th{{background:#f8fafc;color:#475569;font-weight:600}}
td.num{{font-family:ui-monospace,monospace;text-align:right}}
</style>
</head>
<body>
<div class="wrap">
  <div class="card">{svg}</div>
  <div class="card">
    <input id="q" placeholder="筛选分类…" oninput="const v=this.value.toLowerCase();for(const r of document.querySelectorAll('tbody tr'))r.style.display=r.textContent.toLowerCase().includes(v)?'':'none'"/>
    <table><thead><tr>{headers}</tr></thead><tbody>{rows_html}</tbody></table>
  </div>
  {sql_block}
</div>
</body>
</html>"##,
        title = escape_xml(&chart.title),
        svg = svg,
        headers = headers,
        rows_html = rows_html,
        sql_block = if sql.trim().is_empty() {
            String::new()
        } else {
            format!(r##"<div class="card"><pre>{}</pre></div>"##, escape_xml(sql.trim()))
        }
    )
}

fn handle(req: Request) -> Response {
    let Some(ctx) = req.data.query_context else {
        return Response {
            ok: false,
            error: Some("未收到查询结果上下文，请先运行一条返回数据的 SQL 查询后再调用图表扩展。".into()),
            title: "查询结果图表".into(),
            subtitle: None,
            views: vec![],
            exports: vec![],
        };
    };
    let Some(result) = ctx.result.filter(|r| !r.columns.is_empty() && !r.rows.is_empty()) else {
        return Response {
            ok: false,
            error: Some("当前查询没有可供绘图的数据行，请先运行一条返回至少 1 行数据的 SELECT 查询。".into()),
            title: "查询结果图表".into(),
            subtitle: None,
            views: vec![],
            exports: vec![],
        };
    };

    let chart_opt = req.options.get("chartType").and_then(Value::as_str).unwrap_or("auto");
    let sort_opt = req.options.get("sortOrder").and_then(Value::as_str).unwrap_or("none");
    let top_n = req
        .options
        .get("topN")
        .and_then(|v| v.as_str().and_then(|s| s.parse::<usize>().ok()).or_else(|| v.as_u64().map(|n| n as usize)))
        .unwrap_or(20)
        .clamp(3, 200);
    let label_opt = req.options.get("labelColumn").and_then(Value::as_str);
    let values_opt = req.options.get("valueColumns").and_then(Value::as_str);

    let (label_idx, value_indices) = match pick_columns(&result.columns, &result.rows, label_opt, values_opt) {
        Ok(pair) => pair,
        Err(msg) => {
            return Response {
                ok: false,
                error: Some(msg),
                title: "查询结果图表".into(),
                subtitle: None,
                views: vec![],
                exports: vec![],
            };
        }
    };

    let mut records: Vec<(String, Vec<Option<f64>>)> = result
        .rows
        .iter()
        .enumerate()
        .map(|(r_idx, row)| {
            let lbl = match label_idx.and_then(|ci| row.get(ci)) {
                Some(v) => {
                    let t = cell_text(v).trim().to_string();
                    if t.is_empty() { "NULL".into() } else { t }
                }
                None => format!("#{}", r_idx + 1),
            };
            let vals: Vec<Option<f64>> = value_indices
                .iter()
                .map(|&ci| row.get(ci).and_then(cell_num))
                .collect();
            (lbl, vals)
        })
        .collect();

    if sort_opt == "desc" {
        records.sort_by(|a, b| {
            b.1[0]
                .unwrap_or(f64::NEG_INFINITY)
                .partial_cmp(&a.1[0].unwrap_or(f64::NEG_INFINITY))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    } else if sort_opt == "asc" {
        records.sort_by(|a, b| {
            a.1[0]
                .unwrap_or(f64::INFINITY)
                .partial_cmp(&b.1[0].unwrap_or(f64::INFINITY))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }

    let original_count = records.len();

    // Compute true summary statistics on the FULL records list BEFORE Top-N bucketing/truncation.
    let mut stat_items = Vec::new();
    for (si, &ci) in value_indices.iter().enumerate() {
        let valid: Vec<(usize, f64)> = records
            .iter()
            .enumerate()
            .filter_map(|(i, (_, vals))| vals[si].map(|n| (i, n)))
            .collect();
        if valid.is_empty() {
            continue;
        }
        let sum: f64 = valid.iter().map(|(_, v)| *v).sum();
        let avg = sum / (valid.len() as f64);
        let (max_i, max_v) = valid.iter().copied().max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)).unwrap();
        let (min_i, min_v) = valid.iter().copied().min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)).unwrap();
        stat_items.push(ReportItem {
            title: result.columns[ci].name.clone(),
            badge: Some(format!("总计 {}", format_compact(sum))),
            tone: Some("signal".into()),
            detail: Some(format!(
                "均值 {} · 最大 {} ({}) · 最小 {} ({})",
                format_compact(avg),
                format_compact(max_v),
                records[max_i].0,
                format_compact(min_v),
                records[min_i].0
            )),
            meta: Some(format!("{} 个有效数据点", valid.len())),
            share: None,
        });
    }

    // Decide chart_type BEFORE overflow handling so line charts do not sum tail points into a fake "其他" spike.
    let full_categories: Vec<String> = records.iter().map(|(l, _)| l.clone()).collect();
    let full_series: Vec<ChartSeries> = value_indices
        .iter()
        .enumerate()
        .map(|(si, &ci)| ChartSeries {
            name: result.columns[ci].name.clone(),
            values: records.iter().map(|(_, vals)| vals[si]).collect(),
            color: PALETTE[si % PALETTE.len()].into(),
        })
        .collect();
    let chart_type = choose_chart_type(chart_opt, &full_categories, &full_series);

    if records.len() > top_n {
        if chart_type == "line" {
            records.truncate(top_n);
        } else {
            let rest = records.split_off(top_n);
            let mut sums = vec![0.0_f64; value_indices.len()];
            let mut has_any = vec![false; value_indices.len()];
            for (_, vals) in &rest {
                for (k, ov) in vals.iter().enumerate() {
                    if let Some(v) = ov {
                        sums[k] += v;
                        has_any[k] = true;
                    }
                }
            }
            let other_vals: Vec<Option<f64>> = sums
                .into_iter()
                .zip(has_any)
                .map(|(s, ok)| if ok { Some(s) } else { None })
                .collect();
            records.push((format!("其他 ({} 项)", rest.len()), other_vals));
        }
    }

    let categories: Vec<String> = records.iter().map(|(l, _)| l.clone()).collect();
    let series: Vec<ChartSeries> = value_indices
        .iter()
        .enumerate()
        .map(|(si, &ci)| ChartSeries {
            name: result.columns[ci].name.clone(),
            values: records.iter().map(|(_, vals)| vals[si]).collect(),
            color: PALETTE[si % PALETTE.len()].into(),
        })
        .collect();

    let x_name = label_idx.map(|ci| result.columns[ci].name.clone()).unwrap_or_else(|| "行号".into());
    let y_names: Vec<&str> = series.iter().map(|s| s.name.as_str()).collect();
    let title = format!("{} 按 {} 分布", y_names.join(" / "), x_name);
    let type_cn = match chart_type.as_str() {
        "hbar" => "横向条形图",
        "line" => "折线图",
        "pie" => "环形占比图",
        _ => "柱状图",
    };
    let mut notes = Vec::new();
    if let Some(total) = result.total_rows.filter(|&t| t > original_count) {
        notes.push(format!("基于前 {original_count}/{total} 行样本"));
    }
    if original_count > top_n {
        if chart_type == "line" {
            notes.push(format!("仅展示前 {top_n} 个数据点"));
        } else {
            notes.push(format!("展示前 {top_n} 项并汇总其余"));
        }
    }
    let subtitle = if notes.is_empty() {
        format!("{type_cn} · 共 {original_count} 行")
    } else {
        format!("{type_cn} · 共 {original_count} 行（{}）", notes.join("；"))
    };

    let payload = ChartPayload {
        chart_type: chart_type.clone(),
        title: title.clone(),
        subtitle: Some(subtitle.clone()),
        x_label: Some(x_name),
        y_label: Some(y_names.join(", ")),
        categories: categories.clone(),
        series,
    };

    let svg = render_svg(&payload);
    let html = render_html_report(&payload, &svg, &ctx.sql);

    // Build summary report view
    let mut sections = Vec::new();
    sections.push(ReportSection { title: "指标统计摘要".into(), items: stat_items });

    if let Some(first) = payload.series.first() {
        let max_abs = first.values.iter().flatten().map(|v| v.abs()).fold(0.0_f64, f64::max).max(1e-9);
        let sum_pos: f64 = first.values.iter().flatten().map(|v| v.max(0.0)).sum();
        let items: Vec<ReportItem> = categories
            .iter()
            .enumerate()
            .map(|(i, cat)| {
                let v = first.values[i];
                let pct = v.filter(|_| sum_pos > 0.0).map(|n| format!("{:.1}%", n.max(0.0) / sum_pos * 100.0));
                ReportItem {
                    title: cat.clone(),
                    badge: v.map(format_compact),
                    tone: Some("neutral".into()),
                    detail: None,
                    meta: pct,
                    share: v.map(|n| (n.abs() / max_abs).clamp(0.0, 1.0)),
                }
            })
            .collect();
        sections.push(ReportSection { title: format!("分类明细（{}）", first.name), items });
    }

    Response {
        ok: true,
        error: None,
        title,
        subtitle: Some(subtitle.clone()),
        views: vec![
            ExtView::Chart { label: format!("图表 ({type_cn})"), chart: payload },
            ExtView::Report { label: "数值摘要".into(), summary: Some(subtitle), sections },
        ],
        exports: vec![
            ExtExport {
                label: "导出矢量图表 (.svg)…".into(),
                file_name: "docklet-chart.svg".into(),
                ext: "svg".into(),
                content: svg,
            },
            ExtExport {
                label: "导出离线交互报表 (.html)…".into(),
                file_name: "docklet-chart-report.html".into(),
                ext: "html".into(),
                content: html,
            },
        ],
    }
}

fn main() {
    let mut input = String::new();
    if io::stdin().read_to_string(&mut input).is_err() {
        return;
    }
    let resp = match serde_json::from_str::<Request>(&input) {
        Ok(req) => handle(req),
        Err(e) => Response {
            ok: false,
            error: Some(format!("扩展输入 JSON 解析失败：{e}")),
            title: "查询结果图表".into(),
            subtitle: None,
            views: vec![],
            exports: vec![],
        },
    };
    let _ = serde_json::to_writer(io::stdout().lock(), &resp);
    let _ = io::stdout().write_all(b"\n");
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn auto_detects_line_chart_for_date_series_and_exports_svg_and_html() {
        let req: Request = serde_json::from_value(json!({
            "options": { "chartType": "auto", "topN": "20", "sortOrder": "none" },
            "data": {
                "queryContext": {
                    "sql": "SELECT month, revenue FROM monthly_sales",
                    "result": {
                        "columns": [
                            { "name": "month", "dataType": "VARCHAR" },
                            { "name": "revenue", "dataType": "NUMBER(12,2)" }
                        ],
                        "rows": [
                            [{ "type": "text", "value": "2026-01" }, { "type": "text", "value": "12500.50" }],
                            [{ "type": "text", "value": "2026-02" }, { "type": "text", "value": "18200" }],
                            [{ "type": "text", "value": "2026-03" }, { "type": "int", "value": 21400 }]
                        ]
                    }
                }
            }
        }))
        .unwrap();
        let resp = handle(req);
        assert!(resp.ok, "{:?}", resp.error);
        let ExtView::Chart { chart, .. } = &resp.views[0] else { panic!("expected chart view") };
        assert_eq!(chart.chart_type, "line");
        assert_eq!(chart.series[0].values, vec![Some(12500.5), Some(18200.0), Some(21400.0)]);
        assert!(resp.exports[0].content.starts_with("<svg"));
        assert!(resp.exports[0].content.ends_with("</svg>"));
        assert!(resp.exports[1].content.contains("<!doctype html>"));
    }

    #[test]
    fn aggregates_overflow_categories_into_other_and_handles_pie_and_hbar() {
        let rows: Vec<Value> = (1..=15)
            .map(|i| json!([{ "type": "text", "value": format!("Dept <{i}>") }, { "type": "int", "value": i * 10 }]))
            .collect();
        let req: Request = serde_json::from_value(json!({
            "options": { "chartType": "hbar", "topN": "5", "sortOrder": "desc" },
            "data": {
                "queryContext": {
                    "sql": "SELECT dept, total FROM stats",
                    "result": {
                        "columns": [
                            { "name": "dept", "dataType": "TEXT" },
                            { "name": "total", "dataType": "INTEGER" }
                        ],
                        "rows": rows
                    }
                }
            }
        }))
        .unwrap();
        let resp = handle(req);
        assert!(resp.ok);
        let ExtView::Chart { chart, .. } = &resp.views[0] else { panic!("expected chart view") };
        assert_eq!(chart.categories.len(), 6);
        assert_eq!(chart.categories[0], "Dept <15>");
        assert_eq!(chart.categories[5], "其他 (10 项)");
        assert_eq!(chart.series[0].values[5], Some(550.0));
        // XML escaping prevents broken SVG for `<15>`.
        assert!(resp.exports[0].content.contains("Dept &lt;15&gt;"));
    }

    #[test]
    fn auto_chooses_pie_for_small_positive_single_series() {
        let req: Request = serde_json::from_value(json!({
            "options": { "chartType": "auto" },
            "data": {
                "queryContext": {
                    "result": {
                        "columns": [
                            { "name": "status", "dataType": "TEXT" },
                            { "name": "cnt", "dataType": "INTEGER" }
                        ],
                        "rows": [
                            [{ "type": "text", "value": "成功" }, { "type": "int", "value": 80 }],
                            [{ "type": "text", "value": "失败" }, { "type": "int", "value": 15 }],
                            [{ "type": "text", "value": "取消" }, { "type": "int", "value": 5 }]
                        ]
                    }
                }
            }
        }))
        .unwrap();
        let resp = handle(req);
        assert!(resp.ok);
        let ExtView::Chart { chart, .. } = &resp.views[0] else { panic!("expected chart view") };
        assert_eq!(chart.chart_type, "pie");
        assert!(resp.exports[0].content.contains("<path d="));
    }

    #[test]
    fn parses_scientific_notation_rejects_leading_zeros_and_non_numeric_types() {
        assert_eq!(parse_num_str("1.5e-5"), Some(1.5e-5));
        assert_eq!(parse_num_str("3.2E-10"), Some(3.2e-10));
        assert_eq!(parse_num_str("0"), Some(0.0));
        assert_eq!(parse_num_str("0.5"), Some(0.5));
        assert_eq!(parse_num_str("-0.5"), Some(-0.5));
        assert_eq!(parse_num_str("0e0"), Some(0.0));
        assert_eq!(parse_num_str("1,234,567.89"), Some(1234567.89));

        assert_eq!(parse_num_str("0012"), None);
        assert_eq!(parse_num_str("02138"), None);
        assert_eq!(parse_num_str("2026-01-01"), None);
        assert_eq!(parse_num_str("2026-01"), None);
        assert_eq!(parse_num_str("1,2"), None);
        assert_eq!(parse_num_str(",100"), None);
        assert_eq!(parse_num_str("100,"), None);

        assert!(!looks_numeric_type("INTERVAL"));
        assert!(!looks_numeric_type("INTERVAL DAY TO SECOND"));
        assert!(!looks_numeric_type("POINT"));
        assert!(looks_numeric_type("INTEGER"));
        assert!(looks_numeric_type("BIGINT UNSIGNED"));
        assert!(looks_numeric_type("INT4"));
        assert!(looks_numeric_type("SERIAL"));
        assert!(looks_numeric_type("DECIMAL(10,2)"));
    }

    #[test]
    fn line_chart_with_30_points_avoids_other_spike_keeps_true_stats_and_shows_total_rows() {
        let rows: Vec<Value> = (1..=30)
            .map(|d| json!([{ "type": "text", "value": format!("2026-01-{d:02}") }, { "type": "int", "value": 10 }]))
            .collect();
        let req: Request = serde_json::from_value(json!({
            "options": { "chartType": "auto", "topN": "20", "sortOrder": "none" },
            "data": {
                "queryContext": {
                    "sql": "SELECT dt, val FROM daily",
                    "result": {
                        "totalRows": 500,
                        "columns": [
                            { "name": "dt", "dataType": "DATE" },
                            { "name": "val", "dataType": "INTEGER" }
                        ],
                        "rows": rows
                    }
                }
            }
        }))
        .unwrap();
        let resp = handle(req);
        assert!(resp.ok, "{:?}", resp.error);
        let ExtView::Chart { chart, .. } = &resp.views[0] else { panic!("expected chart view") };
        assert_eq!(chart.chart_type, "line");
        assert_eq!(chart.categories.len(), 20);
        assert!(!chart.categories.iter().any(|c| c.starts_with("其他")), "line chart must not bucket tail into 其他");
        assert!(chart.subtitle.as_deref().unwrap().contains("30/500"), "subtitle must mention totalRows sample cap: {:?}", chart.subtitle);

        let ExtView::Report { sections, .. } = &resp.views[1] else { panic!("expected report view") };
        let stat = &sections[0].items[0];
        assert_eq!(stat.badge.as_deref(), Some("总计 300"));
        let detail = stat.detail.as_deref().unwrap();
        assert!(detail.contains("均值 10") && detail.contains("最大 10"), "stats must reflect full 30 points: {detail}");
        assert_eq!(stat.meta.as_deref(), Some("30 个有效数据点"));
    }

    #[test]
    fn svg_handles_all_negative_pie_notice_and_negative_bar_labels_with_zero_baseline() {
        let pie_req: Request = serde_json::from_value(json!({
            "options": { "chartType": "pie" },
            "data": {
                "queryContext": {
                    "result": {
                        "columns": [
                            { "name": "item", "dataType": "TEXT" },
                            { "name": "delta", "dataType": "INTEGER" }
                        ],
                        "rows": [
                            [{ "type": "text", "value": "A" }, { "type": "int", "value": -10 }],
                            [{ "type": "text", "value": "B" }, { "type": "int", "value": -20 }]
                        ]
                    }
                }
            }
        }))
        .unwrap();
        let pie_resp = handle(pie_req);
        assert!(pie_resp.ok);
        assert!(pie_resp.exports[0].content.contains("当前数据不含正数值，无法绘制饼图"));

        // Mixed positive/negative bar & hbar must draw explicit zero baseline (#94a3b8) and proper negative label placement.
        for chart_type in ["bar", "hbar"] {
            let req: Request = serde_json::from_value(json!({
                "options": { "chartType": chart_type },
                "data": {
                    "queryContext": {
                        "result": {
                            "columns": [
                                { "name": "cat", "dataType": "TEXT" },
                                { "name": "pnl", "dataType": "INTEGER" }
                            ],
                            "rows": [
                                [{ "type": "text", "value": "Loss" }, { "type": "int", "value": -40 }],
                                [{ "type": "text", "value": "Gain" }, { "type": "int", "value": 60 }]
                            ]
                        }
                    }
                }
            }))
            .unwrap();
            let resp = handle(req);
            assert!(resp.ok);
            let svg = &resp.exports[0].content;
            assert!(svg.contains("stroke=\"#94a3b8\" stroke-width=\"1.5\""), "{chart_type}: missing zero baseline:\n{svg}");
            if chart_type == "hbar" {
                assert!(svg.contains("text-anchor=\"end\" dominant-baseline=\"middle\" font-size=\"11\" font-family=\"ui-monospace,monospace\" fill=\"#475569\">-40</text>"), "hbar negative label:\n{svg}");
            }
        }
    }
}
