use serde_json::{Value, json};
use sodashitsu_terminal::{
    Appearance, Color, Config, CwdPlatform, QueryContext, Session, WidthProfile,
};

fn color(c: Color) -> (u32, i64) {
    match c {
        Color::Default | Color::OtherNamed(_) => (0, -1),
        Color::Standard(n) => (0x1000000, n as i64),
        Color::Indexed(n) => (0x2000000, n as i64),
        Color::Rgb(r, g, b) => (0x3000000, ((r as i64) << 16) | ((g as i64) << 8) | b as i64),
    }
}
fn projection(s: &mut Session) -> Value {
    let p = s.view().projection().unwrap();
    json!({
        "dimensions": [p.dimensions.0,p.dimensions.1], "cursor": [p.cursor.0,p.cursor.1],
        "cells": p.cells.iter().map(|r| r.iter().map(|c| json!([c.text,c.width])).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "attrs": p.cells.iter().map(|r| r.iter().map(|c| {let a=c.attributes;let(fm,f)=color(a.foreground);let(bm,b)=color(a.background);json!([fm,f,bm,b,a.bold,a.dim,a.italic,a.underline,a.blink,a.inverse,a.hidden,a.strikethrough,a.overline])}).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "links": p.cells.iter().map(|r| r.iter().map(|c| c.hyperlink.clone()).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "inputModes": {"bracketedPaste":p.bracketed_paste,"applicationCursorKeys":p.application_cursor_keys},
        "alternate": p.alternate, "responses": s.take_responses()
    })
}
fn expected(c: &Value, profile: WidthProfile) -> Value {
    let s = if profile == WidthProfile::Mirror6 {
        &c["expected"]["state"]
    } else {
        &c["expected"]["tuiWidthOnly"]["state"]
    };
    let b = &s["active"];
    let base = b["baseY"].as_u64().unwrap() as usize;
    let rows = s["rows"].as_u64().unwrap() as usize;
    let lines = &b["lines"].as_array().unwrap()[base..base + rows];
    json!({"dimensions":[s["cols"],s["rows"]],"cursor":[b["cursorX"],b["cursorY"]],
        "cells":lines.iter().map(|r|r["cells"].as_array().unwrap().iter().map(|c|{let glyph=c[0].as_str().unwrap();json!([if glyph.is_empty()&&c[1]!=0 {" "}else{glyph},c[1]])}).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "attrs":lines.iter().map(|r|r["cells"].as_array().unwrap().iter().map(|c|Value::Array(c.as_array().unwrap()[2..].to_vec())).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "links":s["activeLinks"].as_array().unwrap()[base..base+rows],"inputModes":s["inputModes"],"alternate":b["type"]=="alternate","responses":c["expected"]["responses"]})
}
fn run(c: &Value, profile: WidthProfile, split: bool) -> Session {
    let mut context = QueryContext {
        cwd_platform: CwdPlatform::Posix,
        ..QueryContext::default()
    };
    let mut s = Session::new_with_context(
        Config {
            cols: c["cols"].as_u64().unwrap() as usize,
            rows: c["rows"].as_u64().unwrap() as usize,
            scrollback: c["scrollback"].as_u64().unwrap() as usize,
            width: profile,
            ..Config::default()
        },
        context,
    )
    .unwrap();
    for op in c["ops"].as_array().unwrap() {
        if let Some(text) = op["write"].as_str() {
            if split {
                for ch in text.chars() {
                    s.write(ch.encode_utf8(&mut [0; 4])).unwrap();
                }
            } else {
                s.write(text).unwrap();
            }
        }
        if let Some(size) = op["resize"].as_array() {
            s.resize(
                size[0].as_u64().unwrap() as usize,
                size[1].as_u64().unwrap() as usize,
            )
            .unwrap();
        }
        if let Some(appearance) = op["appearance"].as_str() {
            context.appearance = if appearance == "light" {
                Appearance::Light
            } else {
                Appearance::Dark
            };
            s.update_context(context).unwrap();
            s.notify_appearance_may_have_changed().unwrap();
        }
    }
    s
}
fn native_full(s: &Session) -> impl std::fmt::Debug + PartialEq + use<> {
    let v = s.view();
    (
        v.native_mode_bits(),
        [v.normal(), v.alternate()].map(|b| {
            (
                b.cursor(),
                b.line_range()
                    .map(|y| {
                        (
                            b.wrapped(y),
                            b.wrapped_from_previous(y),
                            (0..b.columns())
                                .map(|x| b.cell(y, x).unwrap().to_owned())
                                .collect::<Vec<_>>(),
                        )
                    })
                    .collect::<Vec<_>>(),
            )
        }),
    )
}
#[test]
fn fixed_original_matrix_and_split_checkpoint_replay() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../tools/compat/terminal/attributes-modes.json"
    ))
    .unwrap();
    let known: Value = serde_json::from_str(include_str!(
        "../../../tools/compat/terminal/known-differences.json"
    ))
    .unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 92);
    for (key, profile) in [
        ("Mirror6", WidthProfile::Mirror6),
        ("Replica11", WidthProfile::Replica11),
    ] {
        assert_eq!(known[key].as_object().unwrap().len(), cases.len());
        for c in cases {
            let name = c["name"].as_str().unwrap();
            let mut s = run(c, profile, false);
            let mut split = run(c, profile, true);
            assert_eq!(
                native_full(&s),
                native_full(&split),
                "split state {key}/{name}"
            );
            let checkpoint = s.checkpoint().unwrap();
            let mut restored = Session::restore(&checkpoint).unwrap();
            assert_eq!(
                native_full(&s),
                native_full(&restored),
                "checkpoint {key}/{name}"
            );
            let actual = projection(&mut s);
            assert_eq!(
                actual,
                projection(&mut restored),
                "restore replies {key}/{name}"
            );
            assert_eq!(
                actual,
                projection(&mut split),
                "split projection {key}/{name}"
            );
            let e = expected(c, profile);
            let mut differences = e
                .as_object()
                .unwrap()
                .keys()
                .filter(|k| e[*k] != actual[*k])
                .cloned()
                .collect::<Vec<_>>();
            differences.sort();
            assert_eq!(
                json!(differences),
                known[key][name],
                "native differences changed {key}/{name}"
            );
        }
    }
}
#[test]
fn profile_selection_and_ris_use_original_widths() {
    // Exhaustive run checks are done below inside the library; here exercise profile selection,
    // RIS preservation and zero-width composition through the actual parser.
    for (profile, cursor) in [(WidthProfile::Mirror6, 5), (WidthProfile::Replica11, 7)] {
        let mut s = Session::new(Config {
            cols: 16,
            rows: 2,
            scrollback: 0,
            width: profile,
            ..Config::default()
        })
        .unwrap();
        s.write("A😀🙂🫠B").unwrap();
        assert_eq!(s.view().active().cursor().0, cursor);
        s.write("\x1bcA😀🙂🫠B").unwrap();
        assert_eq!(s.view().active().cursor().0, cursor);
    }
}
