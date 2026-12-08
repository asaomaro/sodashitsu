use sodashitsu_machines::{
    RemoteDirectory, ResumeToken,
    control::{
        CAPABILITIES, ChannelKind, Control, ErrorCode, OPERATOR_REQUESTS_CAPABILITY, Reason, Role,
    },
    wire::{Decoder, Encoder, Kind},
};

#[test]
fn dedicated_operator_request_channel_and_advertised_capability_are_typed() {
    let open = Control::Open {
        request_id: id(2),
        realm_id: id(3),
        kind: ChannelKind::OperatorRequests,
    };
    let raw = open.encode().unwrap();
    assert!(matches!(
        Control::parse(open.kind(), &raw).unwrap(),
        Control::Open { request_id, realm_id, kind: ChannelKind::OperatorRequests }
            if request_id == id(2) && realm_id == id(3)
    ));
    assert!(
        std::str::from_utf8(&raw)
            .unwrap()
            .contains("\"kind\":\"operator-requests\"")
    );
    assert!(CAPABILITIES.contains(&OPERATOR_REQUESTS_CAPABILITY));
    let hello = Control::Hello {
        server_instance_id: id(1),
        capabilities: vec![
            "workspace-v1".into(),
            "terminal-v1".into(),
            OPERATOR_REQUESTS_CAPABILITY.into(),
        ],
    };
    let encoded = hello.encode().unwrap();
    assert!(matches!(
        Control::parse(Kind::Hello, &encoded).unwrap(),
        Control::Hello { capabilities, .. }
            if capabilities == ["workspace-v1", "terminal-v1", OPERATOR_REQUESTS_CAPABILITY]
    ));
}
use uuid::Uuid;
fn id(n: u128) -> Uuid {
    Uuid::from_u128(0xa0000000000040008000000000000000 | n)
}
fn decode(bytes: &[u8]) -> sodashitsu_machines::wire::Frame {
    let (n, frame) = Decoder::new().push(bytes).unwrap();
    assert_eq!(n, bytes.len());
    frame.unwrap()
}
fn controls() -> Vec<Control> {
    vec![
        Control::Connect {
            state_dir: RemoteDirectory::parse("/srv/制作 作業").unwrap(),
        },
        Control::Attach {
            expected_instance_id: id(1),
        },
        Control::Hello {
            server_instance_id: id(1),
            capabilities: CAPABILITIES.iter().map(|s| s.to_string()).collect(),
        },
        Control::RealmOpen {
            request_id: id(2),
            role: Role::TerminalClient,
        },
        Control::RealmReady {
            request_id: id(2),
            role: Role::Summary,
            realm_id: id(3),
            resume_token: ResumeToken::from_bytes([7; 32]),
            remaining_ms: 86_400_000,
        },
        Control::RealmResume {
            request_id: id(2),
            realm_id: id(3),
            resume_token: ResumeToken::from_bytes([7; 32]),
        },
        Control::RealmClose {
            request_id: id(2),
            realm_id: id(3),
        },
        Control::RealmClosed {
            request_id: id(2),
            realm_id: id(3),
        },
        Control::Open {
            request_id: id(2),
            realm_id: id(3),
            kind: ChannelKind::Http,
        },
        Control::Opened { request_id: id(2) },
        Control::Window { consumed: 65536 },
        Control::HalfClose,
        Control::Close {
            reason: Reason::Cancelled,
        },
        Control::Closed,
        Control::Ping { id: id(4) },
        Control::Pong { id: id(4) },
        Control::Error {
            request_id: id(2),
            code: ErrorCode::Unauthorized,
        },
        Control::Goaway {
            reason: Reason::Unavailable,
        },
    ]
}
#[test]
fn all_control_kinds_and_binary_data_roundtrip() {
    let mut encoder = Encoder::new();
    let mut decoder = Decoder::new();
    let mut seq = 1;
    for control in controls() {
        let payload = control.encode().unwrap();
        let bytes = encoder.encode_control(id(9), &control).unwrap();
        let (n, frame) = decoder.push(&bytes).unwrap();
        let frame = frame.unwrap();
        assert_eq!(n, bytes.len());
        assert_eq!(frame.sequence(), seq);
        assert_eq!(frame.channel_id(), id(9));
        assert_eq!(frame.kind(), control.kind());
        assert_eq!(frame.control().unwrap().encode().unwrap(), payload);
        seq += 1;
    }
    let data = vec![0, 255, 13, 10, 0, 128];
    let bytes = encoder.encode(Kind::Data, id(10), &data).unwrap();
    let (_, frame) = decoder.push(&bytes).unwrap();
    assert_eq!(frame.unwrap().payload(), data);
    decoder.eof().unwrap();
    assert!(decoder.push(&[]).is_err());
}
#[test]
fn frame_header_exact_endian_and_no_browser_credentials() {
    let mut encoder = Encoder::new();
    let bytes = encoder.encode(Kind::Data, id(1), &[0, 255]).unwrap();
    assert_eq!(&bytes[..12], b"SDB1\x0b\0\0\0\0\0\0\x02");
    assert_eq!(&bytes[12..28], id(1).as_bytes());
    assert_eq!(&bytes[28..36], &1u64.to_be_bytes());
    assert_eq!(&bytes[36..], &[0, 255]);
    let secret = ResumeToken::from_bytes([7; 32]);
    let text = secret.wire_text();
    assert_eq!(text.len(), 43);
    assert!(ResumeToken::parse(&text).unwrap().matches(&secret));
    assert!(!secret.matches(&ResumeToken::from_bytes([8; 32])));
    for invalid in [
        "",
        "secret",
        &format!("{text}="),
        &text[..42],
        &format!("{}d", &text[..42]),
    ] {
        assert!(ResumeToken::parse(invalid).is_err(), "{invalid}");
    }
}
#[test]
fn fragmented_and_coalesced_streams_consume_exactly_one_frame() {
    for control in controls() {
        let bytes = Encoder::new().encode_control(id(9), &control).unwrap();
        for split in 0..bytes.len() {
            let mut decoder = Decoder::new();
            let (n, first) = decoder.push(&bytes[..split]).unwrap();
            assert_eq!(n, split);
            assert!(first.is_none());
            let (n, second) = decoder.push(&bytes[split..]).unwrap();
            assert_eq!(n, bytes.len() - split);
            assert_eq!(second.unwrap().payload(), control.encode().unwrap());
            decoder.eof().unwrap();
        }
        let mut decoder = Decoder::new();
        let mut got = 0;
        for byte in &bytes {
            let (n, frame) = decoder.push(&[*byte]).unwrap();
            assert_eq!(n, 1);
            if frame.is_some() {
                got += 1;
            }
        }
        assert_eq!(got, 1);
        decoder.eof().unwrap();
    }
    let mut enc = Encoder::new();
    let a = enc.encode(Kind::Data, id(1), b"a").unwrap();
    let b = enc.encode(Kind::Data, id(2), b"b").unwrap();
    let both = [a.clone(), b.clone()].concat();
    let mut d = Decoder::new();
    let (n, f) = d.push(&both).unwrap();
    assert_eq!(n, a.len());
    assert_eq!(f.unwrap().payload(), b"a");
    let (n, f) = d.push(&both[n..]).unwrap();
    assert_eq!(n, b.len());
    assert_eq!(f.unwrap().payload(), b"b");
}
#[test]
fn premature_eof_and_malformed_header_poison_the_link() {
    let valid = Encoder::new().encode(Kind::Data, id(1), b"body").unwrap();
    for n in 1..valid.len() {
        let mut d = Decoder::new();
        assert!(d.push(&valid[..n]).unwrap().1.is_none());
        assert!(d.eof().is_err());
        assert!(d.push(&valid[n..]).is_err());
    }
    let mut cases = Vec::new();
    for (i, b) in [
        (0, b'X'),
        (3, b'0'),
        (4, 0),
        (4, 20),
        (5, 1),
        (6, 1),
        (7, 1),
    ] {
        let mut c = valid.clone();
        c[i] = b;
        cases.push(c);
    }
    let mut c = valid.clone();
    c[12..28].fill(0);
    cases.push(c);
    for seq in [0u64, 2, u64::MAX] {
        let mut c = valid.clone();
        c[28..36].copy_from_slice(&seq.to_be_bytes());
        cases.push(c);
    }
    let mut c = valid.clone();
    c[8..12].copy_from_slice(&u32::MAX.to_be_bytes());
    cases.push(c);
    for c in cases {
        let mut d = Decoder::new();
        assert!(d.push(&c).is_err());
        assert!(d.push(&valid).is_err());
        assert!(d.eof().is_err());
    }
    let mut d = Decoder::new();
    d.push(&valid).unwrap();
    assert!(d.push(&valid).is_err());
}
#[test]
fn payload_limits_and_rejected_encode_do_not_advance_sequence() {
    let mut enc = Encoder::new();
    assert!(enc.encode(Kind::Data, Uuid::nil(), b"x").is_err());
    assert!(enc.encode(Kind::Data, id(1), b"").is_err());
    assert!(enc.encode(Kind::Data, id(1), &vec![0; 16385]).is_err());
    assert_eq!(
        decode(&enc.encode(Kind::Data, id(1), &vec![0; 16384]).unwrap()).sequence(),
        1
    );
    assert!(enc.encode(Kind::HalfClose, id(1), b"x").is_err());
    assert!(enc.encode(Kind::Closed, id(1), b"x").is_err());
    assert!(enc.encode(Kind::Window, id(1), &[1; 7]).is_err());
    assert!(enc.encode(Kind::Window, id(1), &[0; 8]).is_err());
    let long = Control::Connect {
        state_dir: RemoteDirectory::parse(&format!("/{}", "x".repeat(4095))).unwrap(),
    };
    assert!(Encoder::new().encode_control(id(9), &long).is_ok());
}
#[test]
fn controls_reject_aliases_unknown_duplicate_shape_version_and_limits() {
    let p = id(1).to_string();
    let r = id(2).to_string();
    let cases = vec![
        (
            Kind::Attach,
            format!(r#"{{"version":2,"expected_instance_id":"{p}"}}"#),
        ),
        (
            Kind::Attach,
            format!(r#"{{"version":1,"expected_instance_id":"{p}","uid":0}}"#),
        ),
        (
            Kind::RealmOpen,
            format!(r#"{{"request_id":"{r}","role":"terminal"}}"#),
        ),
        (
            Kind::RealmOpen,
            format!(r#"{{"request_id":"{r}","role":"summary","role":"summary"}}"#),
        ),
        (
            Kind::RealmOpen,
            format!(
                r#"{{"request_id":"{}","role":"summary"}}"#,
                p.to_uppercase()
            ),
        ),
        (
            Kind::Open,
            format!(r#"{{"request_id":"{r}","realm_id":"{p}","kind":"renderer"}}"#),
        ),
        (
            Kind::Opened,
            format!(r#"{{"request_id":"{r}","credit":65537}}"#),
        ),
        (
            Kind::Opened,
            format!(r#"{{"request_id":"{r}","credit":65536,"cookie":"secret"}}"#),
        ),
        (Kind::Close, r#"{"reason":"free remote stderr"}"#.into()),
        (
            Kind::Error,
            format!(r#"{{"request_id":"{r}","code":"custom"}}"#),
        ),
        (
            Kind::Ping,
            r#"{"id":"00000000-0000-0000-0000-000000000000"}"#.into(),
        ),
        (Kind::Ping, "[]".into()),
        (Kind::Ping, " ".repeat(4097)),
    ];
    for (kind, payload) in cases {
        assert!(
            Control::parse(kind, payload.as_bytes()).is_err(),
            "{kind:?} {payload}"
        );
        assert!(
            Encoder::new()
                .encode(kind, id(9), payload.as_bytes())
                .is_err()
        );
    }
    // An invalid control cannot escape the decoder merely because its header is well formed.
    let mut bytes = Encoder::new()
        .encode_control(id(9), &Control::Ping { id: id(1) })
        .unwrap();
    let payload = format!(r#"{{"id":"{p}","extra":true}}"#);
    bytes.truncate(36);
    bytes[8..12].copy_from_slice(&(payload.len() as u32).to_be_bytes());
    bytes.extend_from_slice(payload.as_bytes());
    assert!(Decoder::new().push(&bytes).is_err());
}
#[test]
fn hello_capabilities_are_real_ordered_unique_and_versioned() {
    let make = |caps: Vec<&str>, version: u8| {
        serde_json::to_vec(&serde_json::json!({"version":1,"api_version":version,"server_instance_id":id(1),"capabilities":caps})).unwrap()
    };
    assert!(Control::parse(Kind::Hello, &make(vec!["workspace-v1", "terminal-v1"], 1)).is_ok());
    for caps in [
        vec![],
        vec!["workspace-v1"],
        vec!["terminal-v1", "workspace-v1"],
        vec!["workspace-v1", "terminal-v1", "terminal-v1"],
        vec!["workspace-v1", "terminal-v1", "operator-v1"],
        vec![
            "workspace-v1",
            "terminal-v1",
            "agent-observe-v1",
            "files-read-v1",
        ],
    ] {
        assert!(Control::parse(Kind::Hello, &make(caps, 1)).is_err());
    }
    assert!(Control::parse(Kind::Hello, &make(vec!["workspace-v1", "terminal-v1"], 2)).is_err());
    assert!(
        Control::Hello {
            server_instance_id: Uuid::nil(),
            capabilities: vec!["workspace-v1".into(), "terminal-v1".into()]
        }
        .encode()
        .is_err()
    );
    assert!(
        Control::Hello {
            server_instance_id: id(1),
            capabilities: vec!["x".repeat(8192); 6]
        }
        .encode()
        .is_err()
    );
}
#[test]
fn realm_ttl_and_resume_tokens_cannot_use_unbounded_or_general_fields() {
    for ttl in [0, 86_400_001, u64::MAX] {
        assert!(
            Control::RealmReady {
                request_id: id(1),
                role: Role::TerminalClient,
                realm_id: id(2),
                resume_token: ResumeToken::from_bytes([7; 32]),
                remaining_ms: ttl
            }
            .encode()
            .is_err()
        );
    }
    let control = Control::RealmResume {
        request_id: id(1),
        realm_id: id(2),
        resume_token: ResumeToken::from_bytes([7; 32]),
    };
    let s = String::from_utf8(control.encode().unwrap()).unwrap();
    for bad in [
        s.replace("resume_token", "cookie"),
        s.replace("resume_token", "resumeToken"),
        s.replace(&id(1).to_string(), "00000000-0000-0000-0000-000000000000"),
    ] {
        assert!(Control::parse(Kind::RealmResume, bad.as_bytes()).is_err());
    }
}
#[test]
fn bootstrap_substitution_preserves_global_sequences() {
    let mut a = Encoder::new();
    let connect = a
        .encode_control(
            id(9),
            &Control::Connect {
                state_dir: RemoteDirectory::parse("/s").unwrap(),
            },
        )
        .unwrap();
    let attach = Encoder::new()
        .encode_control(
            id(9),
            &Control::Attach {
                expected_instance_id: id(1),
            },
        )
        .unwrap();
    assert_eq!(&connect[12..36], &attach[12..36]);
    let ping = a
        .encode_control(id(9), &Control::Ping { id: id(2) })
        .unwrap();
    let mut b = Decoder::new();
    assert_eq!(b.push(&attach).unwrap().1.unwrap().sequence(), 1);
    assert_eq!(b.push(&ping).unwrap().1.unwrap().sequence(), 2);
}

#[test]
fn terminal_file_channel_has_strict_wire_name_and_capability() {
    use sodashitsu_machines::control::TERMINAL_FILE_DOWNLOAD_CAPABILITY;
    let open = Control::Open {
        request_id: id(2),
        realm_id: id(3),
        kind: ChannelKind::TerminalFileDownload,
    };
    let bytes = open.encode().unwrap();
    assert!(
        std::str::from_utf8(&bytes)
            .unwrap()
            .contains("\"kind\":\"terminal-file-download\"")
    );
    assert!(matches!(
        Control::parse(open.kind(), &bytes).unwrap(),
        Control::Open {
            kind: ChannelKind::TerminalFileDownload,
            ..
        }
    ));
    let wrong = std::str::from_utf8(&bytes)
        .unwrap()
        .replace("terminal-file-download", "terminal-file-download-v1");
    assert!(Control::parse(open.kind(), wrong.as_bytes()).is_err());
    assert!(CAPABILITIES.contains(&TERMINAL_FILE_DOWNLOAD_CAPABILITY));
}

#[test]
fn approval_delegate_capability_is_the_ordered_fourteenth_value() {
    use sodashitsu_machines::control::GRAPH_APPROVAL_DELEGATE_CAPABILITY;
    assert_eq!(CAPABILITIES.len(), 14);
    assert_eq!(CAPABILITIES[13], GRAPH_APPROVAL_DELEGATE_CAPABILITY);
    let hello = |capabilities: Vec<String>| Control::Hello {
        server_instance_id: id(1),
        capabilities,
    };
    let all: Vec<String> = CAPABILITIES.iter().map(|cap| (*cap).to_owned()).collect();
    let encoded = hello(all.clone()).encode().unwrap();
    assert!(
        matches!(Control::parse(Kind::Hello, &encoded).unwrap(), Control::Hello { capabilities, .. } if capabilities == all)
    );
    let mut duplicate = all.clone();
    duplicate[13] = duplicate[12].clone();
    let decode_hello = |caps: &[String]| {
        serde_json::to_vec(&serde_json::json!({"version":1,"api_version":1,"server_instance_id":id(1),"capabilities":caps})).unwrap()
    };
    assert!(Control::parse(Kind::Hello, &decode_hello(&duplicate)).is_err());
    assert!(hello(duplicate).encode().is_err());
    let mut unknown = all.clone();
    unknown[13] = "graph-approval-delegate-v2".into();
    assert!(Control::parse(Kind::Hello, &decode_hello(&unknown)).is_err());
    assert!(hello(unknown).encode().is_err());
    let mut swapped = all.clone();
    swapped.swap(12, 13);
    assert!(Control::parse(Kind::Hello, &decode_hello(&swapped)).is_err());
    assert!(hello(swapped).encode().is_err());
    let mut too_many = all;
    too_many.push(GRAPH_APPROVAL_DELEGATE_CAPABILITY.into());
    assert!(Control::parse(Kind::Hello, &decode_hello(&too_many)).is_err());
    assert!(hello(too_many).encode().is_err());
}
