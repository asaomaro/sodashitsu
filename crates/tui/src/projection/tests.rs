use super::*;
use crate::screen::{CursorMode, Size, paint};
use serde_json::{Value, json};
use sodashitsu_terminal::{
    LiveConfig, LiveSession, QueryContext, ResponseRole,
    render::{RenderBuffer, RenderCache},
};

const OWNER: Target = Target {
    pane_id: Uuid::from_u128(1),
    run_id: Uuid::from_u128(2),
};

fn send<'a>(projection: &'a mut Projection, packet: &Value) -> Result<Option<&'a Snapshot>, Error> {
    projection.receive(&serde_json::to_vec(packet).unwrap())
}

fn send_row_batches(projection: &mut Projection, rows: &Value) {
    for chunk in rows["rows"].as_array().unwrap().chunks(32) {
        let batch = json!({"event":"terminal_rows", "pane_id":rows["pane_id"], "run_id":rows["run_id"], "sequence":rows["sequence"], "rows":chunk});
        send(projection, &batch).unwrap();
    }
}

fn fixture() -> (LiveSession, RenderCache) {
    let terminal = LiveSession::new(
        LiveConfig {
            cols: 8,
            rows: 4,
            scrollback: 12,
            ..LiveConfig::default()
        },
        QueryContext::default(),
        ResponseRole::Owner,
    )
    .unwrap();
    (terminal, RenderCache::default())
}

#[test]
fn an_already_classified_frame_still_checks_its_tag_and_complete_transaction() {
    let (terminal, mut cache) = fixture();
    let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
    let mut viewer = Projection::new(OWNER);
    for bad_tag in [json!("terminal_rows"), json!({"terminal_begin": null})] {
        let mut invalid = begin.clone();
        invalid["event"] = bad_tag;
        assert!(
            viewer
                .receive_kind(
                    FrameKind::TerminalBegin,
                    &serde_json::to_vec(&invalid).unwrap()
                )
                .is_err()
        );
        assert!(send(&mut viewer, &invalid).is_err());
        assert!(viewer.current().is_none() && !viewer.has_pending());
    }
    for (kind, value) in [
        (FrameKind::TerminalBegin, begin),
        (FrameKind::TerminalRows, rows),
    ] {
        assert!(
            viewer
                .receive_kind(kind, &serde_json::to_vec(&value).unwrap())
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(
        viewer
            .receive_kind(
                FrameKind::TerminalCommit,
                &serde_json::to_vec(&commit).unwrap()
            )
            .unwrap()
            .unwrap()
            .sequence(),
        1
    );
}

#[cfg(target_os = "linux")]
#[test]
fn tab_pane_paints_only_its_assigned_cells_and_clips_a_wide_edge() {
    use crate::{
        screen::{pane_body, pane_heading},
        tab_layout::Area,
    };

    let (mut terminal, mut cache) = fixture();
    terminal.feed("a界\r\nbbb".as_bytes()).unwrap();
    let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
    let mut viewer = Projection::new(OWNER);
    send(&mut viewer, &begin).unwrap();
    send(&mut viewer, &rows).unwrap();
    let snapshot = send(&mut viewer, &commit).unwrap().unwrap();
    let area = Area {
        column: 12,
        row: 5,
        width: 2,
        height: 3,
    };
    let mut output = String::new();
    pane_body(&mut output, snapshot, area, false).unwrap();
    assert!(output.contains("\x1b[7;13H\x1b[2X"));
    assert!(output.contains("\x1b[8;13H\x1b[2X"));
    assert!(!output.contains("\x1b[2J"));
    assert!(!output.contains('界') && !output.contains("bbb"));
    let mut name = String::new();
    pane_heading(&mut name, area, "pane");
    assert_eq!(name, "\x1b[6;13Hpa");
}

#[cfg(target_os = "linux")]
#[test]
fn tab_cursor_maps_into_the_visible_region_and_respects_hidden_or_clipped_cells() {
    use crate::{
        screen::{pane_body, pane_cursor},
        tab_layout::Area,
    };

    let area = Area {
        column: 12,
        row: 5,
        width: 4,
        height: 3,
    };
    for (input, visible) in [(&b"abc"[..], true), (&b"abc\x1b[?25l"[..], false)] {
        let (mut terminal, mut cache) = fixture();
        terminal.feed(input).unwrap();
        let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
        let mut viewer = Projection::new(OWNER);
        send(&mut viewer, &begin).unwrap();
        send(&mut viewer, &rows).unwrap();
        let snapshot = send(&mut viewer, &commit).unwrap().unwrap();

        let mut output = String::new();
        pane_cursor(&mut output, snapshot, area);
        assert_eq!(output, if visible { "\x1b[2 q\x1b[7;16H\x1b[?25h" } else { "" });

        output.clear();
        pane_body(&mut output, snapshot, area, true).unwrap();
        assert_eq!(output.contains("\x1b[0;7;38"), visible);
        assert!(!output.contains("\x1b[?25h"));

        output.clear();
        let clipped = Area { width: 3, ..area };
        pane_cursor(&mut output, snapshot, clipped);
        assert!(output.is_empty());
        pane_body(&mut output, snapshot, clipped, true).unwrap();
        assert!(!output.contains("\x1b[0;7;38"));
    }
}

fn capture(
    terminal: &LiveSession,
    cache: &mut RenderCache,
    seq: u64,
    base: Option<u64>,
) -> [Value; 3] {
    let view = cache.capture(terminal).unwrap();
    let keys = |buffer: &RenderBuffer| {
        json!({
            "history": buffer.history, "cursor": buffer.cursor,
            "lines": buffer.lines.iter().map(|row| &row.key).collect::<Vec<_>>(),
        })
    };
    [
        json!({
            "event": "terminal_begin", "pane_id": OWNER.pane_id, "run_id": OWNER.run_id,
            "sequence": seq.to_string(), "base_sequence": base.map(|value| value.to_string()),
            "cols": view.cols, "rows": view.rows,
            "normal": keys(&view.normal), "alternate": keys(&view.alternate),
            "alternate_active": view.alternate_active, "cursor": view.cursor, "input": view.input,
            "palette": view.palette, "host_palette": view.host_palette, "limits": view.limits,
            "metadata": view.metadata,
        }),
        json!({
            "event": "terminal_rows", "pane_id": OWNER.pane_id, "run_id": OWNER.run_id,
            "sequence": seq.to_string(),
            "rows": view.normal.lines.iter().chain(&view.alternate.lines).collect::<Vec<_>>(),
        }),
        json!({
            "event": "terminal_commit", "pane_id": OWNER.pane_id, "run_id": OWNER.run_id,
            "sequence": seq.to_string(), "exit": null, "error": null,
        }),
    ]
}

#[test]
fn native_commit_ignores_optional_graphics_and_paints_text() {
    let (mut terminal, mut cache) = fixture();
    terminal.feed(b"VISIBLE").unwrap();
    let [begin, rows, mut commit] = capture(&terminal, &mut cache, 1, None);
    commit["graphics"] = json!({"assets": [], "rows": []});
    let mut viewer = Projection::new(OWNER);
    send(&mut viewer, &begin).unwrap();
    send(&mut viewer, &rows).unwrap();
    let result = send(&mut viewer, &commit).unwrap().unwrap();
    let output = paint(
        result,
        Size {
            columns: 8,
            rows: 5,
        },
        "server",
        CursorMode::Terminal,
    )
    .unwrap();
    assert!(output.contains("VISIBLE"));
}

#[test]
fn commits_current_producer_rows_and_reuses_only_referenced_delta_rows() {
    let (mut terminal, mut cache) = fixture();
    terminal.feed("日本語".as_bytes()).unwrap();
    let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
    let mut viewer = Projection::new(OWNER);
    assert!(send(&mut viewer, &begin).unwrap().is_none());
    assert!(send(&mut viewer, &rows).unwrap().is_none());
    assert!(viewer.current().is_none());
    let first = send(&mut viewer, &commit).unwrap().unwrap();
    assert_eq!(first.sequence(), 1);
    let output = paint(
        first,
        Size {
            columns: 8,
            rows: 5,
        },
        "server / pane",
        CursorMode::Terminal,
    )
    .unwrap();
    assert!(output.contains("server /"));
    assert!(output.contains("日本語"));
    assert!(output.ends_with("\x1b[2;7H\x1b[?25h"));

    terminal.feed(b"\x1b[2;1H\x1b[38;2;19;43;80mNEXT").unwrap();
    let [begin, mut rows, commit] = capture(&terminal, &mut cache, 2, Some(1));
    let changes = rows["rows"].as_array_mut().unwrap();
    changes.retain(|row| {
        let key = RowKey::parse(row["key"].as_str().unwrap()).unwrap();
        first.row(&key).is_none()
    });
    assert!(!changes.is_empty());
    assert!(changes.len() < 8);
    assert!(send(&mut viewer, &begin).unwrap().is_none());
    assert!(send(&mut viewer, &rows).unwrap().is_none());
    assert_eq!(viewer.current().unwrap().sequence(), 1);
    let second = send(&mut viewer, &commit).unwrap().unwrap();
    let output = paint(
        second,
        Size {
            columns: 8,
            rows: 5,
        },
        "",
        CursorMode::Terminal,
    )
    .unwrap();
    assert_eq!(second.sequence(), 2);
    assert!(output.contains("日本語"));
    assert!(output.contains("38;2;19;43;80"));
    assert!(output.contains("NEXT"));
}

#[test]
fn invalid_reused_width_and_repeated_keys_leave_the_previous_snapshot_available() {
    let (terminal, mut cache) = fixture();
    let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
    let mut viewer = Projection::new(OWNER);
    send(&mut viewer, &begin).unwrap();
    send(&mut viewer, &rows).unwrap();
    send(&mut viewer, &commit).unwrap();

    let [begin, rows, commit] = capture(&terminal, &mut cache, 2, Some(1));
    let mut wrong_width = begin.clone();
    wrong_width["cols"] = json!(terminal.dimensions().0 + 1);
    assert!(send(&mut viewer, &wrong_width).unwrap().is_none());
    assert!(matches!(send(&mut viewer, &commit), Err(Error::Invalid)));
    assert_eq!(viewer.current().unwrap().sequence(), 1);

    let mut duplicate = begin.clone();
    duplicate["alternate"]["lines"][0] = begin["normal"]["lines"][0].clone();
    assert!(matches!(send(&mut viewer, &duplicate), Err(Error::Invalid)));
    assert_eq!(viewer.current().unwrap().sequence(), 1);

    send(&mut viewer, &begin).unwrap();
    assert!(matches!(send(&mut viewer, &rows), Err(Error::Invalid)));
    assert_eq!(viewer.current().unwrap().sequence(), 1);

    send(&mut viewer, &begin).unwrap();
    assert_eq!(send(&mut viewer, &commit).unwrap().unwrap().sequence(), 2);
}

#[test]
fn compact_row_keys_preserve_the_exact_spelling_and_support_other_text_keys() {
    let canonical = RowKey::parse("1.a").unwrap();
    assert_eq!(canonical, RowKey::Stamp(1, 10));
    assert_eq!(canonical.bytes(), 3);
    let full = RowKey::parse("ffffffffffffffff.0").unwrap();
    assert_eq!(full, RowKey::Stamp(u64::MAX, 0));
    assert_eq!(full.bytes(), 18);
    for key in ["01.a", "1.A", "行.基礎", "10000000000000000.0"] {
        let other = RowKey::parse(key).unwrap();
        assert_eq!(other, RowKey::Text(key.into()));
        assert_ne!(other, canonical);
        assert_eq!(other.bytes(), key.len());
    }
    assert!(RowKey::parse("").is_none());
    assert!(RowKey::parse("prefix\u{9b}suffix").is_none());
    assert!(RowKey::parse(&"x".repeat(65)).is_none());

    let (terminal, mut cache) = fixture();
    let [mut begin, mut rows, commit] = capture(&terminal, &mut cache, 1, None);
    begin["normal"]["lines"][0] = json!("1.a");
    rows["rows"][0]["key"] = json!("1.a");
    begin["normal"]["lines"][1] = json!("01.a");
    rows["rows"][1]["key"] = json!("01.a");
    let mut viewer = Projection::new(OWNER);
    send(&mut viewer, &begin).unwrap();
    send(&mut viewer, &rows).unwrap();
    let snapshot = send(&mut viewer, &commit).unwrap().unwrap();
    assert!(snapshot.row(&canonical).is_some());
    assert!(snapshot.row(&RowKey::parse("01.a").unwrap()).is_some());
}

#[test]
fn uses_the_active_buffer_and_keeps_the_cursor_in_a_short_viewport() {
    let (mut terminal, mut cache) = fixture();
    terminal.feed(b"PRIMARY\x1b[?1049h\x1b[4;1H").unwrap();
    terminal.feed("界xy".as_bytes()).unwrap();
    let events = capture(&terminal, &mut cache, 5, None);
    let mut viewer = Projection::new(OWNER);
    for event in &events {
        send(&mut viewer, event).unwrap();
    }
    let visible = paint(
        viewer.current().unwrap(),
        Size {
            columns: 5,
            rows: 2,
        },
        "tty",
        CursorMode::Cell,
    )
    .unwrap();
    assert!(visible.contains("界xy"));
    assert!(!visible.contains("PRIMARY"));
    assert!(!visible.contains("\x1b[?25"));
    assert!(visible.contains(";7;"));
    let clipped = paint(
        viewer.current().unwrap(),
        Size {
            columns: 1,
            rows: 2,
        },
        "tty",
        CursorMode::Terminal,
    )
    .unwrap();
    assert!(!clipped.contains('界'));
}

#[test]
fn rejects_wrong_run_incomplete_and_unsafe_rows_before_publishing() {
    let (mut terminal, mut cache) = fixture();
    terminal.feed(b"12345678").unwrap();
    let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
    let mut viewer = Projection::new(OWNER);
    send(&mut viewer, &begin).unwrap();
    assert!(matches!(send(&mut viewer, &commit), Err(Error::Invalid)));
    assert!(viewer.current().is_none());
    assert!(!viewer.has_pending());

    send(&mut viewer, &begin).unwrap();
    let mut wrong_run = commit.clone();
    wrong_run["run_id"] = json!(Uuid::from_u128(3));
    assert!(matches!(send(&mut viewer, &wrong_run), Err(Error::Invalid)));
    assert!(viewer.current().is_none());

    send(&mut viewer, &begin).unwrap();
    let mut unsafe_rows = rows.clone();
    unsafe_rows["rows"][0]["text"] = json!("\x1b0123456");
    assert!(matches!(
        send(&mut viewer, &unsafe_rows),
        Err(Error::Invalid)
    ));
    assert!(viewer.current().is_none());

    send(&mut viewer, &begin).unwrap();
    send(&mut viewer, &rows).unwrap();
    send(&mut viewer, &commit).unwrap();
    let mut stale = begin;
    stale["sequence"] = json!("2");
    assert!(matches!(send(&mut viewer, &stale), Err(Error::Invalid)));
    assert_eq!(viewer.current().unwrap().sequence(), 1);
}

#[test]
fn decodes_the_event_independently_of_order_without_relaxing_the_object_format() {
    let (terminal, mut cache) = fixture();
    let [mut begin, rows, mut commit] = capture(&terminal, &mut cache, 1, None);
    begin.as_object_mut().unwrap().remove("event");
    let late_event = format!(
        r#"{}, "event": "terminal_\u0062egin"}}"#,
        begin.to_string().strip_suffix('}').unwrap()
    );
    let mut viewer = Projection::new(OWNER);
    assert!(viewer.receive(late_event.as_bytes()).unwrap().is_none());
    send(&mut viewer, &rows).unwrap();

    let duplicated = format!(
        r#"{}, "event": "terminal_commit"}}"#,
        commit.to_string().strip_suffix('}').unwrap()
    );
    assert!(matches!(
        viewer.receive(duplicated.as_bytes()),
        Err(Error::Invalid)
    ));
    assert!(viewer.current().is_none());

    let tuple = json!([
        "terminal_commit",
        OWNER.pane_id,
        OWNER.run_id,
        "1",
        null,
        null
    ]);
    assert!(matches!(send(&mut viewer, &tuple), Err(Error::Invalid)));
    commit["unexpected"] = json!(true);
    viewer.receive(late_event.as_bytes()).unwrap();
    send(&mut viewer, &rows).unwrap();
    assert!(matches!(send(&mut viewer, &commit), Err(Error::Invalid)));
    assert!(!viewer.has_pending());
    assert!(viewer.current().is_none());
}

#[test]
fn preserves_combining_marks_on_a_producer_tab_and_rejects_extra_base_glyphs() {
    let (mut terminal, mut cache) = fixture();
    terminal.feed(b"\x1b[1;7H\t").unwrap();
    terminal.feed("\u{0301}".as_bytes()).unwrap();
    let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
    assert!(
        rows["rows"][0]["text"]
            .as_str()
            .unwrap()
            .contains("\t\u{0301}")
    );
    let mut viewer = Projection::new(OWNER);
    send(&mut viewer, &begin).unwrap();
    let mut bad = rows.clone();
    let row = &mut bad["rows"][0];
    row["text"] = json!(format!("A{}", row["text"].as_str().unwrap()));
    let first = row["cells"][0].as_u64().unwrap();
    row["cells"][0] = json!(first + 4);
    assert!(matches!(send(&mut viewer, &bad), Err(Error::Invalid)));
    assert!(viewer.current().is_none());

    send(&mut viewer, &begin).unwrap();
    send(&mut viewer, &rows).unwrap();
    let frame = send(&mut viewer, &commit).unwrap().unwrap();
    let output = paint(
        frame,
        Size {
            columns: 8,
            rows: 5,
        },
        "",
        CursorMode::Terminal,
    )
    .unwrap();
    assert!(!output.contains('\t'));
    assert!(output.contains(" \u{0301}"));
}

#[test]
fn enforces_frame_transaction_and_combined_retention_limits() {
    let (terminal, mut cache) = fixture();
    let [begin, rows, _] = capture(&terminal, &mut cache, 1, None);
    let mut viewer = Projection::new(OWNER);
    assert!(matches!(
        viewer.receive(&vec![b' '; FRAME_BYTES + 1]),
        Err(Error::Limit)
    ));
    send(&mut viewer, &begin).unwrap();
    let mut empty = rows.clone();
    empty["rows"] = json!([]);
    let mut full_frame = serde_json::to_vec(&empty).unwrap();
    full_frame.resize(FRAME_BYTES, b' ');
    for _ in 1..16 {
        assert!(viewer.receive(&full_frame).unwrap().is_none());
    }
    assert!(matches!(viewer.receive(&full_frame), Err(Error::Limit)));
    assert!(!viewer.has_pending());

    send(&mut viewer, &begin).unwrap();
    viewer.pending.as_mut().unwrap().retained_bytes = RETAINED_BYTES;
    assert!(matches!(send(&mut viewer, &rows), Err(Error::Limit)));
    assert!(viewer.current().is_none());
}

#[cfg(target_os = "linux")]
#[test]
fn invalid_or_missing_graphics_does_not_discard_text_commit() {
    let (terminal, mut cache) = fixture();
    let budget = Arc::new(crate::graphics::GraphicsBudget::new());
    let mut projection = Projection::with_graphics(OWNER, budget);
    let [begin, rows, mut commit] = capture(&terminal, &mut cache, 1, None);
    commit["graphics"] =
        json!({"assets": [{"id": "0", "cols": 1, "rows": 1, "data": ""}], "rows": []});
    send(&mut projection, &begin).unwrap();
    send(&mut projection, &rows).unwrap();
    let current = send(&mut projection, &commit).unwrap().unwrap();
    assert_eq!(current.sequence(), 1);
    assert!(current.graphics().is_none());
    let [begin, mut rows, commit] = capture(&terminal, &mut cache, 2, Some(1));
    rows["rows"] = json!([]);
    send(&mut projection, &begin).unwrap();
    send(&mut projection, &rows).unwrap();
    let current = send(&mut projection, &commit).unwrap().unwrap();
    assert_eq!(current.sequence(), 2);
    assert!(current.graphics().is_none());
}

#[cfg(target_os = "linux")]
#[test]
fn unchanged_graphics_reuses_current_asset_and_bad_png_keeps_only_marker() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[17, 33, 99, 255]).unwrap();
        writer.finish().unwrap();
    }
    let mut other_png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut other_png, 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[99, 33, 17, 255]).unwrap();
        writer.finish().unwrap();
    }
    let (terminal, mut cache) = fixture();
    let budget = Arc::new(crate::graphics::GraphicsBudget::new());
    let mut projection = Projection::with_graphics(OWNER, budget.clone());
    let mut previous = None;
    let mut charged = 0;
    for sequence in 1..=5 {
        let [begin, mut rows, mut commit] = capture(
            &terminal,
            &mut cache,
            sequence,
            (sequence > 1).then_some(sequence - 1),
        );
        if sequence > 1 {
            rows["rows"] = json!([]);
        }
        let key = begin["normal"]["lines"][0].clone();
        let data = match sequence {
            3 | 4 => STANDARD.encode(&other_png),
            5 => STANDARD.encode(b"invalid"),
            _ => STANDARD.encode(&png),
        };
        let cols = if sequence == 4 { 2 } else { 1 };
        commit["graphics"] = json!({"assets":[{"id":"1","cols":cols,"rows":1,"data":data}],"rows":[{"key":key,"spans":[{"image":"1","column":0,"length":1,"x":0,"y":0}]}]});
        send(&mut projection, &begin).unwrap();
        send(&mut projection, &rows).unwrap();
        let current = send(&mut projection, &commit).unwrap().unwrap();
        let asset = current.graphics().unwrap().test_asset();
        if sequence == 1 {
            assert!(asset.is_some());
            previous = asset;
            charged = budget.test_used().0;
            assert!(charged > png.len());
            let mut other = Projection::with_graphics(OWNER, budget.clone());
            send(&mut other, &begin).unwrap();
            send(&mut other, &rows).unwrap();
            let other_asset = send(&mut other, &commit)
                .unwrap()
                .unwrap()
                .graphics()
                .unwrap()
                .test_asset();
            assert_ne!(other_asset, asset);
            assert_eq!(budget.test_used().0, charged * 2);
            drop(other);
            assert_eq!(budget.test_used().0, charged);
        }
        if sequence == 2 {
            assert_eq!(asset, previous);
            assert_eq!(budget.test_used().0, charged);
        }
        if sequence == 3 || sequence == 4 {
            assert!(asset.is_some());
            assert_ne!(asset, previous);
            previous = asset;
        }
        if sequence == 5 {
            assert!(asset.is_none());
            assert_eq!(current.sequence(), 5);
            assert_eq!(budget.test_used().0, 0);
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn graphics_plan_requires_complete_visible_cells_and_preserves_wide_text() {
    use crate::{
        graphics::{self, GraphicsMode},
        screen::visible_body,
        tab_layout::Area,
    };
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut png = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png, 1, 1);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().unwrap();
        writer.write_image_data(&[255, 0, 0, 255]).unwrap();
        writer.finish().unwrap();
    }
    let (mut terminal, mut cache) = fixture();
    terminal.feed("界".as_bytes()).unwrap();
    let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
    let key = begin["normal"]["lines"][0].clone();
    let area = Area {
        column: 4,
        row: 2,
        width: 8,
        height: 4,
    };
    for (length, complete) in [(2, true), (1, false)] {
        let mut frame = commit.clone();
        frame["graphics"] = json!({"assets":[{"id":"1","cols":2,"rows":1,"data":STANDARD.encode(&png)}],"rows":[{"key":key,"spans":[{"image":"1","column":0,"length":length,"x":0,"y":0}]}]});
        let mut projection =
            Projection::with_graphics(OWNER, Arc::new(graphics::GraphicsBudget::new()));
        send(&mut projection, &begin).unwrap();
        send(&mut projection, &rows).unwrap();
        let snapshot = send(&mut projection, &frame).unwrap().unwrap();
        let body = visible_body(snapshot, area);
        let plan = graphics::plan(GraphicsMode::Kitty, &[body], &[9]);
        if complete {
            assert_eq!(plan.kitty_ids, [9]);
            assert!(plan.marks[0].cells.is_empty());
        } else {
            assert!(plan.kitty_ids.is_empty());
            assert!(plan.marks[0].cells.is_empty());
            assert!(plan.marks[0].heading);
        }
        let markers = graphics::plan(GraphicsMode::Markers, &[visible_body(snapshot, area)], &[9]);
        assert!(markers.output.is_empty());
        assert!(markers.kitty_ids.is_empty());
        assert!(!markers.paints_sixel);
        assert!(markers.marks[0].heading);
        let clipped = visible_body(snapshot, Area { width: 1, ..area });
        let plan = graphics::plan(GraphicsMode::Kitty, &[clipped], &[9]);
        assert!(plan.kitty_ids.is_empty());
        assert!(plan.marks[0].heading);
        let draw = crate::scrollback::BrowseDraw {
            top: 0,
            left: 1,
            cursor: Some((0, 1)),
            selection: None,
        };
        let body = crate::screen::visible_body_with_viewport(
            snapshot,
            area,
            crate::screen::Viewport::Browse(draw),
        );
        assert_eq!(body.geometry().first_col, 1);
        assert_eq!(
            body.geometry().hit(area.column, area.row),
            Some(crate::screen::BodyHit::Body { row: 0, col: 1 })
        );
        let plan = graphics::plan(GraphicsMode::Kitty, &[body], &[9]);
        assert!(plan.kitty_ids.is_empty());
        if complete {
            assert!(plan.marks[0].heading);
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn graphics_plan_uses_active_buffer_and_excludes_history() {
    use crate::{
        graphics::{self, GraphicsMode},
        screen::visible_body,
        tab_layout::Area,
    };
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut png = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png, 1, 1);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().unwrap();
        writer.write_image_data(&[0, 255, 0, 255]).unwrap();
        writer.finish().unwrap();
    }
    let (mut terminal, mut cache) = fixture();
    terminal
        .feed(b"1\r\n2\r\n3\r\n4\r\n5\r\n\x1b[?1049h")
        .unwrap();
    let [begin, rows, mut commit] = capture(&terminal, &mut cache, 1, None);
    assert!(begin["normal"]["history"].as_u64().unwrap() > 0);
    let history = begin["normal"]["lines"][0].clone();
    let alternate = begin["alternate"]["lines"][0].clone();
    let data = STANDARD.encode(&png);
    let graphics = json!({"assets":[{"id":"1","cols":1,"rows":1,"data":data},{"id":"2","cols":1,"rows":1,"data":data}],"rows":[{"key":history,"spans":[{"image":"1","column":0,"length":1,"x":0,"y":0}]},{"key":alternate,"spans":[{"image":"2","column":0,"length":1,"x":0,"y":0}]}]});
    commit["graphics"] = graphics.clone();
    let mut projection =
        Projection::with_graphics(OWNER, Arc::new(graphics::GraphicsBudget::new()));
    send(&mut projection, &begin).unwrap();
    send(&mut projection, &rows).unwrap();
    let snapshot = send(&mut projection, &commit).unwrap().unwrap();
    let area = Area {
        column: 0,
        row: 1,
        width: 8,
        height: 4,
    };
    let plan = graphics::plan(
        GraphicsMode::Kitty,
        &[visible_body(snapshot, area)],
        &[1, 2],
    );
    assert_eq!(plan.kitty_ids.len(), 1);
    let mut next = begin.clone();
    next["sequence"] = json!("2");
    next["base_sequence"] = json!("1");
    next["alternate_active"] = json!(false);
    let mut next_commit = commit.clone();
    next_commit["sequence"] = json!("2");
    send(&mut projection, &next).unwrap();
    let snapshot = send(&mut projection, &next_commit).unwrap().unwrap();
    let plan = graphics::plan(
        GraphicsMode::Kitty,
        &[visible_body(snapshot, area)],
        &[1, 2],
    );
    assert!(plan.kitty_ids.is_empty());
}

#[cfg(target_os = "linux")]
#[test]
fn metadata_exhaustion_keeps_text_and_later_graphics_recover() {
    use crate::{
        graphics::{self, GraphicsMode},
        screen::visible_body,
        tab_layout::Area,
    };
    let (terminal, mut cache) = fixture();
    let budget = Arc::new(graphics::GraphicsBudget::new());
    let mut projection = Projection::with_graphics(OWNER, budget.clone());
    let [begin, rows, mut commit] = capture(&terminal, &mut cache, 1, None);
    commit["graphics"] = json!({"assets": [], "rows": []});
    send(&mut projection, &begin).unwrap();
    send(&mut projection, &rows).unwrap();
    send(&mut projection, &commit).unwrap();
    let filler = budget.test_exhaust_metadata();
    let mut begin2 = begin.clone();
    begin2["sequence"] = json!("2");
    begin2["base_sequence"] = json!("1");
    let mut commit2 = commit.clone();
    commit2["sequence"] = json!("2");
    send(&mut projection, &begin2).unwrap();
    let snapshot = send(&mut projection, &commit2).unwrap().unwrap();
    let area = Area {
        column: 0,
        row: 1,
        width: 8,
        height: 4,
    };
    let plan = graphics::plan(GraphicsMode::Kitty, &[visible_body(snapshot, area)], &[]);
    assert!(plan.marks[0].heading);
    assert_eq!(snapshot.sequence(), 2);
    drop(filler);
    let mut begin3 = begin2;
    begin3["sequence"] = json!("3");
    begin3["base_sequence"] = json!("2");
    let mut commit3 = commit2;
    commit3["sequence"] = json!("3");
    send(&mut projection, &begin3).unwrap();
    let snapshot = send(&mut projection, &commit3).unwrap().unwrap();
    let plan = graphics::plan(GraphicsMode::Kitty, &[visible_body(snapshot, area)], &[]);
    assert!(!plan.marks[0].heading);
    assert_eq!(snapshot.sequence(), 3);
}

#[cfg(target_os = "linux")]
#[test]
fn large_wire_with_many_valid_spans_draws_within_metadata_budget() {
    use crate::{
        graphics::{self, GraphicsMode},
        screen::visible_body,
        tab_layout::Area,
    };
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut png = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png, 1, 1);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.add_text_chunk("comment".into(), "x".repeat(45_000))
            .unwrap();
        let mut writer = enc.write_header().unwrap();
        writer.write_image_data(&[1, 2, 3, 255]).unwrap();
        writer.finish().unwrap();
    }
    assert!(png.len() <= 48_000);
    let terminal = LiveSession::new(
        LiveConfig {
            cols: 4096,
            rows: 2,
            scrollback: 0,
            ..LiveConfig::default()
        },
        QueryContext::default(),
        ResponseRole::Owner,
    )
    .unwrap();
    let mut cache = RenderCache::default();
    let [begin, rows, mut commit] = capture(&terminal, &mut cache, 1, None);
    let assets: Vec<_> = (1..=8)
        .map(|id| json!({"id":id.to_string(),"cols":1,"rows":1,"data":STANDARD.encode(&png)}))
        .collect();
    let graphics_rows: Vec<_> = (0..2)
        .map(|y| {
            let spans: Vec<_> = (0..4096)
                .map(|x| json!({"image":(x%8+1).to_string(),"column":x,"length":1,"x":0,"y":0}))
                .collect();
            json!({"key":begin["normal"]["lines"][y],"spans":spans})
        })
        .collect();
    commit["graphics"] = json!({"assets":assets,"rows":graphics_rows});
    let encoded = serde_json::to_vec(&commit).unwrap();
    assert!(encoded.len() > 700 * 1024 && encoded.len() <= FRAME_BYTES);
    let mut projection =
        Projection::with_graphics(OWNER, Arc::new(graphics::GraphicsBudget::new()));
    send(&mut projection, &begin).unwrap();
    send(&mut projection, &rows).unwrap();
    let snapshot = projection.receive(&encoded).unwrap().unwrap();
    let body = visible_body(
        snapshot,
        Area {
            column: 0,
            row: 1,
            width: 8,
            height: 2,
        },
    );
    let result = graphics::plan(
        GraphicsMode::Kitty,
        &[body],
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
    );
    assert!(!result.kitty_ids.is_empty());
    assert!(!result.marks[0].heading);
}

#[cfg(target_os = "linux")]
#[test]
fn missing_graphics_clears_previously_drawable_image() {
    use crate::{
        graphics::{self, GraphicsMode},
        screen::visible_body,
        tab_layout::Area,
    };
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[255, 255, 255, 255]).unwrap();
        writer.finish().unwrap();
    }
    let (terminal, mut cache) = fixture();
    let budget = Arc::new(graphics::GraphicsBudget::new());
    let mut projection = Projection::with_graphics(OWNER, budget.clone());
    let [begin, rows, mut commit] = capture(&terminal, &mut cache, 1, None);
    let key = begin["normal"]["lines"][0].clone();
    commit["graphics"] = json!({"assets":[{"id":"1","cols":1,"rows":1,"data":STANDARD.encode(&png)}],"rows":[{"key":key,"spans":[{"image":"1","column":0,"length":1,"x":0,"y":0}]}]});
    let area = Area {
        column: 0,
        row: 1,
        width: 8,
        height: 4,
    };
    send(&mut projection, &begin).unwrap();
    send(&mut projection, &rows).unwrap();
    let current = send(&mut projection, &commit).unwrap().unwrap();
    let plan = graphics::plan(GraphicsMode::Kitty, &[visible_body(current, area)], &[1]);
    assert_eq!(plan.kitty_ids, [1]);
    let marker = graphics::plan(GraphicsMode::Markers, &[visible_body(current, area)], &[1]);
    assert!(marker.output.is_empty());
    assert!(marker.kitty_ids.is_empty());
    assert_eq!(marker.marks[0].cells, [(0, 1)]);
    assert!(!marker.marks[0].heading);
    let text = graphics::plan(GraphicsMode::Text, &[visible_body(current, area)], &[1]);
    assert!(text.output.is_empty() && text.marks.is_empty());
    assert!(budget.test_used().0 > 0);

    let [begin, mut rows, commit] = capture(&terminal, &mut cache, 2, Some(1));
    rows["rows"] = json!([]);
    assert!(commit.get("graphics").is_none());
    send(&mut projection, &begin).unwrap();
    send(&mut projection, &rows).unwrap();
    let current = send(&mut projection, &commit).unwrap().unwrap();
    assert_eq!(current.sequence(), 2);
    assert!(current.graphics().is_none());
    let plan = graphics::plan(GraphicsMode::Kitty, &[visible_body(current, area)], &[1]);
    assert!(plan.kitty_ids.is_empty());
    assert!(plan.output.is_empty());
    let marker = graphics::plan(GraphicsMode::Markers, &[visible_body(current, area)], &[1]);
    assert!(marker.output.is_empty());
    assert!(marker.marks[0].cells.is_empty() && !marker.marks[0].heading);
    assert_eq!(budget.test_used().0, 0);
}

#[test]
fn current_row_metadata_is_required_and_consistent() {
    let (terminal, mut cache) = fixture();
    let [begin, rows, _] = capture(&terminal, &mut cache, 1, None);
    for change in 0..4 {
        let mut bad = rows.clone();
        let row = bad["rows"][0].as_object_mut().unwrap();
        match change {
            0 => {
                row.remove("wide_wrap_pad");
            }
            1 => {
                row.insert("wide_wrap_pad".into(), json!("false"));
            }
            2 => {
                row.insert("wide_wrap_pad".into(), json!(true));
            }
            _ => {
                row.insert("wide_wrap_pad".into(), json!(true));
                row.insert("wrapped".into(), json!(true));
                row.insert("text".into(), json!("       x"));
            }
        }
        let mut projection = Projection::new(OWNER);
        send(&mut projection, &begin).unwrap();
        assert!(send(&mut projection, &bad).is_err());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn scrollback_selection_copy_wrap_unicode_search_and_stale_keys() {
    use crate::scrollback::{
        Browse, BrowseCommand, BrowseEffect, Direction, SearchCommand, SearchStep, SelectUnit,
    };
    let mut terminal = LiveSession::new(
        LiveConfig {
            cols: 4,
            rows: 3,
            scrollback: 8,
            ..LiveConfig::default()
        },
        QueryContext::default(),
        ResponseRole::Owner,
    )
    .unwrap();
    terminal.feed("abc界\r\ne\u{301}Z".as_bytes()).unwrap();
    let mut cache = RenderCache::default();
    let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
    let mut projection = Projection::new(OWNER);
    send(&mut projection, &begin).unwrap();
    send(&mut projection, &rows).unwrap();
    send(&mut projection, &commit).unwrap();
    let snapshot = projection.current().unwrap();
    let mut browse = Browse::open(snapshot, 0, 0, 4, 3);
    browse.apply(
        snapshot,
        4,
        3,
        BrowseCommand::SelectRange {
            from: (1, 1),
            to: (0, 0),
            unit: SelectUnit::Character,
        },
    );
    let candidate = browse.copy_text(snapshot).unwrap();
    assert_eq!(candidate.text, "abc界");
    assert!(browse.validates_copy(snapshot, &candidate.proof));
    browse.apply(
        snapshot,
        4,
        3,
        BrowseCommand::Search(SearchCommand::Start(Direction::Forward)),
    );
    browse.apply(
        snapshot,
        4,
        3,
        BrowseCommand::Search(SearchCommand::Insert("C界".into())),
    );
    let BrowseEffect::Search(mut search) = browse.apply(snapshot, 4, 3, BrowseCommand::Confirm)
    else {
        panic!("search job")
    };
    let range = loop {
        match search.step(snapshot) {
            SearchStep::More => {}
            SearchStep::Found(range) => break range,
            other => panic!("{other:?}"),
        }
    };
    assert!(browse.accept_match(snapshot, range));
    assert_eq!(browse.copy_text(snapshot).unwrap().text, "c界");
    terminal.feed(b"\x1b[1;1HX").unwrap();
    let [begin, rows, commit] = capture(&terminal, &mut cache, 2, Some(1));
    // Delta contains only rows not already retained by the projection.
    let old: std::collections::HashSet<_> = projection
        .current()
        .unwrap()
        .buffer()
        .lines
        .iter()
        .chain(&projection.current().unwrap().header.alternate.lines)
        .cloned()
        .collect();
    let mut rows = rows;
    rows["rows"]
        .as_array_mut()
        .unwrap()
        .retain(|r| !old.contains(&serde_json::from_value::<RowKey>(r["key"].clone()).unwrap()));
    send(&mut projection, &begin).unwrap();
    send(&mut projection, &rows).unwrap();
    send(&mut projection, &commit).unwrap();
    let snapshot = projection.current().unwrap();
    browse.reconcile(snapshot, 4, 3);
    assert!(!browse.validates_copy(snapshot, &candidate.proof));
}

#[cfg(target_os = "linux")]
#[test]
fn browse_geometry_uses_same_rows_for_hits_and_graphics() {
    use crate::scrollback::{Browse, BrowseCommand};
    use crate::{
        screen::{BodyHit, Viewport, visible_body_with_viewport},
        tab_layout::Area,
    };
    let (mut terminal, mut cache) = fixture();
    terminal
        .feed(b"one\r\ntwo\r\nthree\r\nfour\r\nfive")
        .unwrap();
    let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
    let mut projection = Projection::new(OWNER);
    send(&mut projection, &begin).unwrap();
    send(&mut projection, &rows).unwrap();
    send(&mut projection, &commit).unwrap();
    let snapshot = projection.current().unwrap();
    let mut browse = Browse::open(snapshot, 0, 0, 4, 2);
    browse.apply(snapshot, 4, 2, BrowseCommand::ScrollTo { top: 0 });
    let body = visible_body_with_viewport(
        snapshot,
        Area {
            column: 2,
            row: 3,
            width: 5,
            height: 2,
        },
        Viewport::Browse(browse.view(snapshot)),
    );
    let g = body.geometry();
    assert_eq!(g.hit(2, 3), Some(BodyHit::Body { row: 0, col: 0 }));
    assert_eq!(g.hit(6, 3), Some(BodyHit::Rail { row: 0 }));
    assert_eq!(body.rows[0], snapshot.buffer().lines[g.first_row]);
    let mut out = String::new();
    crate::screen::pane_body_visible(&mut out, &body, true).unwrap();
    assert!(out.contains("one"));
}

#[cfg(target_os = "linux")]
#[test]
fn selection_rejects_changed_intermediate_row_and_clamps_top_after_resize() {
    use crate::scrollback::{Browse, BrowseCommand, SelectUnit};
    let (mut terminal, mut cache) = fixture();
    terminal
        .feed(b"one\r\ntwo\r\nthree\r\nfour\r\nfive")
        .unwrap();
    let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
    let mut projection = Projection::new(OWNER);
    send(&mut projection, &begin).unwrap();
    send(&mut projection, &rows).unwrap();
    send(&mut projection, &commit).unwrap();
    let snapshot = projection.current().unwrap();
    let mut browse = Browse::open(snapshot, 0, 0, 8, 2);
    browse.apply(
        snapshot,
        8,
        2,
        BrowseCommand::SelectRange {
            from: (0, 0),
            to: (3, 2),
            unit: SelectUnit::Character,
        },
    );
    let candidate = browse.copy_text(snapshot).unwrap();
    terminal.feed(b"\x1b[1;1HX").unwrap();
    let [begin, mut rows, commit] = capture(&terminal, &mut cache, 2, Some(1));
    let old: std::collections::HashSet<_> = projection
        .current()
        .unwrap()
        .buffer()
        .lines
        .iter()
        .chain(&projection.current().unwrap().header.alternate.lines)
        .cloned()
        .collect();
    rows["rows"]
        .as_array_mut()
        .unwrap()
        .retain(|r| !old.contains(&serde_json::from_value::<RowKey>(r["key"].clone()).unwrap()));
    send(&mut projection, &begin).unwrap();
    send(&mut projection, &rows).unwrap();
    send(&mut projection, &commit).unwrap();
    let snapshot = projection.current().unwrap();
    browse.reconcile(snapshot, 8, 10);
    assert!(!browse.validates_copy(snapshot, &candidate.proof));
    assert_eq!(browse.view(snapshot).top, 0);
}

#[cfg(target_os = "linux")]
#[test]
fn selection_limit_does_not_allow_a_partial_copy() {
    use crate::scrollback::{Browse, BrowseCommand, CopyError, SelectUnit};
    let mut terminal = LiveSession::new(
        LiveConfig {
            cols: 4,
            rows: 2,
            scrollback: 5000,
            ..LiveConfig::default()
        },
        QueryContext::default(),
        ResponseRole::Owner,
    )
    .unwrap();
    for _ in 0..4100 {
        terminal.feed(b"a\r\n").unwrap();
    }
    let mut cache = RenderCache::default();
    let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
    let mut projection = Projection::new(OWNER);
    send(&mut projection, &begin).unwrap();
    send_row_batches(&mut projection, &rows);
    send(&mut projection, &commit).unwrap();
    let snapshot = projection.current().unwrap();
    let mut browse = Browse::open(snapshot, 0, 0, 4, 2);
    browse.apply(
        snapshot,
        4,
        2,
        BrowseCommand::SelectRange {
            from: (0, 0),
            to: (4096, 0),
            unit: SelectUnit::Character,
        },
    );
    assert!(matches!(browse.copy_text(snapshot), Err(CopyError::Limit)));
    browse.apply(
        snapshot,
        4,
        2,
        BrowseCommand::SelectRange {
            from: (0, 0),
            to: (4095, 0),
            unit: SelectUnit::Character,
        },
    );
    assert!(browse.copy_text(snapshot).is_ok());
}

#[cfg(target_os = "linux")]
#[test]
fn copy_and_search_stop_at_their_independent_budgets() {
    use crate::scrollback::{
        Browse, BrowseCommand, BrowseEffect, CopyError, Direction, SearchCommand, SearchStep,
        SelectUnit,
    };
    let mut terminal = LiveSession::new(
        LiveConfig {
            cols: 4096,
            rows: 2,
            scrollback: 270,
            ..LiveConfig::default()
        },
        QueryContext::default(),
        ResponseRole::Owner,
    )
    .unwrap();
    let line = format!("{}\r\n", "a".repeat(4096));
    for _ in 0..260 {
        terminal.feed(line.as_bytes()).unwrap();
    }
    let mut cache = RenderCache::default();
    let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
    let mut projection = Projection::new(OWNER);
    send(&mut projection, &begin).unwrap();
    send_row_batches(&mut projection, &rows);
    send(&mut projection, &commit).unwrap();
    let snapshot = projection.current().unwrap();
    let mut browse = Browse::open(snapshot, 0, 0, 80, 2);
    browse.apply(
        snapshot,
        80,
        2,
        BrowseCommand::SelectRange {
            from: (0, 0),
            to: (16, 4095),
            unit: SelectUnit::Character,
        },
    );
    assert!(matches!(browse.copy_text(snapshot), Err(CopyError::Limit)));
    browse.apply(
        snapshot,
        80,
        2,
        BrowseCommand::Search(SearchCommand::Start(Direction::Forward)),
    );
    browse.apply(
        snapshot,
        80,
        2,
        BrowseCommand::Search(SearchCommand::Insert("z".into())),
    );
    let BrowseEffect::Search(mut job) = browse.apply(snapshot, 80, 2, BrowseCommand::Confirm)
    else {
        panic!("search")
    };
    let mut steps = 0;
    loop {
        steps += 1;
        match job.step(snapshot) {
            SearchStep::More => {}
            SearchStep::Limit => break,
            other => panic!("{other:?}"),
        }
    }
    assert!(steps > 1);
}

#[cfg(target_os = "linux")]
#[test]
fn search_repeats_in_both_directions_and_wraps() {
    use crate::scrollback::{
        Browse, BrowseCommand, BrowseEffect, Direction, SearchCommand, SearchStep, SelectUnit,
    };
    let (mut terminal, mut cache) = fixture();
    terminal.feed(b"one ONE").unwrap();
    let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
    let mut projection = Projection::new(OWNER);
    send(&mut projection, &begin).unwrap();
    send(&mut projection, &rows).unwrap();
    send(&mut projection, &commit).unwrap();
    let snapshot = projection.current().unwrap();
    let mut browse = Browse::open(snapshot, 0, 0, 8, 4);
    browse.apply(
        snapshot,
        8,
        4,
        BrowseCommand::SelectRange {
            from: (0, 0),
            to: (0, 0),
            unit: SelectUnit::Character,
        },
    );
    browse.apply(
        snapshot,
        8,
        4,
        BrowseCommand::Search(SearchCommand::Start(Direction::Forward)),
    );
    browse.apply(
        snapshot,
        8,
        4,
        BrowseCommand::Search(SearchCommand::Insert("one".into())),
    );
    fn finish(snapshot: &Snapshot, browse: &mut Browse, effect: BrowseEffect) -> String {
        let BrowseEffect::Search(mut job) = effect else {
            panic!("search")
        };
        let range = loop {
            match job.step(snapshot) {
                SearchStep::More => {}
                SearchStep::Found(r) => break r,
                other => panic!("{other:?}"),
            }
        };
        assert!(browse.accept_match(snapshot, range));
        browse.copy_text(snapshot).unwrap().text
    }
    let effect = browse.apply(snapshot, 8, 4, BrowseCommand::Confirm);
    assert_eq!(finish(snapshot, &mut browse, effect), "ONE");
    let effect = browse.apply(
        snapshot,
        8,
        4,
        BrowseCommand::Search(SearchCommand::Repeat { reverse: false }),
    );
    assert_eq!(finish(snapshot, &mut browse, effect), "one");
    let effect = browse.apply(
        snapshot,
        8,
        4,
        BrowseCommand::Search(SearchCommand::Repeat { reverse: true }),
    );
    assert_eq!(finish(snapshot, &mut browse, effect), "ONE");
}

#[cfg(target_os = "linux")]
#[test]
fn copy_distinguishes_padding_real_space_and_combining_glyphs() {
    use crate::scrollback::{Browse, BrowseCommand, SelectUnit};
    fn copy(input: &str, end: (usize, usize)) -> String {
        let mut terminal = LiveSession::new(
            LiveConfig {
                cols: 4,
                rows: 3,
                scrollback: 8,
                ..LiveConfig::default()
            },
            QueryContext::default(),
            ResponseRole::Owner,
        )
        .unwrap();
        terminal.feed(input.as_bytes()).unwrap();
        let mut cache = RenderCache::default();
        let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
        let mut projection = Projection::new(OWNER);
        send(&mut projection, &begin).unwrap();
        send(&mut projection, &rows).unwrap();
        send(&mut projection, &commit).unwrap();
        let snapshot = projection.current().unwrap();
        let mut browse = Browse::open(snapshot, 0, 0, 4, 3);
        browse.apply(
            snapshot,
            4,
            3,
            BrowseCommand::SelectRange {
                from: (0, 0),
                to: end,
                unit: SelectUnit::Character,
            },
        );
        browse.copy_text(snapshot).unwrap().text
    }
    assert_eq!(copy("abc界", (1, 1)), "abc界");
    assert_eq!(copy("abc 界", (1, 0)), "abc 界");
    assert_eq!(copy("界e\u{301}\r\nZ", (1, 0)), "界e\u{301}\nZ");
}

#[cfg(target_os = "linux")]
#[test]
fn search_wraps_back_to_a_single_match() {
    use crate::scrollback::{
        Browse, BrowseCommand, BrowseEffect, Direction, SearchCommand, SearchStep, SelectUnit,
    };
    let (mut terminal, mut cache) = fixture();
    terminal.feed(b"only").unwrap();
    let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
    let mut projection = Projection::new(OWNER);
    send(&mut projection, &begin).unwrap();
    send(&mut projection, &rows).unwrap();
    send(&mut projection, &commit).unwrap();
    let snapshot = projection.current().unwrap();
    let mut browse = Browse::open(snapshot, 0, 0, 8, 4);
    browse.apply(
        snapshot,
        8,
        4,
        BrowseCommand::SelectRange {
            from: (0, 0),
            to: (0, 0),
            unit: SelectUnit::Character,
        },
    );
    browse.apply(
        snapshot,
        8,
        4,
        BrowseCommand::Search(SearchCommand::Start(Direction::Forward)),
    );
    browse.apply(
        snapshot,
        8,
        4,
        BrowseCommand::Search(SearchCommand::Insert("only".into())),
    );
    let BrowseEffect::Search(mut job) = browse.apply(snapshot, 8, 4, BrowseCommand::Confirm) else {
        panic!("search")
    };
    let range = loop {
        match job.step(snapshot) {
            SearchStep::More => {}
            SearchStep::Found(r) => break r,
            other => panic!("{other:?}"),
        }
    };
    assert!(browse.accept_match(snapshot, range));
    assert_eq!(browse.copy_text(snapshot).unwrap().text, "only");
}

#[cfg(target_os = "linux")]
#[test]
fn graphics_browse_horizontal_clip_uses_source_and_destination_columns() {
    use crate::{
        graphics::{self, GraphicsMode},
        screen::{Viewport, visible_body_with_viewport},
        scrollback::BrowseDraw,
        tab_layout::Area,
    };
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[255, 0, 0, 255]).unwrap();
        writer.finish().unwrap();
    }
    let (mut terminal, mut cache) = fixture();
    terminal.feed(b"1\r\n2\r\n3\r\n4\r\n5").unwrap();
    let [begin, rows, mut commit] = capture(&terminal, &mut cache, 1, None);
    commit["graphics"] = json!({"assets":[{"id":"1","cols":2,"rows":1,"data":STANDARD.encode(&png)}],
        "rows":[{"key":begin["normal"]["lines"][0],"spans":[{"image":"1","column":2,"length":2,"x":0,"y":0}]}]});
    let mut projection =
        Projection::with_graphics(OWNER, Arc::new(graphics::GraphicsBudget::new()));
    send(&mut projection, &begin).unwrap();
    send(&mut projection, &rows).unwrap();
    let snapshot = send(&mut projection, &commit).unwrap().unwrap();
    let area = Area {
        column: 7,
        row: 3,
        width: 4,
        height: 2,
    };
    let make_body = |left| {
        visible_body_with_viewport(
            snapshot,
            area,
            Viewport::Browse(BrowseDraw {
                top: 0,
                left,
                cursor: None,
                selection: None,
            }),
        )
    };

    // Both image cells are visible: source x=0 is at destination column 7.
    let full = graphics::plan(GraphicsMode::Kitty, &[make_body(2)], &[9]);
    assert_eq!(full.kitty_ids, [9]);
    assert!(full.output.contains("\x1b[4;8H"));
    assert!(full.marks[0].cells.is_empty());

    // The viewport starts at the second source cell (x=1), so no full image
    // is sent and its remaining blank cell is marked at destination column 7.
    let left = graphics::plan(GraphicsMode::Kitty, &[make_body(3)], &[9]);
    assert!(left.kitty_ids.is_empty());
    assert_eq!(left.marks[0].cells, [(7, 3)]);

    // At the other edge only source x=0 is visible at destination column 9.
    let right = graphics::plan(GraphicsMode::Kitty, &[make_body(0)], &[9]);
    assert!(right.kitty_ids.is_empty());
    assert_eq!(right.marks[0].cells, [(9, 3)]);
}

#[cfg(target_os = "linux")]
#[test]
fn native_trailing_tab_is_trimmed_for_copy_search_and_line_end() {
    use crate::scrollback::{
        Browse, BrowseCommand, BrowseEffect, Direction, MoveUnit, SearchCommand, SearchStep,
        SelectUnit,
    };
    let (mut terminal, mut cache) = fixture();
    terminal.feed(b"A\t\r\nZ").unwrap();
    let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
    let mut projection = Projection::new(OWNER);
    send(&mut projection, &begin).unwrap();
    send(&mut projection, &rows).unwrap();
    send(&mut projection, &commit).unwrap();
    let snapshot = projection.current().unwrap();
    let row = snapshot.row(&snapshot.buffer().lines[0]).unwrap();
    assert_eq!(row.columns().nth(1), Some((1, "\t")));
    let mut browse = Browse::open(snapshot, 0, 0, 8, 4);
    browse.apply(
        snapshot,
        8,
        4,
        BrowseCommand::SelectRange {
            from: (0, 0),
            to: (1, 0),
            unit: SelectUnit::Character,
        },
    );
    assert_eq!(browse.copy_text(snapshot).unwrap().text, "A\nZ");
    browse.apply(
        snapshot,
        8,
        4,
        BrowseCommand::SelectRange {
            from: (0, 0),
            to: (0, 0),
            unit: SelectUnit::Character,
        },
    );
    browse.apply(
        snapshot,
        8,
        4,
        BrowseCommand::Move {
            unit: MoveUnit::LineEnd,
            direction: Direction::Forward,
        },
    );
    assert_eq!(browse.view(snapshot).cursor, Some((0, 0)));
    browse.apply(
        snapshot,
        8,
        4,
        BrowseCommand::Search(SearchCommand::Start(Direction::Forward)),
    );
    browse.apply(
        snapshot,
        8,
        4,
        BrowseCommand::Search(SearchCommand::Insert("A ".into())),
    );
    let BrowseEffect::Search(mut job) = browse.apply(snapshot, 8, 4, BrowseCommand::Confirm) else {
        panic!("search")
    };
    loop {
        match job.step(snapshot) {
            SearchStep::More => {}
            SearchStep::NoMatch => break,
            other => panic!("{other:?}"),
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn rail_requires_normal_history_and_browse_cursor_outside_view_is_safe() {
    use crate::{
        screen::{BodyHit, Viewport, pane_cursor_visible, visible_body_with_viewport},
        scrollback::BrowseDraw,
        tab_layout::Area,
    };
    fn inspect(terminal: &LiveSession, expect_rail: bool) {
        let mut cache = RenderCache::default();
        let [begin, rows, commit] = capture(terminal, &mut cache, 1, None);
        let mut projection = Projection::new(OWNER);
        send(&mut projection, &begin).unwrap();
        send(&mut projection, &rows).unwrap();
        send(&mut projection, &commit).unwrap();
        let snapshot = projection.current().unwrap();
        let area = Area {
            column: 2,
            row: 3,
            width: 8,
            height: 2,
        };
        for viewport in [
            Viewport::Live { rail: true },
            Viewport::Browse(BrowseDraw {
                top: 0,
                left: 0,
                cursor: None,
                selection: None,
            }),
        ] {
            let body = visible_body_with_viewport(snapshot, area, viewport);
            assert_eq!(body.geometry().rail.is_some(), expect_rail);
            assert_eq!(body.geometry().body.width, if expect_rail { 7 } else { 8 });
            if !expect_rail {
                assert!(matches!(
                    body.geometry().hit(9, 3),
                    Some(BodyHit::Body { col: 7, .. })
                ));
            }
        }
        let body = visible_body_with_viewport(
            snapshot,
            Area { width: 1, ..area },
            Viewport::Live { rail: true },
        );
        assert!(body.geometry().rail.is_none());
        assert_eq!(body.geometry().body.width, 1);
    }
    let (mut terminal, _) = fixture();
    inspect(&terminal, false);
    terminal.feed(b"1\r\n2\r\n3\r\n4\r\n5\r\n6").unwrap();
    inspect(&terminal, true);
    let mut cache = RenderCache::default();
    let [begin, rows, commit] = capture(&terminal, &mut cache, 1, None);
    let mut projection = Projection::new(OWNER);
    send(&mut projection, &begin).unwrap();
    send(&mut projection, &rows).unwrap();
    send(&mut projection, &commit).unwrap();
    let snapshot = projection.current().unwrap();
    let area = Area {
        column: 2,
        row: 3,
        width: 8,
        height: 4,
    };
    let draw = BrowseDraw {
        top: 1,
        left: 2,
        cursor: Some((0, 0)),
        selection: None,
    };
    let body = visible_body_with_viewport(snapshot, area, Viewport::Browse(draw));
    assert_eq!(body.geometry().thumb_len, 3);
    assert_eq!(body.geometry().thumb_top, 1);
    assert!(body.cursor.is_none());
    let mut cursor = String::new();
    pane_cursor_visible(&mut cursor, &body);
    assert!(cursor.is_empty());
    assert_eq!(
        body.geometry().hit(2, 3),
        Some(BodyHit::Body { row: 1, col: 2 })
    );
    terminal.feed(b"\x1b[?1049hALT").unwrap();
    inspect(&terminal, false);
}
