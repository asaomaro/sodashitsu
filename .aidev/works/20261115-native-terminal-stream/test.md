# 検証記録

## T1 scoped検証
- cargo test --locked -p sodashitsu-terminal: 50件成功（既存42 + current render8）、doc0。追加renderはUTF8全byte分割/履歴/alt/resize/reset、native cellとの全column比較、Arc不変/変更行、SGR/リンク、palette/modes/metadata、REP/UTF8/syncのsnapshot後続、global last-drop/再利用、観測失敗とquery所有独立、1000行scrollで現在rowだけ保持を確認。
- CARGO_TARGET_DIR=root/target cargo test --offline --manifest-path third_party/alacritty_terminal/Cargo.toml --lib stamp_tests: 3件成功（全mutator/clone/reads、overflow新identity、logical serde）。
- 同 --lib term::cell::storage::tests: 9件成功、Cell16bytes/provenance/COW/drop/unwind維持。
- cargo clippy --locked -p sodashitsu-terminal --all-targets -- -D warnings: 成功。
- cargo fmt -- --check: 成功（vendor再帰なし）。
- cargo check --locked --workspace --all-targets: 成功。
- 初回render試験の3失敗と修正理由はD3。未解決失敗なし。

## 未実施
T2/T3、cross/fresh final、実WS/WSS/PTY/release/外部smokeは後続。画像/各OS/正式製品性能の合格を主張しない。
