use super::*;
use crate::graph_links::{ApprovalMode, Busy, Link, Transition};
use uuid::Uuid;

fn link(prompt: &str, lines: Option<u16>) -> Link {
    Link {
        id: Uuid::from_u128(1),
        from: super::super::Endpoint::Local(Uuid::from_u128(2)),
        to: super::super::Endpoint::Local(Uuid::from_u128(3)),
        rule: Rule::Trigger {
            on: Transition::Done,
            prompt: prompt.into(),
            output_lines: lines,
            when_busy: Busy::Wait,
        },
        limit: 10,
        paused: false,
        usage: Default::default(),
    }
}

fn text(prompt: &str, lines: Option<u16>, tail: &[&str], budget: usize) -> Result<String, Error> {
    TriggerLink::new(&link(prompt, lines), false)
        .unwrap()
        .trigger_text(tail, budget)
}

#[test]
fn removes_escape_sequences_controls_and_bidi_as_literal_text() {
    let input = concat!(
        "\x1b[31m見\x1b[0mて\t",
        "\x1b]8;;hidden invalid\x07",
        "\x1bPhidden dcs\x1b\\",
        "\u{009b}10;20H\u{009d}hidden c1 osc\u{009c}",
        "\u{0090}hidden c1 dcs\x1b\\",
        "\u{009f}hidden c1 apc\u{009c}",
        "\u{200e}\u{202e}\u{2069}\u{061c}\x01\x08\u{0085}\x7f",
        "安全\r\n続き🧪"
    );
    assert_eq!(plain_text(input), "見て\t安全\n続き🧪");
    assert_eq!(plain_text("safe\x1b]unfinished"), "safe");
    assert_eq!(plain_text("safe\x1b["), "safe");
    assert_eq!(plain_text("safe\x1b(Ｂ"), "safeＢ");
    assert_eq!(plain_text("first\u{2029}second"), "firstsecond");
}

#[test]
fn chooses_the_requested_tail_then_trims_blank_lines_and_row_end_space() {
    let tail = [
        "not in the tail",
        "",
        "一行目 \t",
        "",
        "最後\t ",
        "\x1b[2K  ",
        "",
    ];
    assert_eq!(
        text("前\n{output}\n後", Some(6), &tail, 1024),
        Ok("前\n一行目\n\n最後\n後".into())
    );
    assert_eq!(text("{output}", Some(1), &tail, 1024), Err(Error::Invalid));
    let rows = vec!["同じ行"; 501];
    assert_eq!(
        text("{output}", Some(500), &rows, DELIVERY_BYTES)
            .unwrap()
            .lines()
            .count(),
        500
    );
}

#[test]
fn disabled_or_empty_tail_replaces_each_slot_without_sending_a_blank_instruction() {
    let unsafe_tail = ["text that must not be read\x1b[31m"];
    for (lines, tail) in [(None, &unsafe_tail[..]), (Some(1), &["\x1b[2J\t"][..])] {
        assert_eq!(
            text("left{output}right{output}", lines, tail, 32),
            Ok("leftright".into())
        );
        assert_eq!(
            text("{output}\t {output}", lines, tail, 32),
            Err(Error::Invalid)
        );
    }
    assert_eq!(
        text("\x1b]title\x07見て{output}", None, &[], 32),
        Ok("見て".into())
    );
}

#[test]
fn without_a_slot_appends_or_uses_the_tail_as_the_only_body() {
    assert_eq!(
        text("見て", Some(1), &["最後"], 64),
        Ok("見て\n\n最後".into())
    );
    assert_eq!(text("\t ", Some(1), &["最後"], 64), Ok("最後".into()));
    assert_eq!(text("見て", Some(1), &["最後"], 6), Ok("見て".into()));
    assert_eq!(text("見て", Some(1), &["最後"], 5), Err(Error::Limit));
    assert_eq!(
        text("abcd{output}ef", Some(1), &["text"], 5),
        Err(Error::Limit)
    );
}

#[test]
fn a_full_final_line_is_preserved_with_an_exact_omitted_byte_count() {
    let prefix = format!("{}\n", "あ".repeat(80));
    let tail = format!("{prefix}最後🧪");
    let prior = omission(prefix.len());
    let budget = prior.len() + "最後🧪".len();
    let output = output_text(&[&tail], 0, budget);
    assert_eq!(output, format!("{prior}最後🧪"));
    assert_eq!(output.len(), budget);
}

#[test]
fn tiny_output_budget_fits_only_whole_unicode_chars() {
    assert_eq!(output_text(&["aaaa🧪"], 0, 5), "a🧪");
    assert_eq!(output_text(&["aaaa🧪"], 0, 4), "🧪");
    assert_eq!(output_text(&["aaaa🧪"], 0, 3), "");
    assert_eq!(output_text(&["aaaa🧪"], 0, 0), "");
    assert_eq!(
        text("a{output}b{output}", Some(1), &["abc🧪"], 11),
        Ok("a🧪b🧪".into())
    );
    assert_eq!(
        text("{output}", Some(1), &["abc🧪"], 3),
        Err(Error::Invalid)
    );
}

#[test]
fn slots_share_a_global_budget_and_each_insertion_has_an_independent_cap() {
    let tail = format!(
        "{}
残る行",
        "前".repeat(OUTPUT_BYTES / 2)
    );
    let once = text("確認: {output}", Some(1), &[&tail], usize::MAX).unwrap();
    let content = once.strip_prefix("確認: ").unwrap();
    assert!(content.len() <= OUTPUT_BYTES);
    assert!(content.starts_with("（画面の末尾が長いので、"));
    assert!(content.ends_with("残る行"));

    let slots = 20;
    let prompt = format!("{}終", "{output}X".repeat(slots));
    let output = text(&prompt, Some(1), &[&tail], usize::MAX).unwrap();
    assert!(output.len() <= DELIVERY_BYTES);
    assert_eq!(output.matches("残る行").count(), slots);
    assert!(output.ends_with("X終"));
}

#[test]
fn approval_does_not_build_a_trigger_message() {
    let mut link = link("", None);
    link.rule = Rule::Approval {
        mode: ApprovalMode::Notify,
        output_lines: 1,
    };
    assert_eq!(
        TriggerLink::new(&link, false)
            .unwrap()
            .trigger_text(&["例"], 64),
        Err(Error::Invalid)
    );
}

#[test]
fn local_approval_notice_uses_the_current_label_and_bounded_plain_tail() {
    let mut link = link("", None);
    link.rule = Rule::Approval {
        mode: ApprovalMode::Notify,
        output_lines: 2,
    };
    let notice = TriggerLink::new(&link, false).unwrap();
    assert_eq!(notice.delivery_output_lines(), Some(2));
    assert!(notice.waits_for_busy_destination());
    let text = notice
        .delivery_text(
            "元\x1b[31m\n\t担当\u{202e}",
            &["以前", "\x1b[32m承認の確認\x1b[0m", "次の行 🧪"],
            4096,
        )
        .unwrap();
    assert_eq!(
        text,
        format!(
            "配下 元 担当（{}）が承認待ちです。画面の末尾（2 行）:\n\n承認の確認\n次の行 🧪\n\n返答は利用者が行います（あなたは答えないでください）。",
            link.from
        )
    );
    let long = format!("{}末尾🧪", "行".repeat(2000));
    let bounded = notice.delivery_text("", &[&long], 310).unwrap();
    assert!(bounded.starts_with("配下 pane 00000000（"));
    assert!(bounded.contains("末尾🧪\n\n返答は利用者"));
    assert!(bounded.len() <= 310);
    assert_eq!(notice.delivery_text("", &[], 10), Err(Error::Limit));

    link.rule = Rule::Approval {
        mode: ApprovalMode::Delegate,
        output_lines: 2,
    };
    let delegate = TriggerLink::new(&link, false).unwrap();
    let fallback = delegate.delivery_text("端末", &["確認"], 4096).unwrap();
    assert!(fallback.ends_with("返答は利用者が行います（あなたは答えないでください）。"));
    let request = Uuid::from_u128(10);
    let (text, history_end) = delegate
        .delegated_approval_text("端末", &["確認"], request, 4096)
        .unwrap();
    assert!(text.contains(&format!("`sodactl agent reply-approval {request} approve`")));
    assert!(text.contains(&format!("`sodactl agent reply-approval {request} cancel`")));
    assert!(text[..history_end].ends_with("確認"));
    assert!(!text[..history_end].contains(&request.to_string()));
    assert!(delegate.waits_for_busy_destination());
    assert_eq!(
        delegate.delegated_approval_text("", &[], request, 32),
        Err(Error::Limit)
    );
}

#[test]
fn sequences_can_cross_rows_and_bell_only_closes_osc() {
    let tail = [
        "visible \x1b]secret first OSC",
        "secret OSC end\x07\u{0090}secret first DCS\x07",
        "secret after bell\u{009c}後ろ",
    ];
    assert_eq!(
        text("{output}", Some(3), &tail, 1024),
        Ok("visible 後ろ".into())
    );
    assert_eq!(
        text(
            "{output}",
            Some(2),
            &["安全\u{009d}OSC", "hidden\x07次"],
            64
        ),
        Ok("安全次".into())
    );
}

#[test]
fn removing_controls_from_the_body_cannot_make_an_output_slot() {
    assert_eq!(
        text("記号 {out\u{200e}put}", Some(1), &["末尾"], 128),
        Ok("記号 {output}\n\n末尾".into())
    );
}

#[test]
fn a_long_line_and_whitespace_keep_only_the_bounded_suffix() {
    let long_line = format!("{} 最終行", "前".repeat(OUTPUT_BYTES));
    let trailing = " \t".repeat(OUTPUT_BYTES);
    let rows = [&*long_line, &*trailing];
    let marker = omission(long_line.len() - "最終行".len());
    assert_eq!(
        output_text(&rows, 0, marker.len() + "最終行".len()),
        format!("{marker}最終行")
    );
    assert_eq!(output_text(&rows, 0, 0), "");
    let mut suffix = Suffix::new(11);
    suffix.extend(long_line.as_bytes());
    assert_eq!(suffix.bytes.len(), 11);
    assert_eq!(suffix.total, long_line.len());
}

#[test]
fn an_escape_opened_before_the_selected_tail_does_not_leak_into_it() {
    let rows = ["not selected \x1b]secret start", "secret end\x07見える結果"];
    assert_eq!(
        text("{output}", Some(1), &rows, 64),
        Ok("見える結果".into())
    );
    assert_eq!(text("固定文", None, &rows, 64), Ok("固定文".into()));
    assert_eq!(
        text(
            "前\x1b]legacy {output} secret\x07後",
            Some(1),
            &["資料"],
            80
        ),
        Ok("前資料後".into())
    );
}

#[test]
fn csi_continues_across_formatting_and_stops_on_explicit_cancellation() {
    let lines = ["前\x1b[1;", "\t3\x7f1m後"];
    assert_eq!(text("{output}", Some(2), &lines, 128), Ok("前後".into()));
    assert_eq!(text("{output}", Some(1), &lines, 128), Ok("後".into()));
    assert_eq!(plain_text("前\x1b\t[1;\n31m後"), "前後");
    assert_eq!(plain_text("前\u{009b}1;\x18普通の文"), "前普通の文");
    assert_eq!(plain_text("前\x1b[1;\x1b[0m後"), "前後");
    assert_eq!(plain_text("前\x1b]hidden\x1a後"), "前後");
}
