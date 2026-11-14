#!/usr/bin/env bash
set -euo pipefail
cd /workspaces/sodashiitsu-rust
git diff --exit-code c071a1a -- crates/terminal third_party/vte third_party/alacritty_terminal Cargo.toml Cargo.lock >/dev/null
out=${1:?output file is required}
if test -e "$out"; then echo "refusing to overwrite evidence" >&2; exit 2; fi
CARGO_TARGET_DIR=/workspaces/sodashiitsu-rust/target /home/asaomaro/.cargo/bin/cargo run --locked --manifest-path .aidev/works/20261114-terminal-query-metadata/probe/Cargo.toml --bin baseline -- .aidev/works/20261114-terminal-query-metadata/oracle-at-t1.json >"$out"
