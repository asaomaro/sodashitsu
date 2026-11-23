use super::{Budget, Charge, RenderSnapshot};
use crate::BufferView;
use alacritty_terminal::term::InlineImage;
use serde::{Serialize, Serializer};
use std::{collections::BTreeMap, mem::size_of, sync::Arc};

struct Span {
    image: Arc<InlineImage>,
    column: usize,
    length: usize,
    x: usize,
    y: usize,
}

#[derive(Serialize)]
struct WireSpan {
    image: ImageId,
    column: usize,
    length: usize,
    x: usize,
    y: usize,
}

pub(super) struct GraphicsRow {
    spans: Vec<Span>,
    _charge: Charge,
}

impl std::fmt::Debug for GraphicsRow {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GraphicsRow")
            .field("spans", &self.spans.len())
            .finish()
    }
}

impl GraphicsRow {
    pub(super) fn capture(
        view: BufferView<'_>,
        line: i32,
        budget: &Arc<Budget>,
    ) -> Option<Box<Self>> {
        let mut spans: Vec<Span> = Vec::new();
        for column in 0..view.columns() {
            let Some(tile) = view.cell(line, column)?.0.inline_image() else {
                continue;
            };
            if let Some(last) = spans.last_mut()
                && last.image.id == tile.image.id
                && last.column + last.length == column
                && last.x + last.length == tile.x
                && last.y == tile.y
            {
                last.length += 1;
            } else {
                spans.push(Span {
                    image: tile.image.clone(),
                    column,
                    length: 1,
                    x: tile.x,
                    y: tile.y,
                });
            }
        }
        if spans.is_empty() {
            return None;
        }
        let charge = budget
            .reserve(size_of::<Self>() + spans.capacity() * size_of::<Span>())
            .ok()?;
        Some(Box::new(Self {
            spans,
            _charge: charge,
        }))
    }
}

/// Optional graphics for the same committed rows as the textual observation.
#[derive(Serialize)]
pub struct RenderGraphics<'a> {
    assets: Vec<Asset<'a>>,
    rows: Vec<Row<'a>>,
}

#[derive(Serialize)]
struct Asset<'a> {
    id: ImageId,
    cols: usize,
    rows: usize,
    data: &'a str,
}

#[derive(Serialize)]
struct Row<'a> {
    key: &'a str,
    spans: Vec<WireSpan>,
}

struct ImageId(u64);

impl Serialize for ImageId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

impl RenderSnapshot {
    pub fn graphics(&self) -> Option<RenderGraphics<'_>> {
        let mut assets = BTreeMap::new();
        let mut rows = Vec::new();
        for row in self.normal.lines.iter().chain(&self.alternate.lines) {
            let Some(graphics) = &row.graphics else {
                continue;
            };
            let mut spans = Vec::with_capacity(graphics.spans.len());
            for span in &graphics.spans {
                assets.entry(span.image.id).or_insert(span.image.as_ref());
                spans.push(WireSpan {
                    image: ImageId(span.image.id),
                    column: span.column,
                    length: span.length,
                    x: span.x,
                    y: span.y,
                });
            }
            rows.push(Row {
                key: &row.key,
                spans,
            });
        }
        if rows.is_empty() {
            return None;
        }
        let assets = assets
            .values()
            .map(|image| Asset {
                id: ImageId(image.id),
                cols: image.cols,
                rows: image.rows,
                data: &image.base64,
            })
            .collect();
        Some(RenderGraphics { assets, rows })
    }
}
