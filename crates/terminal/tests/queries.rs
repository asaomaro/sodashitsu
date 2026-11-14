use serde_json::{Value, json};
use sodashitsu_terminal::{
    Appearance, Config, CwdPlatform, Error, HexColor, QueryContext, Session,
};
use std::sync::OnceLock;

fn fixture() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../tools/compat/terminal/query-metadata.json"
        ))
        .unwrap()
    })
}
fn custom(mut context: QueryContext) -> QueryContext {
    context.palette.foreground = HexColor::from_source("#AaBbCc");
    context.palette.background = HexColor::from_source("invalid");
    context.palette.cursor = HexColor::from_source("#123456");
    context.palette.ansi[1] = HexColor::from_source("#AbCdEf");
    context
}
fn run(c: &Value) -> Session {
    let mut context = QueryContext {
        cwd_platform: CwdPlatform::Posix,
        ..QueryContext::default()
    };
    let mut s = Session::new_with_context(
        Config {
            cols: c["cols"].as_u64().unwrap() as usize,
            rows: c["rows"].as_u64().unwrap() as usize,
            scrollback: 8,
            ..Config::default()
        },
        context,
    )
    .unwrap();
    for op in c["ops"].as_array().unwrap() {
        if let Some(text) = op["write"].as_str() {
            s.write(text).unwrap();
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
        if op["palette"].is_string() {
            context = custom(context);
            s.update_context(context).unwrap();
        }
    }
    s
}

#[test]
fn source_query_responses_have_exact_content_order_and_absence() {
    for c in fixture()["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        if !name.starts_with("query-")
            && ![
                "queries",
                "unanswered",
                "pixel-queries",
                "color-queries",
                "appearance-grouped",
            ]
            .contains(&name)
        {
            continue;
        }
        let mut s = run(c);
        assert_eq!(
            json!(s.take_responses()),
            c["expected"]["responses"],
            "{name}"
        );
    }
}

#[test]
fn source_metadata_survives_ris_and_handles_invalid_or_empty_bodies() {
    for c in fixture()["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        if !name.starts_with("metadata-") && !["title-progress-cwd", "osc9-cwd"].contains(&name) {
            continue;
        }
        let s = run(c);
        let m = s.metadata();
        let e = &c["expected"];
        assert_eq!(
            json!([m.title(), m.progress(), m.cwd_hint()]),
            json!([e["title"], e["progress"], e["cwd"]]),
            "{name}"
        );
    }
}

#[test]
fn context_notify_and_partial_osc_checkpoint_restore_without_duplicate_responses() {
    let initial = QueryContext {
        cwd_platform: CwdPlatform::Posix,
        ..QueryContext::default()
    };
    let mut s = Session::new_with_context(
        Config {
            cols: 8,
            rows: 3,
            scrollback: 8,
            ..Config::default()
        },
        initial,
    )
    .unwrap();
    let a = custom(initial);
    s.update_context(a).unwrap();
    s.write(
        "\x1b[c\x1b]2;before\x07\x1b]9;4;1;42\x07\x1b]7;file:///tmp/before\x07\x1b[?2031h\x1b]10;",
    )
    .unwrap();
    let checkpoint = s.checkpoint().unwrap();
    let mut probe = Session::restore(&checkpoint).unwrap();
    assert_eq!(probe.take_responses(), ["\x1b[?1;2c"]);
    probe.write("?\x07").unwrap();
    assert_eq!(probe.take_responses(), ["\x1b]10;rgb:AaAa/BbBb/CcCc\x07"]);
    let mut restored = Session::restore(&checkpoint).unwrap();
    let old = s.metadata();
    let mut b = a;
    b.palette.foreground = HexColor::from_source("#123456");
    b.appearance = Appearance::Light;
    for term in [&mut s, &mut restored] {
        term.update_context(b).unwrap();
        term.write("?\x07").unwrap();
        term.notify_appearance_may_have_changed().unwrap();
        let count = term.operation_count();
        term.notify_appearance_may_have_changed().unwrap();
        assert_eq!(term.operation_count(), count);
        assert_eq!(
            term.take_responses(),
            [
                "\x1b[?1;2c",
                "\x1b]10;rgb:1212/3434/5656\x07",
                "\x1b[?997;2n"
            ]
        );
    }
    assert_eq!(s.metadata(), restored.metadata());
    s.write("\x1b]2;after\x07").unwrap();
    assert_eq!(old.title(), "before");
    assert_eq!(s.metadata().title(), "after");
    assert_eq!(
        old.progress().unwrap().as_ptr(),
        s.metadata().progress().unwrap().as_ptr()
    );
    let mut again = Session::restore(&restored.checkpoint().unwrap()).unwrap();
    assert!(again.take_responses().is_empty());
    again.write("\x1b]10;?\x07\x1bc").unwrap();
    assert_eq!(again.take_responses(), ["\x1b]10;rgb:1212/3434/5656\x07"]);
    assert_eq!(again.metadata().title(), "before");
    again.reset();
    assert_eq!(again.metadata().title(), "");
    assert_eq!(again.metadata().cwd_hint(), None);
    again.write("\x1b]10;?\x07").unwrap();
    assert_eq!(again.take_responses(), ["\x1b]10;rgb:f8f8/f8f8/f2f2\x07"]);
}

#[test]
fn context_and_notify_obey_operation_admission_and_sticky_poison() {
    let mut config = Config::default();
    config.limits.operations = 3;
    let mut s = Session::new(config).unwrap();
    s.write("\x1b[?2031h\x1b]2;before\x07").unwrap();
    let mut context = QueryContext {
        appearance: Appearance::Light,
        ..QueryContext::default()
    };
    s.update_context(context).unwrap();
    s.notify_appearance_may_have_changed().unwrap();
    context.appearance = Appearance::Dark;
    assert_eq!(s.update_context(context), Err(Error::OperationBudget));
    let bytes = s.accepted_input_bytes();
    assert_eq!(s.write("\x1b]2;after\x07"), Err(Error::OperationBudget));
    assert_eq!(s.metadata().title(), "before");
    assert_eq!(s.accepted_input_bytes(), bytes);
    s.notify_appearance_may_have_changed().unwrap();
    assert_eq!(s.operation_count(), 3);
    assert_eq!(s.take_responses(), ["\x1b[?997;2n"]);
    let mut s = Session::new(Config::default()).unwrap();
    assert_eq!(s.write(&"\x1b[6n".repeat(1025)), Err(Error::Poisoned));
    assert_eq!(s.update_context(context), Err(Error::Poisoned));
    assert_eq!(s.notify_appearance_may_have_changed(), Err(Error::Poisoned));
    assert!(s.checkpoint().is_err());
    s.reset();
    assert!(!s.is_poisoned());
}

#[test]
fn windows_context_is_preserved_by_checkpoint_and_new_batch_reset() {
    let context = QueryContext {
        cwd_platform: CwdPlatform::Windows,
        ..QueryContext::default()
    };
    let mut s = Session::new_with_context(Config::default(), context).unwrap();
    s.write("\x1b]9;9;C:/a/../b\x07").unwrap();
    assert_eq!(s.metadata().cwd_hint(), Some("C:\\b"));
    let mut restored = Session::restore(&s.checkpoint().unwrap()).unwrap();
    assert_eq!(restored.metadata(), s.metadata());
    restored.write("\x1b]7;file://host/C:/Users/u\x07").unwrap();
    assert_eq!(restored.metadata().cwd_hint(), Some("C:\\Users\\u"));
    restored.reset();
    restored
        .write("\x1b]9;9;//server/share/a/../b/\x07")
        .unwrap();
    assert_eq!(
        restored.metadata().cwd_hint(),
        Some("\\\\server\\share\\b\\")
    );
}
