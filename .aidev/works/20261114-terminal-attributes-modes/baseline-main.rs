use serde_json::{Value, json};
use sodashitsu_terminal::{Color, Config, Session, WidthProfile};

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
        "attrs": p.cells.iter().map(|r| r.iter().map(|c| {let a=c.attributes;let(fm,f)=color(a.foreground);let(bm,b)=color(a.background);json!([fm,f,bm,b,a.bold,a.dim,a.italic,a.underline,false,a.inverse,a.hidden,a.strikethrough,false])}).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "links": p.cells.iter().map(|r| r.iter().map(|c| c.hyperlink.clone()).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "inputModes": {"bracketedPaste":p.bracketed_paste,"applicationCursorKeys":p.application_cursor_keys},
        "alternate": p.alternate, "responses": s.take_native_responses()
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
    let mut s = Session::new(Config {
        cols: c["cols"].as_u64().unwrap() as usize,
        rows: c["rows"].as_u64().unwrap() as usize,
        scrollback: c["scrollback"].as_u64().unwrap() as usize,
        width: profile,
        ..Config::default()
    })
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
        // Appearance belongs to the future compatibility handler; native kernel has no such event.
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
fn main() {
    let source=std::env::args_os().nth(1).expect("oracle path");
    let fixture:Value=serde_json::from_slice(&std::fs::read(source).unwrap()).unwrap();
    let mut cases=Vec::new();
    for (key,profile) in [("Mirror6",WidthProfile::Mirror6),("Replica11",WidthProfile::Replica11)] {
        for c in fixture["cases"].as_array().unwrap() {
            let mut session=run(c,profile,false);let actual=projection(&mut session);let e=expected(c,profile);
            let mut differences=e.as_object().unwrap().keys().filter(|k|e[*k]!=actual[*k]).cloned().collect::<Vec<_>>();differences.sort();
            cases.push(json!({"profile":key,"name":c["name"],"differences":differences,"expected":e,"actual":actual}));
        }
    }
    println!("{}",json!({"note":"Actual shipped finite Session baseline before attribute/mode changes. No claims of full xterm state or live compatibility.","cases":cases}));
}
