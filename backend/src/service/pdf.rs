//! The payslip as PDF and a run as CSV. Arabic mirrors the page: every string is split into
//! direction runs and shaped; amounts are cells of their own, always left to right.

use std::{ops::Range, sync::Arc};

use harfrust::{Buffer, Direction, ShapeOptions, ShaperFont};
use krilla::{
    Document,
    geom::Point,
    page::PageSettings,
    surface::Surface,
    text::{Font, GlyphId, KrillaGlyph},
};
use unicode_bidi::{BidiInfo, Level};

use super::{Result, i18n};
use crate::model::{
    Locale,
    payroll::{PayKind, Payslip},
};

static REGULAR: &[u8] = include_bytes!("../../assets/IBMPlexSansArabic-Regular.ttf");
static BOLD: &[u8] = include_bytes!("../../assets/IBMPlexSansArabic-SemiBold.ttf");

/// A4 in points.
const WIDTH: f32 = 595.0;
const HEIGHT: f32 = 842.0;
const MARGIN: f32 = 48.0;
/// Lines on a page.
const ROWS: usize = 34;
const SIZE: f32 = 11.0;
/// The columns of a row with a value; a heading takes the whole width.
const VALUE_WIDTH: f32 = 200.0;
const LABEL_WIDTH: f32 = WIDTH - 2.0 * MARGIN - VALUE_WIDTH - 12.0;

/// `12,345.67`, or without the commas for a spreadsheet.
fn money(amount: i64, decimals: i16, commas: bool) -> String {
    let scale = 10_u64.pow(u32::from(decimals.unsigned_abs()));
    let (whole, rest) = (amount.unsigned_abs() / scale, amount.unsigned_abs() % scale);
    let mut digits = whole.to_string();
    if commas {
        let length = digits.len();
        for at in (1..length).rev().filter(|at| (length - at) % 3 == 0) {
            digits.insert(at, ',');
        }
    }
    let sign = if amount < 0 { "-" } else { "" };
    match decimals {
        0 => format!("{sign}{digits}"),
        _ => format!("{sign}{digits}.{rest:0width$}", width = decimals as usize),
    }
}

/// A cell that a spreadsheet would read as a formula gets a quote in front.
fn text_cell(text: &str) -> String {
    match text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        true => format!("'{text}"),
        false => text.to_owned(),
    }
}

/// Starts with a byte order mark, so that Arabic names open correctly in Excel.
pub fn csv(slips: &[Payslip]) -> Result<Vec<u8>> {
    let mut out = csv::Writer::from_writer("\u{feff}".as_bytes().to_vec());
    let failed = |error: csv::Error| anyhow::Error::new(error);
    out.write_record([
        "period",
        "employee",
        "position",
        "currency",
        "paid_days",
        "unpaid_days",
        "base",
        "gross",
        "deductions",
        "net",
    ])
    .map_err(failed)?;
    for p in slips {
        let s = &p.slip;
        let amount = |minor| money(minor, p.currency_decimals, false);
        let days = |half: i32| format!("{}", f64::from(half) / 2.0);
        out.write_record([
            p.period.clone(),
            text_cell(&s.employee_name),
            text_cell(s.position_title.as_deref().unwrap_or_default()),
            p.currency.clone(),
            days(s.paid_half_days),
            days(s.unpaid_half_days),
            amount(s.base_minor),
            amount(s.gross_minor),
            amount(s.deductions_minor),
            amount(s.net_minor),
        ])
        .map_err(failed)?;
    }
    Ok(out.into_inner().map_err(|e| anyhow::anyhow!("csv: {e}"))?)
}

/// Shapes one run of a single direction.
fn shape(face: &ShaperFont, text: &str, rtl: bool) -> Vec<KrillaGlyph> {
    let mut buffer = Buffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    buffer.set_direction(match rtl {
        true => Direction::RightToLeft,
        false => Direction::LeftToRight,
    });
    harfrust::shape(face, &mut buffer, ShapeOptions::default()).expect("direction is set");
    let em = face.units_per_em() as f32;
    let mut starts: Vec<usize> = buffer
        .glyph_infos()
        .iter()
        .map(|i| i.cluster as usize)
        .collect();
    starts.sort_unstable();
    starts.dedup();
    buffer
        .glyph_infos()
        .iter()
        .zip(buffer.glyph_positions())
        .map(|(i, p)| {
            let start = i.cluster as usize;
            let next = starts.iter().copied().find(|&s| s > start);
            KrillaGlyph::new(
                GlyphId::new(i.glyph_id),
                p.x_advance as f32 / em,
                p.x_offset as f32 / em,
                p.y_offset as f32 / em,
                p.y_advance as f32 / em,
                start..next.unwrap_or(text.len()),
                None,
            )
        })
        .collect()
}

/// The shaped runs of one line, from left to right, each with its text.
type Line = Vec<(Vec<KrillaGlyph>, String)>;

fn shape_line(face: &ShaperFont, bidi: &BidiInfo, line: Range<usize>) -> Line {
    let (levels, runs) = bidi.visual_runs(&bidi.paragraphs[0], line);
    runs.into_iter()
        .map(|run| {
            let rtl = levels[run.start].is_rtl();
            let text = &bidi.text[run];
            (shape(face, text, rtl), text.to_owned())
        })
        .collect()
}

fn advance(glyphs: &[KrillaGlyph]) -> f32 {
    glyphs.iter().map(|g| g.x_advance * SIZE).sum()
}

fn width(line: &Line) -> f32 {
    line.iter().map(|(glyphs, _)| advance(glyphs)).sum()
}

/// Shapes a text with mixed directions into lines no wider than `room`, broken between words,
/// and inside a word only when it is wider than that by itself.
fn wrap(face: &ShaperFont, text: &str, rtl: bool, room: f32) -> Vec<Line> {
    // One paragraph: line breaks and the like become spaces.
    let breaks = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
    let text = text.replace(breaks, " ");
    let level = if rtl { Level::rtl() } else { Level::ltr() };
    let bidi = BidiInfo::new(&text, Some(level));
    let fits = |line: Range<usize>| width(&shape_line(face, &bidi, line)) <= room;
    let mut lines = Vec::new();
    // The line being filled; empty while `end` is not past `start`.
    let (mut start, mut end, mut next) = (0, 0, 0);
    for word in text.split(' ') {
        let (from, to) = (next, next + word.len());
        next = to + 1;
        if word.is_empty() {
            continue;
        }
        if end > start && fits(start..to) {
            end = to;
            continue;
        }
        if end > start {
            lines.push(start..end);
        }
        start = from;
        if !fits(from..to) {
            for (at, c) in word.char_indices() {
                let at = from + at;
                if at > start && !fits(start..at + c.len_utf8()) {
                    lines.push(start..at);
                    start = at;
                }
            }
        }
        end = to;
    }
    if end > start {
        lines.push(start..end);
    }
    lines
        .into_iter()
        .map(|line| shape_line(face, &bidi, line))
        .collect()
}

/// Draws a line from `x`, or up to `x` when `ends` is set.
fn write(surface: &mut Surface, font: &Font, line: &Line, (x, y): (f32, f32), ends: bool) {
    let mut x = if ends { x - width(line) } else { x };
    for (glyphs, run) in line {
        let at = Point::from_xy(x, y);
        surface.draw_glyphs(at, glyphs, font.clone(), run, SIZE, false);
        x += advance(glyphs);
    }
}

/// A label, its value (empty for a heading) and whether it stands out.
type Row = (String, String, bool);

fn rows(company: &str, p: &Payslip, locale: Locale) -> Vec<Row> {
    let s = &p.slip;
    let arabic = matches!(locale, Locale::Ar);
    let t = |key: &str| i18n::t(locale, key).to_owned();
    let pick = |en: &str, ar: &Option<String>| match ar {
        Some(ar) if arabic => ar.clone(),
        _ => en.to_owned(),
    };
    let amount = |minor| money(minor, p.currency_decimals, true);
    let row = |label: String, value: String| (label, value, false);
    let head = |label: String| (label, String::new(), true);
    let mut rows = vec![
        head(company.to_owned()),
        row(t("payslip_title"), p.period.clone()),
        row(t("payslip_employee"), s.employee_name.clone()),
    ];
    if let Some(title) = &s.position_title {
        rows.push(row(
            t("payslip_position"),
            pick(title, &s.position_title_ar),
        ));
    }
    rows.push(row(t("payslip_currency"), p.currency.clone()));
    let days = |half: i32| format!("{}", f64::from(half) / 2.0);
    rows.push(row(t("payslip_paid_days"), days(s.paid_half_days)));
    rows.push(row(t("payslip_unpaid_days"), days(s.unpaid_half_days)));
    let (gross, taken) = (s.gross_minor, s.deductions_minor);
    for (heading, kind, total, sum) in [
        ("payslip_earnings", PayKind::Earning, "payslip_gross", gross),
        (
            "payslip_deductions",
            PayKind::Deduction,
            "payslip_total_deductions",
            taken,
        ),
    ] {
        rows.push(head(t(heading)));
        let of_kind = s.lines.iter().filter(|l| l.kind == kind);
        rows.extend(of_kind.map(|l| row(pick(&l.label, &l.label_ar), amount(l.amount_minor))));
        rows.push((t(total), amount(sum), true));
    }
    rows.push((t("payslip_net"), amount(s.net_minor), true));
    rows
}

/// The same input gives the same bytes: the file carries no date of its own.
pub fn payslip(company: &str, p: &Payslip, locale: Locale) -> Result<Vec<u8>> {
    let failed = || anyhow::anyhow!("the PDF font or page could not be made");
    let load = |bytes: &'static [u8]| Font::new(Arc::new(bytes.to_vec()).into(), 0);
    let regular = harfrust::Font::new(REGULAR, 0).ok_or_else(failed)?;
    let bold = harfrust::Font::new(BOLD, 0).ok_or_else(failed)?;
    let (regular_shaper, bold_shaper) = (ShaperFont::new(&regular), ShaperFont::new(&bold));
    let regular = load(REGULAR).ok_or_else(failed)?;
    let bold = load(BOLD).ok_or_else(failed)?;
    let rtl = matches!(locale, Locale::Ar);
    let (start, end) = match rtl {
        true => (WIDTH - MARGIN, MARGIN),
        false => (MARGIN, WIDTH - MARGIN),
    };
    // A row is as many lines as the longer of its label and value.
    let mut lines = Vec::new();
    for (label, value, strong) in rows(company, p, locale) {
        let (shaper, room) = (
            if strong {
                &bold_shaper
            } else {
                &regular_shaper
            },
            match value.is_empty() {
                true => WIDTH - 2.0 * MARGIN,
                false => LABEL_WIDTH,
            },
        );
        let mut label = wrap(shaper, &label, rtl, room).into_iter();
        let mut value = wrap(shaper, &value, false, VALUE_WIDTH).into_iter();
        loop {
            let (label, value) = (label.next(), value.next());
            if label.is_none() && value.is_none() {
                break;
            }
            lines.push((label, value, strong));
        }
    }
    let mut document = Document::new();
    for page_lines in lines.chunks(ROWS) {
        let size = PageSettings::from_wh(WIDTH, HEIGHT).ok_or_else(failed)?;
        let mut page = document.start_page_with(size);
        let mut surface = page.surface();
        for (i, (label, value, strong)) in page_lines.iter().enumerate() {
            let font = if *strong { &bold } else { &regular };
            let y = MARGIN + 16.0 + 21.0 * i as f32;
            if let Some(label) = label {
                write(&mut surface, font, label, (start, y), rtl);
            }
            if let Some(value) = value {
                write(&mut surface, font, value, (end, y), !rtl);
            }
        }
        surface.finish();
        page.finish();
    }
    Ok(document
        .finish()
        .map_err(|e| anyhow::anyhow!("pdf: {e:?}"))?)
}
