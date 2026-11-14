# Owned alacritty_terminal 0.26.0

Apache-2.0; original LICENSE-APACHE and Cargo.toml.orig retained. Source archive SHA-256 is recorded in tools/compat/terminal/sources.json. Rust source is unchanged except src/term/mod.rs: opt-in scalar width callback, readonly inactive grid, opt-in non-reflow resize with pending-wrap cursor clipping. Existing resize/default width paths keep upstream behavior.

Audit: tools/compat/terminal/kernel.patch and kernel-sha256.json; research generator .aidev/works/20261114-terminal-core-adoption/probe-kernel.py. A future update must regenerate the patch and rerun both profiles, resize and the full compatibility matrix. No PTY/clipboard/GUI operations are called by the finite session facade. This is not proof of full xterm or OS compatibility.
