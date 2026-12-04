use super::*;

const NODE: &[u8] = b"/opt/node/bin/node";
const CURSOR_NODE: &[u8] = b"/opt/cursor-agent/versions/2.0/node";

#[test]
fn recognizes_the_first_complete_bob_script_and_only_a_node_executable() {
    assert_eq!(
        identify(
            NODE,
            b"node\0/opt/npm/bin/bob\0prompt with arbitrary contents\0"
        ),
        Some(RuntimeWrapper::Bob)
    );
    assert_eq!(
        identify(
            NODE,
            b"/opt/node/bin/node\0/opt/npm/node_modules/bobshell/dist/bob.js\0"
        ),
        Some(RuntimeWrapper::Bob)
    );
    for (exe, prefix) in [
        (&b"/usr/bin/bash"[..], &b"node\0/opt/npm/bin/bob\0"[..]),
        (NODE, b"node\0--eval\0/opt/npm/bin/bob\0"),
        (NODE, b"node\0/opt/npm/bin/other\0/opt/npm/bin/bob\0"),
        (NODE, b"node\0/opt/npm/bin/bob"),
        (NODE, b"node\0/opt/npm/bin/bob/\0"),
        (NODE, b"node\0../bin/bob\0"),
        (NODE, b"node\0/opt/../bin/bob\0"),
        (NODE, b"node\0/opt/\x1b/bin/bob\0"),
        (NODE, b"node\0--use-system-ca\0/opt/npm/bin/bob\0"),
    ] {
        assert_eq!(identify(exe, prefix), None, "{prefix:?}");
    }
}

#[test]
fn requires_the_cursor_bundle_executable_and_script_to_share_the_version_parent() {
    for prefix in [
        &b"/opt/cursor-agent/versions/2.0/node\0/opt/cursor-agent/versions/2.0/index.js\0--model\0something\0"[..],
        b"cursor-agent\0/opt/cursor-agent/versions/2.0/index.js\0",
        b"/fixture/bin/cursor-agent\0/opt/cursor-agent/versions/2.0/index.js\0",
        b"cursor-agent\0--use-system-ca\0/opt/cursor-agent/versions/2.0/index.js\0",
    ] {
        assert_eq!(identify(CURSOR_NODE, prefix), Some(RuntimeWrapper::Cursor));
        assert_eq!(identify(NODE, prefix), None);
    }
    for prefix in [
        &b"/opt/cursor-agent/versions/other/node\0/opt/cursor-agent/versions/2.0/index.js\0"[..],
        b"cursor-agent\0--use-system-ca\0--use-system-ca\0/opt/cursor-agent/versions/2.0/index.js\0",
        b"cursor-agent\0/opt/cursor-agent/versions/2.0/index.js",
        b"cursor-agent\0/opt/cursor-agent/versions/2.0/../2.0/index.js\0",
        b"cursor-agent\0/index.js\0/opt/cursor-agent/versions/2.0/index.js\0",
        b"node\0/opt/cursor-agent/versions/2.0/index.js\0",
        b"../bin/cursor-agent\0/opt/cursor-agent/versions/2.0/index.js\0",
    ] {
        assert_eq!(identify(CURSOR_NODE, prefix), None, "{prefix:?}");
    }
}

#[test]
fn known_package_scripts_are_bounded_and_reject_eval_module_and_other_runtime() {
    for (script, kind) in [
        (
            "/a/node_modules/@earendil-works/pi-coding-agent/dist/cli.js",
            RuntimeWrapper::Pi,
        ),
        (
            "/a/node_modules/@google/gemini-cli/dist/index.js",
            RuntimeWrapper::Gemini,
        ),
        (
            "/a/node_modules/@moonshot-ai/kimi-code/dist/main.mjs",
            RuntimeWrapper::Kimi,
        ),
        (
            "/a/node_modules/@qwen-code/qwen-code/dist/index.js",
            RuntimeWrapper::Qwen,
        ),
        (
            "/a/node_modules/@letta-ai/letta-code/letta",
            RuntimeWrapper::Letta,
        ),
        ("/a/node_modules/cline/bin/cline", RuntimeWrapper::Cline),
    ] {
        let input = format!("node\0{script}\0argument\0");
        assert_eq!(identify(NODE, input.as_bytes()), Some(kind));
        assert_eq!(identify(b"/usr/bin/bash", input.as_bytes()), None);
        assert_eq!(
            identify(NODE, format!("node\0--eval\0{script}\0").as_bytes()),
            None
        );
        assert_eq!(
            identify(NODE, format!("node\0--module\0{script}\0").as_bytes()),
            None
        );
        assert_eq!(identify(NODE, format!("node\0{script}").as_bytes()), None);
    }
    assert_eq!(
        identify(b"/usr/bin/python3.12", b"python3\0/venv/bin/hermes\0"),
        Some(RuntimeWrapper::Hermes)
    );
    assert_eq!(
        identify(b"/usr/bin/python3", b"python3\0-m\0hermes\0"),
        None
    );
    assert_eq!(identify(NODE, b"node\0/tmp/index.js\0"), None);
}

#[test]
fn title_requires_matching_runtime_comm_and_complete_single_argument() {
    for (exe, title, kind) in [
        (NODE, "pi", RuntimeWrapper::Pi),
        (&b"/usr/bin/python3"[..], "hermes", RuntimeWrapper::Hermes),
    ] {
        let data = format!("{title}\0\0\0");
        assert_eq!(
            identify_with_eof(exe, data.as_bytes(), Some(title), true),
            Some(kind)
        );
        assert_eq!(
            identify_with_eof(exe, data.as_bytes(), Some(title), false),
            None
        );
        assert_eq!(
            identify_with_eof(exe, data.as_bytes(), Some("other"), true),
            None
        );
        assert_eq!(
            identify_with_eof(exe, title.as_bytes(), Some(title), true),
            None
        );
        assert_eq!(
            identify_with_eof(
                exe,
                format!("{title}\0extra\0").as_bytes(),
                Some(title),
                true
            ),
            None
        );
        assert_eq!(
            identify_with_eof(b"/usr/bin/bash", data.as_bytes(), Some(title), true),
            None
        );
    }
}

#[test]
fn cline_bundled_executable_needs_the_exact_package_path() {
    for exe in [
        &b"/opt/node_modules/cline/bin/.cline"[..],
        &b"/opt/node_modules/@cline/cli-linux-x64/bin/cline"[..],
        &b"/opt/node_modules/@cline/cli-linux-arm64/bin/cline"[..],
    ] {
        assert_eq!(identify(exe, b"cline\0"), Some(RuntimeWrapper::Cline));
    }
    assert_eq!(identify(b"/tmp/bin/.cline", b"cline\0"), None);
    assert_eq!(
        identify(b"/opt/node_modules/@cline/cli-other/bin/cline", b"cline\0"),
        None
    );
}
