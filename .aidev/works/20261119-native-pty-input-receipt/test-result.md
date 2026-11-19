# 検証 — 追跡付きPTY入力

- T1の `cargo test --offline --locked -p sodashitsu-pty --features process` でユニット32件・実PTY6件が通過した。パケットの破棄で残量を回収し、書込み済み3バイトまたは未開始を一度返す。
- `--no-default-features` は5件が通過した。実行機能なしの型を確認した。
