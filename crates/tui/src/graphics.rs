//! Bounded, transaction-local inline image validation and rendering plans.
use crate::{
    projection::{Begin, RowKey},
    screen::{self, VisibleBody},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{
    Deserialize, Deserializer,
    de::{self, SeqAccess, Visitor},
};
use sodashitsu_protocol::pane_invocation::Target;
use std::{
    collections::{HashMap, HashSet},
    fmt::Write as _,
    io::Cursor,
    mem::size_of,
    sync::{Arc, Mutex},
};

const PNG_LIMIT: usize = 8 * 1024 * 1024;
const META_LIMIT: usize = 16 * 1024 * 1024;
const OUTPUT_LIMIT: usize = 1024 * 1024;
const WORK_LIMIT: usize = 4_000_000;

#[derive(Default)]
pub(crate) struct GraphicsBudget {
    used: Mutex<(usize, usize)>,
}
impl GraphicsBudget {
    pub(crate) fn new() -> Self {
        Self::default()
    }
    #[cfg(test)]
    pub(crate) fn test_exhaust_metadata(self: &Arc<Self>) -> impl Drop {
        let free = META_LIMIT - self.used.lock().unwrap().1;
        self.reserve(free, true).unwrap()
    }
    #[cfg(test)]
    pub(crate) fn test_used(&self) -> (usize, usize) {
        *self.used.lock().unwrap()
    }
    fn reserve(self: &Arc<Self>, bytes: usize, metadata: bool) -> Option<Charge> {
        let mut used = self.used.lock().ok()?;
        let (value, limit) = if metadata {
            (&mut used.1, META_LIMIT)
        } else {
            (&mut used.0, PNG_LIMIT)
        };
        *value = value.checked_add(bytes).filter(|n| *n <= limit)?;
        Some(Charge {
            budget: self.clone(),
            bytes,
            metadata,
        })
    }
}
struct Charge {
    budget: Arc<GraphicsBudget>,
    bytes: usize,
    metadata: bool,
}
impl Drop for Charge {
    fn drop(&mut self) {
        let mut v = self.budget.used.lock().unwrap();
        if self.metadata {
            v.1 -= self.bytes
        } else {
            v.0 -= self.bytes
        }
    }
}
struct ChargedPng {
    source: Box<[u8]>,
    normalized: Box<[u8]>,
    _charge: Charge,
}
struct Asset {
    id: u64,
    cols: usize,
    rows: usize,
    png: Option<Arc<ChargedPng>>,
}
struct GraphicsRow {
    key: RowKey,
    spans: Vec<Span>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Span {
    image: String,
    column: usize,
    length: usize,
    x: usize,
    y: usize,
}
pub(crate) struct GraphicsSnapshot {
    assets: Vec<Asset>,
    rows: Vec<GraphicsRow>,
    heading_mark: bool,
    _charge: Option<Charge>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire<'a> {
    #[serde(borrow)]
    assets: Vec<WireAsset<'a>>,
    rows: Vec<WireRow>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireAsset<'a> {
    id: String,
    cols: usize,
    rows: usize,
    #[serde(borrow)]
    data: &'a str,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireRow {
    key: RowKey,
    spans: Vec<Span>,
}
// A borrowed first pass bounds every allocating table before the real decode. The
// image data and insignificant JSON whitespace never enter the metadata estimate.
#[derive(Deserialize)]
struct Counts {
    assets: CountAssets,
    rows: CountRows,
}
struct CountAssets(usize);
struct CountRows {
    rows: usize,
    spans: usize,
}
struct CountSpans(usize);
#[derive(Deserialize)]
struct CountAsset<'a> {
    #[serde(borrow)]
    id: &'a serde_json::value::RawValue,
}
#[derive(Deserialize)]
struct CountRow<'a> {
    #[serde(borrow)]
    key: &'a serde_json::value::RawValue,
    spans: CountSpans,
}
#[derive(Deserialize)]
struct CountSpan<'a> {
    #[serde(borrow)]
    image: &'a serde_json::value::RawValue,
}

impl<'de> Deserialize<'de> for CountAssets {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = CountAssets;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("at most eight image assets")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Self::Value, A::Error> {
                let mut count = 0;
                while let Some(asset) = a.next_element::<CountAsset<'de>>()? {
                    count += 1;
                    if count > 8 || asset.id.get().len() > 122 {
                        return Err(de::Error::custom("image asset limit"));
                    }
                }
                Ok(CountAssets(count))
            }
        }
        d.deserialize_seq(V)
    }
}
impl<'de> Deserialize<'de> for CountSpans {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = CountSpans;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("bounded image spans")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Self::Value, A::Error> {
                let mut count = 0;
                while let Some(span) = a.next_element::<CountSpan<'de>>()? {
                    count += 1;
                    if count > 8192 || span.image.get().len() > 122 {
                        return Err(de::Error::custom("image span limit"));
                    }
                }
                Ok(CountSpans(count))
            }
        }
        d.deserialize_seq(V)
    }
}
impl<'de> Deserialize<'de> for CountRows {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = CountRows;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("bounded image rows")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Self::Value, A::Error> {
                let (mut rows, mut spans) = (0usize, 0usize);
                while let Some(row) = a.next_element::<CountRow<'de>>()? {
                    rows += 1;
                    spans = spans
                        .checked_add(row.spans.0)
                        .ok_or_else(|| de::Error::custom("image span limit"))?;
                    if rows > 8192 || spans > 8192 || row.key.get().len() > 386 {
                        return Err(de::Error::custom("image row limit"));
                    }
                }
                Ok(CountRows { rows, spans })
            }
        }
        d.deserialize_seq(V)
    }
}
fn id(s: &str) -> Option<u64> {
    if s.is_empty() || s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
        None
    } else {
        s.parse().ok().filter(|n| *n > 0)
    }
}

pub(crate) fn parse(
    raw: &serde_json::value::RawValue,
    header: &Begin,
    budget: &Arc<GraphicsBudget>,
    old: Option<&GraphicsSnapshot>,
) -> Option<GraphicsSnapshot> {
    let counts: Counts = serde_json::from_str(raw.get()).ok()?;
    // Cover Vec growth, key/string storage and temporary validation hash tables.
    // These bounds depend on table entries, never encoded PNG size or whitespace.
    let scratch = counts
        .assets
        .0
        .checked_mul(256)?
        .checked_add(counts.rows.rows.checked_mul(512)?)?
        .checked_add(counts.rows.spans.checked_mul(384)?)?
        .checked_add(
            (header.normal.lines.len() + header.alternate.lines.len()).checked_mul(128)?,
        )?;
    let Some(scratch_charge) = budget.reserve(scratch, true) else {
        return Some(GraphicsSnapshot {
            assets: vec![],
            rows: vec![],
            heading_mark: true,
            _charge: None,
        });
    };
    let wire: Wire<'_> = serde_json::from_str(raw.get()).ok()?;
    if wire.assets.len() > 8 {
        return None;
    }
    let mut ids = HashMap::new();
    for (i, a) in wire.assets.iter().enumerate() {
        let n = id(&a.id)?;
        if a.cols == 0
            || a.rows == 0
            || a.cols.checked_mul(a.rows)? > 1024
            || ids.insert(n, i).is_some()
        {
            return None;
        }
    }
    let keys: HashSet<_> = header
        .normal
        .lines
        .iter()
        .chain(&header.alternate.lines)
        .collect();
    let mut seen = HashSet::new();
    let mut referenced = HashSet::new();
    let mut total = 0usize;
    for row in &wire.rows {
        if !keys.contains(&row.key) || !seen.insert(&row.key) || row.spans.is_empty() {
            return None;
        }
        let mut end = 0;
        for span in &row.spans {
            let n = id(&span.image)?;
            let a = wire.assets.get(*ids.get(&n)?)?;
            if span.length == 0
                || span.column < end
                || span.column.checked_add(span.length)? > header.cols
                || span.x.checked_add(span.length)? > a.cols
                || span.y >= a.rows
            {
                return None;
            }
            end = span.column + span.length;
            total = total.checked_add(span.length)?;
            if total > 8192 {
                return None;
            }
            referenced.insert(n);
        }
    }
    if referenced.len() != ids.len() {
        return None;
    }
    drop(seen);
    drop(keys);
    drop(referenced);
    drop(ids);
    let assets: Vec<Asset> = wire
        .assets
        .into_iter()
        .map(|a| {
            let n = id(&a.id).unwrap();
            let source = (a.data.len() <= 64000)
                .then(|| STANDARD.decode(a.data).ok())
                .flatten()
                .filter(|v| v.len() <= 48000);
            let png = source.and_then(|source| {
                if let Some(previous) = old
                    .and_then(|g| {
                        g.assets
                            .iter()
                            .find(|p| p.id == n && p.cols == a.cols && p.rows == a.rows)
                    })
                    .and_then(|p| p.png.as_ref())
                    .filter(|p| p.source.as_ref() == source)
                {
                    return Some(previous.clone());
                }
                let (w, h, rgba) = decode_png(&source)?;
                let mut normalized = Vec::new();
                {
                    let mut encoder = png::Encoder::new(&mut normalized, w as u32, h as u32);
                    encoder.set_color(png::ColorType::Rgba);
                    encoder.set_depth(png::BitDepth::Eight);
                    let mut writer = encoder.write_header().ok()?;
                    writer.write_image_data(&rgba).ok()?;
                    writer.finish().ok()?;
                }
                if normalized.len() > 48000 {
                    return None;
                }
                let charge = budget.reserve(source.len().checked_add(normalized.len())?, false)?;
                Some(Arc::new(ChargedPng {
                    source: source.into_boxed_slice(),
                    normalized: normalized.into_boxed_slice(),
                    _charge: charge,
                }))
            });
            Asset {
                id: n,
                cols: a.cols,
                rows: a.rows,
                png,
            }
        })
        .collect();
    let rows: Vec<GraphicsRow> = wire
        .rows
        .into_iter()
        .map(|r| GraphicsRow {
            key: r.key,
            spans: r.spans,
        })
        .collect();
    let meta = assets
        .capacity()
        .checked_mul(size_of::<Asset>())?
        .checked_add(rows.capacity().checked_mul(size_of::<GraphicsRow>())?)?
        .checked_add(
            rows.iter()
                .map(|r| {
                    r.key.bytes()
                        + r.spans.capacity() * size_of::<Span>()
                        + r.spans.iter().map(|s| s.image.capacity()).sum::<usize>()
                })
                .sum::<usize>(),
        )?;
    let Some(charge) = budget.reserve(meta, true) else {
        return Some(GraphicsSnapshot {
            assets: vec![],
            rows: vec![],
            heading_mark: true,
            _charge: None,
        });
    };
    drop(scratch_charge);
    Some(GraphicsSnapshot {
        assets,
        rows,
        heading_mark: false,
        _charge: Some(charge),
    })
}
fn decode_png(data: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut input = Cursor::new(data);
    let (width, height, rgba) = {
        let mut decoder = png::Decoder::new_with_limits(
            &mut input,
            png::Limits {
                bytes: 2 * 1024 * 1024,
            },
        );
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let header = decoder.read_header_info().ok()?;
        let (w, h) = (header.width as usize, header.height as usize);
        if w == 0 || h == 0 || w > 1024 || h > 1024 || w.checked_mul(h)? > 64000 {
            return None;
        }
        let mut reader = decoder.read_info().ok()?;
        if reader.info().animation_control.is_some() {
            return None;
        }
        let size = reader.output_buffer_size()?;
        if size > 256000 {
            return None;
        }
        let mut buf = vec![0; size];
        let info = reader.next_frame(&mut buf).ok()?;
        let mut rgba = Vec::with_capacity(w * h * 4);
        let pixels = &buf[..info.buffer_size()];
        match info.color_type {
            png::ColorType::Rgba => rgba.extend_from_slice(pixels),
            png::ColorType::Rgb => {
                for c in pixels.chunks_exact(3) {
                    rgba.extend_from_slice(&[c[0], c[1], c[2], 255]);
                }
            }
            png::ColorType::Grayscale => {
                for &v in pixels {
                    rgba.extend_from_slice(&[v, v, v, 255]);
                }
            }
            png::ColorType::GrayscaleAlpha => {
                for c in pixels.chunks_exact(2) {
                    rgba.extend_from_slice(&[c[0], c[0], c[0], c[1]]);
                }
            }
            _ => return None,
        }
        reader.finish().ok()?;
        if reader.info().animation_control.is_some() || rgba.len() != w * h * 4 {
            return None;
        }
        (w, h, rgba)
    };
    (input.position() == data.len() as u64).then_some((width, height, rgba))
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum GraphicsMode {
    Text,
    Markers,
    HalfBlock,
    Kitty,
    Sixel {
        cell_width: usize,
        cell_height: usize,
        columns: usize,
        rows: usize,
    },
}
pub(crate) struct BodyMarks {
    pub(crate) target: Target,
    pub(crate) cells: Vec<(usize, usize)>,
    pub(crate) kitty_ids: Vec<u32>,
    pub(crate) heading: bool,
}
pub(crate) struct GraphicsPlan {
    pub(crate) output: String,
    pub(crate) kitty_ids: Vec<u32>,
    pub(crate) paints_sixel: bool,
    pub(crate) marks: Vec<BodyMarks>,
}

pub(crate) fn plan(
    mode: GraphicsMode,
    bodies: &[VisibleBody<'_>],
    free_kitty_ids: &[u32],
) -> GraphicsPlan {
    let mut plan = GraphicsPlan {
        output: String::new(),
        kitty_ids: vec![],
        paints_sixel: false,
        marks: vec![],
    };
    if matches!(mode, GraphicsMode::Text) {
        return plan;
    }
    let mut work = 0usize;
    for body in bodies {
        let mut marks = BodyMarks {
            target: body.snapshot.target(),
            cells: vec![],
            kitty_ids: vec![],
            heading: false,
        };
        if let Some(graphics) = body.snapshot.graphics() {
            marks.heading = graphics.heading_mark;
            let by_key: HashMap<_, _> = graphics.rows.iter().map(|row| (&row.key, row)).collect();
            for asset in &graphics.assets {
                let mut groups: HashMap<(isize, isize), Vec<(usize, usize, usize, usize, usize)>> =
                    HashMap::new();
                for (row, key) in body.rows.iter().enumerate() {
                    if let Some(grow) = by_key.get(key) {
                        for span in grow.spans.iter().filter(|s| id(&s.image) == Some(asset.id)) {
                            let start = span.column.max(body.left);
                            let end = (span.column + span.length).min(body.left + body.columns);
                            if start >= end {
                                continue;
                            }
                            let shift = start - span.column;
                            let col = start - body.left;
                            let len = end - start;
                            let source_x = span.x + shift;
                            let origin = (
                                col as isize - source_x as isize,
                                row as isize - span.y as isize,
                            );
                            groups
                                .entry(origin)
                                .or_default()
                                .push((col, row, len, source_x, span.y));
                        }
                    }
                }
                let mut groups: Vec<_> = groups.into_iter().collect();
                groups.sort_by_key(|(origin, _)| (origin.1, origin.0));
                for ((x, y), spans) in groups {
                    let full = x >= 0
                        && y >= 0
                        && (x as usize)
                            .checked_add(asset.cols)
                            .is_some_and(|v| v <= body.columns)
                        && (y as usize)
                            .checked_add(asset.rows)
                            .is_some_and(|v| v <= body.area.height)
                        && {
                            let mut covered = vec![false; asset.cols * asset.rows];
                            let mut valid = true;
                            for &(_, _, len, sx, sy) in &spans {
                                for xx in sx..sx + len {
                                    let index = sy * asset.cols + xx;
                                    if covered[index] {
                                        valid = false;
                                    }
                                    covered[index] = true;
                                }
                            }
                            valid && covered.into_iter().all(|cell| cell)
                        };
                    let mut output = None;
                    if matches!(mode, GraphicsMode::HalfBlock) {
                        if let Some(png) = &asset.png {
                            if let Some(encoded) = half_block_spans(
                                png,
                                body.area.column,
                                body.area.row,
                                asset.cols,
                                asset.rows,
                                &spans,
                                &mut work,
                            ) {
                                if plan.output.len() + encoded.len() <= OUTPUT_LIMIT {
                                    output = Some(encoded);
                                }
                            }
                        }
                    } else if full {
                        if let Some(png) = &asset.png {
                            let absx = body.area.column + x as usize;
                            let absy = body.area.row + y as usize;
                            match mode {
                                GraphicsMode::Kitty => {
                                    if let Some(&kitty_id) = free_kitty_ids
                                        .get(plan.kitty_ids.len())
                                        .filter(|v| **v != 0)
                                    {
                                        let encoded = kitty(
                                            png, kitty_id, absx, absy, asset.cols, asset.rows,
                                        );
                                        if plan.output.len() + encoded.len() <= OUTPUT_LIMIT {
                                            plan.kitty_ids.push(kitty_id);
                                            marks.kitty_ids.push(kitty_id);
                                            output = Some(encoded);
                                        }
                                    }
                                }
                                GraphicsMode::Sixel {
                                    cell_width,
                                    cell_height,
                                    columns,
                                    rows,
                                } => {
                                    if cell_width > 0
                                        && cell_height > 0
                                        && absx
                                            .checked_add(asset.cols)
                                            .is_some_and(|n| n <= columns)
                                        && absy.checked_add(asset.rows).is_some_and(|n| n < rows)
                                    {
                                        if let Some(encoded) = sixel(
                                            png,
                                            absx,
                                            absy,
                                            asset.cols,
                                            asset.rows,
                                            cell_width,
                                            cell_height,
                                            &mut work,
                                        ) {
                                            if plan.output.len() + encoded.len() <= OUTPUT_LIMIT {
                                                plan.paints_sixel = true;
                                                output = Some(encoded);
                                            }
                                        }
                                    }
                                }
                                GraphicsMode::Text
                                | GraphicsMode::Markers
                                | GraphicsMode::HalfBlock => {}
                            }
                        }
                    }
                    if let Some(encoded) = output {
                        plan.output.push_str(&encoded);
                    } else {
                        let empty = spans.iter().find_map(|&(col, row, len, _, _)| {
                            let key = body.rows.get(row)?;
                            let text = body.snapshot.row(key)?;
                            text.columns()
                                .enumerate()
                                .skip(col + body.left)
                                .take(len)
                                .find_map(|(x, (width, text))| {
                                    (width == 1 && text == " ").then_some((
                                        body.area.column + x - body.left,
                                        body.area.row + row,
                                    ))
                                })
                        });
                        if let Some(cell) = empty {
                            marks.cells.push(cell);
                        } else {
                            marks.heading = true;
                        }
                    }
                }
            }
        }
        plan.marks.push(marks);
    }
    plan
}
fn sample_region_rgb(
    rgba: &[u8],
    sw: usize,
    sh: usize,
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
) -> Option<(u8, u8, u8)> {
    let x1 = x1.max(x0 + 1).min(sw);
    let y1 = y1.max(y0 + 1).min(sh);
    let (mut r_sum, mut g_sum, mut b_sum, mut opaque, mut total) = (0u64, 0u64, 0u64, 0u64, 0u64);
    for yy in y0..y1 {
        for xx in x0..x1 {
            let idx = (yy * sw + xx) * 4;
            total += 1;
            if rgba[idx + 3] >= 128 {
                r_sum += u64::from(rgba[idx]);
                g_sum += u64::from(rgba[idx + 1]);
                b_sum += u64::from(rgba[idx + 2]);
                opaque += 1;
            }
        }
    }
    if opaque * 2 >= total && opaque > 0 {
        Some((
            (r_sum / opaque) as u8,
            (g_sum / opaque) as u8,
            (b_sum / opaque) as u8,
        ))
    } else {
        None
    }
}

fn half_block_spans(
    png: &ChargedPng,
    area_col: usize,
    area_row: usize,
    cols: usize,
    rows: usize,
    spans: &[(usize, usize, usize, usize, usize)],
    work: &mut usize,
) -> Option<String> {
    if cols == 0 || rows == 0 || spans.is_empty() {
        return None;
    }
    let (sw, sh, rgba) = decode_png(&png.normalized)?;
    let total_cells: usize = spans.iter().map(|s| s.2).sum();
    *work = work.checked_add(total_cells.checked_mul(4)?.max(1))?;
    if *work > WORK_LIMIT {
        return None;
    }
    let mut ordered = spans.to_vec();
    ordered.sort_by_key(|&(col, row, _, _, _)| (row, col));
    let mut out = String::with_capacity(total_cells * 16);
    let v_steps = rows.checked_mul(2)?;
    for (col, row, len, sx, sy) in ordered {
        screen::position(&mut out, area_col + col, area_row + row);
        let mut last_fg: Option<Option<(u8, u8, u8)>> = None;
        let mut last_bg: Option<Option<(u8, u8, u8)>> = None;
        let ty0 = (sy * 2) * sh / v_steps;
        let ty1 = (sy * 2 + 1) * sh / v_steps;
        let by0 = ty1.min(sh.saturating_sub(1));
        let by1 = (sy * 2 + 2) * sh / v_steps;
        for dx in 0..len {
            let cx = sx + dx;
            let x0 = cx * sw / cols;
            let x1 = (cx + 1) * sw / cols;
            let top = sample_region_rgb(&rgba, sw, sh, x0, x1, ty0, ty1);
            let bot = sample_region_rgb(&rgba, sw, sh, x0, x1, by0, by1);
            let (fg, bg, ch) = match (top, bot) {
                (Some(t), Some(b)) if t == b => (None, Some(t), ' '),
                (Some(t), Some(b)) => (Some(t), Some(b), '▀'),
                (Some(t), None) => (Some(t), None, '▀'),
                (None, Some(b)) => (Some(b), None, '▄'),
                (None, None) => (None, None, ' '),
            };
            if ch != ' ' && last_fg != Some(fg) {
                match fg {
                    Some((r, g, b)) => {
                        let _ = write!(out, "\x1b[38;2;{r};{g};{b}m");
                    }
                    None => out.push_str("\x1b[39m"),
                }
                last_fg = Some(fg);
            }
            if last_bg != Some(bg) {
                match bg {
                    Some((r, g, b)) => {
                        let _ = write!(out, "\x1b[48;2;{r};{g};{b}m");
                    }
                    None => out.push_str("\x1b[49m"),
                }
                last_bg = Some(bg);
            }
            out.push(ch);
        }
        out.push_str("\x1b[0m");
        if out.len() > 512 * 1024 {
            return None;
        }
    }
    Some(out)
}

fn kitty(png: &ChargedPng, id: u32, x: usize, y: usize, cols: usize, rows: usize) -> String {
    let data = STANDARD.encode(&png.normalized);
    let mut out = String::new();
    screen::position(&mut out, x, y);
    for (i, chunk) in data.as_bytes().chunks(4096).enumerate() {
        let more = usize::from((i + 1) * 4096 < data.len());
        if i == 0 {
            let _ = write!(
                out,
                "\x1b_Ga=T,f=100,t=d,i={id},c={cols},r={rows},z=-1,C=1,q=2,m={more};"
            );
        } else {
            let _ = write!(out, "\x1b_Gm={more};");
        }
        out.push_str(std::str::from_utf8(chunk).unwrap());
        out.push_str("\x1b\\");
    }
    out
}
fn sixel(
    png: &ChargedPng,
    x: usize,
    y: usize,
    cols: usize,
    rows: usize,
    cw: usize,
    ch: usize,
    work: &mut usize,
) -> Option<String> {
    let width = cols.checked_mul(cw)?;
    let height = rows.checked_mul(ch)?;
    if width == 0
        || height == 0
        || width > 1024
        || height > 1024
        || width.checked_mul(height)? > 64000
    {
        return None;
    }
    let (sw, sh, rgba) = decode_png(&png.normalized)?;
    *work = work.checked_add(width.checked_mul(height)?.checked_mul(2)?)?;
    if *work > WORK_LIMIT {
        return None;
    }
    let mut pixels = Vec::with_capacity(width * height);
    let mut colors = [false; 256];
    for yy in 0..height {
        for xx in 0..width {
            let i = ((yy * sh / height) * sw + xx * sw / width) * 4;
            let color = if rgba[i + 3] < 128 {
                None
            } else {
                Some((rgba[i] & 0xe0) | ((rgba[i + 1] >> 3) & 0x1c) | (rgba[i + 2] >> 6))
            };
            if let Some(c) = color {
                colors[c as usize] = true;
            }
            pixels.push(color);
        }
    }
    let mut out = String::new();
    screen::position(&mut out, x, y);
    let _ = write!(out, "\x1bP0;1q\"1;1;{width};{height}");
    for (i, used) in colors.iter().enumerate() {
        if *used {
            let r = ((i >> 5) & 7) * 100 / 7;
            let g = ((i >> 2) & 7) * 100 / 7;
            let b = (i & 3) * 100 / 3;
            let _ = write!(out, "#{i};2;{r};{g};{b}");
        }
    }
    for band in (0..height).step_by(6) {
        let mut present = [false; 256];
        for yy in band..(band + 6).min(height) {
            for xx in 0..width {
                if let Some(c) = pixels[yy * width + xx] {
                    present[c as usize] = true;
                }
            }
        }
        for (c, used) in present.iter().enumerate() {
            if !used {
                continue;
            }
            *work = work.checked_add(width.checked_mul(6)?)?;
            if *work > WORK_LIMIT {
                return None;
            }
            let _ = write!(out, "#{c}");
            let mut last = 255u8;
            let mut count = 0usize;
            for xx in 0..width {
                let mut mask = 0u8;
                for dy in 0..6 {
                    if band + dy < height && pixels[(band + dy) * width + xx] == Some(c as u8) {
                        mask |= 1 << dy;
                    }
                }
                if mask == last {
                    count += 1;
                } else {
                    if count > 0 {
                        sixel_run(&mut out, last, count);
                    }
                    last = mask;
                    count = 1;
                }
            }
            if count > 0 {
                sixel_run(&mut out, last, count);
            }
            out.push('$');
            if out.len() > 512 * 1024 {
                return None;
            }
        }
        out.push('-');
    }
    out.push_str("\x1b\\");
    if out.len() > 512 * 1024 {
        None
    } else {
        Some(out)
    }
}
fn sixel_run(out: &mut String, mask: u8, count: usize) {
    if count >= 4 {
        let _ = write!(out, "!{count}{}", char::from(mask + 63));
    } else {
        for _ in 0..count {
            out.push(char::from(mask + 63));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn png() -> Vec<u8> {
        let mut bytes = vec![];
        {
            let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer
                .write_image_data(&[255, 0, 0, 255, 0, 0, 255, 0])
                .unwrap();
            writer.finish().unwrap();
        }
        bytes
    }
    #[test]
    fn png_decode_rejects_trailing_bytes_and_preserves_alpha() {
        let mut input = png();
        let (_, _, rgba) = decode_png(&input).unwrap();
        assert_eq!(rgba, [255, 0, 0, 255, 0, 0, 255, 0]);
        input.push(0);
        assert!(decode_png(&input).is_none());
    }
    #[test]
    fn charges_are_shared_and_released_with_last_owner() {
        let budget = Arc::new(GraphicsBudget::new());
        let charge = budget.reserve(PNG_LIMIT, false).unwrap();
        assert!(budget.reserve(1, false).is_none());
        let shared = Arc::new(charge);
        let other = shared.clone();
        drop(shared);
        assert!(budget.reserve(1, false).is_none());
        drop(other);
        assert!(budget.reserve(PNG_LIMIT, false).is_some());
    }
    #[test]
    fn ancillary_and_indexed_transparency_are_decoded_without_metadata() {
        let mut bytes = vec![];
        {
            let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
            encoder.set_color(png::ColorType::Indexed);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_palette(vec![255, 0, 0, 0, 0, 255]);
            encoder.set_trns(vec![255, 0]);
            encoder
                .add_text_chunk("comment".into(), "private metadata".into())
                .unwrap();
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[0, 1]).unwrap();
            writer.finish().unwrap();
        }
        let (_, _, rgba) = decode_png(&bytes).unwrap();
        assert_eq!(rgba, [255, 0, 0, 255, 0, 0, 255, 0]);
    }
    #[test]
    fn kitty_chunks_are_bounded_and_place_below_text() {
        let budget = Arc::new(GraphicsBudget::new());
        let bytes = vec![42; 10000];
        let image = ChargedPng {
            source: Box::new([]),
            normalized: bytes.into_boxed_slice(),
            _charge: budget.reserve(10000, false).unwrap(),
        };
        let out = kitty(&image, 7, 2, 3, 4, 5);
        assert!(out.contains("z=-1"));
        let chunks: Vec<_> = out.split("\x1b_G").skip(1).collect();
        assert!(chunks.len() > 1);
        for chunk in chunks {
            let data = chunk
                .split_once(';')
                .unwrap()
                .1
                .strip_suffix("\x1b\\")
                .unwrap();
            assert!(data.len() <= 4096);
        }
    }
    #[test]
    fn sixel_work_limit_applies_across_images() {
        let budget = Arc::new(GraphicsBudget::new());
        let input = png();
        let image = ChargedPng {
            source: input.clone().into_boxed_slice(),
            normalized: input.clone().into_boxed_slice(),
            _charge: budget.reserve(input.len() * 2, false).unwrap(),
        };
        let mut work = WORK_LIMIT - 1;
        assert!(sixel(&image, 0, 0, 2, 1, 1, 1, &mut work).is_none());
    }
    #[test]
    fn sixel_respects_pixel_bounds_and_transparency() {
        let budget = Arc::new(GraphicsBudget::new());
        let input = png();
        let charge = budget.reserve(input.len() * 2, false).unwrap();
        let image = ChargedPng {
            source: input.clone().into_boxed_slice(),
            normalized: input.into_boxed_slice(),
            _charge: charge,
        };
        let mut work = 0;
        let out = sixel(&image, 0, 0, 2, 1, 1, 1, &mut work).unwrap();
        assert!(out.contains("#224;2;100;0;0"));
        assert!(!out.contains("#3;2;"));
        assert!(sixel(&image, 0, 0, 1025, 1, 1, 1, &mut work).is_none());
    }
    #[test]
    fn half_block_renders_truecolor_cells_and_transparency() {
        let budget = Arc::new(GraphicsBudget::new());
        let mut bytes = vec![];
        {
            let mut encoder = png::Encoder::new(&mut bytes, 2, 2);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            // Row 0: red, transparent; Row 1: blue, transparent
            writer
                .write_image_data(&[
                    255, 0, 0, 255, 0, 0, 0, 0, //
                    0, 0, 255, 255, 0, 0, 0, 0,
                ])
                .unwrap();
            writer.finish().unwrap();
        }
        let charge = budget.reserve(bytes.len() * 2, false).unwrap();
        let image = ChargedPng {
            source: bytes.clone().into_boxed_slice(),
            normalized: bytes.into_boxed_slice(),
            _charge: charge,
        };
        let mut work = 0;
        let out = half_block_spans(&image, 2, 3, 2, 1, &[(0, 0, 2, 0, 0)], &mut work).unwrap();
        assert!(out.contains("\x1b[4;3H"));
        assert!(out.contains("\x1b[38;2;255;0;0m"));
        assert!(out.contains("\x1b[48;2;0;0;255m"));
        assert!(out.contains('▀'));
        assert!(out.ends_with("\x1b[0m"));
    }
}

#[cfg(test)]
impl GraphicsSnapshot {
    pub(crate) fn test_asset(&self) -> Option<usize> {
        self.assets
            .first()?
            .png
            .as_ref()
            .map(|p| Arc::as_ptr(p) as usize)
    }
}
