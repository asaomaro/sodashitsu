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
