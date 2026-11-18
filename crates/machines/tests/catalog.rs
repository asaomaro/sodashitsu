use sodashitsu_machines::{
    Catalog, Change, ChangeRequest, OperationRef, Profile, RemoteDirectory, Target,
};
use uuid::Uuid;
fn uuid(n: u128) -> Uuid {
    Uuid::from_u128(0xa0000000000040008000000000000000 | n)
}
fn profile(n: u128, label: &str, dir: &str) -> Profile {
    Profile::new(
        uuid(n),
        label,
        Target::parse("dev@build.example").unwrap(),
        RemoteDirectory::parse(dir).unwrap(),
        true,
    )
    .unwrap()
}
#[test]
fn catalog_native_roundtrip_preserves_identity_and_unicode() {
    let c = Catalog::new(uuid(100), vec![profile(1, "制作PC", "/srv/動画 作業")]).unwrap();
    let bytes = c.encode().unwrap();
    assert_eq!(Catalog::parse(&bytes).unwrap(), c);
    assert_eq!(c.machines()[0].id(), uuid(1));
    assert_eq!(
        c.machines()[0].remote_state_dir().as_str(),
        "/srv/動画 作業"
    );
    assert_eq!(Catalog::new(uuid(100), vec![]).unwrap().machines().len(), 0);
}
#[test]
fn ssh_target_valid_hosts_and_uris() {
    for t in [
        "builder",
        "builder-prod",
        "my_alias",
        "127.0.0.1",
        "user@host",
        "ssh://user@host:22",
        "ssh://host:65535",
        "[2001:db8::1]",
        "user@[::1]",
        "ssh://user@[::1]:2222",
        "::1",
    ] {
        assert_eq!(Target::parse(t).unwrap().as_str(), t, "{t}");
    }
}
#[test]
fn ssh_target_rejects_options_remote_shell_and_ambiguous_addresses() {
    for t in [
        "",
        "-oProxyCommand=evil",
        "-host",
        "-user@host",
        "user@-host",
        "user@@host",
        "@host",
        "a b",
        "a\nb",
        "host;id",
        "host`id`",
        "$(id)",
        "host|id",
        "host&evil",
        "host/path",
        "a\\b",
        "'host'",
        "\"host\"",
        "ホスト",
        "ssh://user:password@host",
        "ssh://host:0",
        "ssh://host:65536",
        "ssh://host:+22",
        "ssh://host:",
        "ssh://host:22/path",
        "ssh://host?x",
        "ssh://host#x",
        "ssh://host%20",
        "ssh://::1:22",
        "ssh://[not-ip]:22",
        "[::1]evil",
        "[::1]:22",
        "https://host",
        ".",
        "..",
    ] {
        assert!(Target::parse(t).is_err(), "accepted {t:?}");
    }
    assert!(Target::parse(&"a".repeat(513)).is_err());
    assert!(Target::parse(&"a".repeat(512)).is_ok());
}
#[test]
fn directories_are_absolute_bounded_data_not_shell_commands() {
    for d in ["/", "/tmp/制作 PC", "/tmp/$(still-data);'quoted'"] {
        assert_eq!(RemoteDirectory::parse(d).unwrap().as_str(), d);
    }
    for d in [
        "",
        "relative",
        "~/state",
        "/tmp/\0bad",
        "/tmp/\nbad",
        "/tmp/\u{7f}bad",
    ] {
        assert!(RemoteDirectory::parse(d).is_err(), "{d:?}");
    }
    assert!(RemoteDirectory::parse(&format!("/{}", "x".repeat(4095))).is_ok());
    assert!(RemoteDirectory::parse(&format!("/{}", "x".repeat(4096))).is_err());
}
#[test]
fn names_and_catalog_entities_cannot_collide() {
    for name in ["", "local", "LOCAL", "bad\nname", "\u{0}name"] {
        assert!(
            Profile::new(
                uuid(1),
                name,
                Target::parse("h").unwrap(),
                RemoteDirectory::parse("/s").unwrap(),
                true
            )
            .is_err()
        );
    }
    assert!(
        Profile::new(
            Uuid::nil(),
            "PC",
            Target::parse("h").unwrap(),
            RemoteDirectory::parse("/s").unwrap(),
            true
        )
        .is_err()
    );
    assert!(
        Profile::new(
            uuid(1),
            &"あ".repeat(43),
            Target::parse("h").unwrap(),
            RemoteDirectory::parse("/s").unwrap(),
            true
        )
        .is_err()
    );
    assert!(Catalog::new(Uuid::nil(), vec![]).is_err());
    assert!(Catalog::new(uuid(1), vec![profile(1, "A", "/s")]).is_err());
    assert!(
        Catalog::new(
            uuid(100),
            vec![profile(1, "A", "/s"), profile(1, "B", "/s")]
        )
        .is_err()
    );
    assert!(
        Catalog::new(
            uuid(100),
            vec![profile(1, "A", "/s"), profile(2, "A", "/s")]
        )
        .is_err()
    );
    assert!(
        Catalog::new(
            uuid(100),
            vec![
                profile(1, "A", "/s"),
                profile(2, &uuid(1).to_string(), "/s")
            ]
        )
        .is_err()
    );
}
#[test]
fn catalog_rejects_unknown_format_duplicate_fields_and_noncanonical_ids() {
    let bytes = Catalog::new(uuid(100), vec![profile(1, "A", "/s")])
        .unwrap()
        .encode()
        .unwrap();
    let s = String::from_utf8(bytes).unwrap();
    for bad in [
        s.replace("\"version\":1", "\"version\":2"),
        s.replace("\"version\":1", "\"version\":1,\"version\":1"),
        s.replace("\"label\":\"A\"", "\"label\":\"A\",\"label\":\"B\""),
        s.replace("\"label\":\"A\"", "\"label\":\"A\",\"token\":\"secret\""),
        s.replace("\"enabled\":true", "\"enabled\":1"),
        s.replace(&uuid(1).to_string(), "00000000-0000-0000-0000-000000000000"),
        s.replace(&uuid(100).to_string(), &uuid(100).simple().to_string()),
        s.replace(
            &uuid(100).to_string(),
            &uuid(100).to_string().to_uppercase(),
        ),
        format!("{s}{{}}"),
        format!("{{\"session\":\"old\",\"catalog\":{s}}}"),
    ] {
        assert!(Catalog::parse(bad.as_bytes()).is_err(), "accepted {bad}");
    }
}
#[test]
fn catalog_profile_count_and_encoded_bytes_are_finite() {
    let p: Vec<_> = (1..=32)
        .map(|n| profile(n, &format!("PC{n}"), "/s"))
        .collect();
    assert!(Catalog::new(uuid(100), p.clone()).is_ok());
    let mut more = p.clone();
    more.push(profile(33, "PC33", "/s"));
    assert!(Catalog::new(uuid(100), more).is_err());
    let huge: Vec<_> = (1..=32)
        .map(|n| profile(n, &format!("PC{n}"), &format!("/{}", "x".repeat(4095))))
        .collect();
    assert!(Catalog::new(uuid(100), huge).is_err());
    assert!(Catalog::parse(&vec![b' '; 65537]).is_err());
    let c = Catalog::new(uuid(100), p).unwrap();
    assert_eq!(Catalog::parse(&c.encode().unwrap()).unwrap(), c);
}
#[test]
fn management_all_changes_roundtrip_and_bind_known_reference() {
    let r = OperationRef::new(uuid(100), uuid(101)).unwrap();
    assert_eq!(OperationRef::parse(&r.encode().unwrap()).unwrap(), r);
    let target = Target::parse("host").unwrap();
    let dir = RemoteDirectory::parse("/s").unwrap();
    let changes = vec![
        Change::Add {
            label: "PC".into(),
            target: target.clone(),
            remote_state_dir: dir.clone(),
        },
        Change::Replace {
            machine_id: uuid(1),
            label: "PC".into(),
            target,
            remote_state_dir: dir,
        },
        Change::Rename {
            machine_id: uuid(1),
            label: "New".into(),
        },
        Change::Enable {
            machine_id: uuid(1),
        },
        Change::Disable {
            machine_id: uuid(1),
        },
        Change::Remove {
            machine_id: uuid(1),
        },
        Change::Reconnect {
            machine_id: uuid(1),
        },
    ];
    for change in changes {
        let q = ChangeRequest::new(r, uuid(102), change).unwrap();
        assert_eq!(q.reference(), r);
        assert_eq!(q.expected_revision(), uuid(102));
        assert_eq!(ChangeRequest::parse(&q.encode().unwrap()).unwrap(), q);
    }
}
#[test]
fn management_rejects_aliases_missing_unknown_and_duplicate_fields() {
    let q = ChangeRequest::new(
        OperationRef::new(uuid(100), uuid(101)).unwrap(),
        uuid(102),
        Change::Remove {
            machine_id: uuid(1),
        },
    )
    .unwrap();
    let s = String::from_utf8(q.encode().unwrap()).unwrap();
    for bad in [
        s.replace("\"kind\":\"remove\"", "\"kind\":\"delete\""),
        s.replace(
            "\"kind\":\"remove\"",
            "\"kind\":\"remove\",\"kind\":\"remove\"",
        ),
        s.replace("\"kind\":\"remove\"", "\"kind\":\"remove\",\"force\":true"),
        s.replace("\"runtime_id\"", "\"runtime\""),
        s.replace(
            &uuid(100).to_string(),
            "00000000-0000-0000-0000-000000000000",
        ),
        s.replace(&uuid(1).to_string(), &uuid(101).to_string()),
    ] {
        assert!(ChangeRequest::parse(bad.as_bytes()).is_err(), "{bad}");
    }
    assert!(OperationRef::new(uuid(100), uuid(100)).is_err());
    assert!(OperationRef::parse(b"{\"runtime_id\":null,\"operation_id\":null}").is_err());
    assert!(
        ChangeRequest::new(
            q.reference(),
            uuid(102),
            Change::Enable {
                machine_id: Uuid::nil()
            }
        )
        .is_err()
    );
    assert!(
        ChangeRequest::new(
            q.reference(),
            uuid(102),
            Change::Rename {
                machine_id: uuid(1),
                label: "local".into()
            }
        )
        .is_err()
    );
    assert!(
        ChangeRequest::new(
            q.reference(),
            uuid(102),
            Change::Add {
                label: "x".repeat(8193),
                target: Target::parse("h").unwrap(),
                remote_state_dir: RemoteDirectory::parse("/s").unwrap()
            }
        )
        .is_err()
    );
    assert!(ChangeRequest::parse(&vec![b' '; 8193]).is_err());
}
