# レビューガイド: 最初のRust binary codec

## 変更概要 / 目的

Rustサーバを書き始める前に、既存の端末wireをRustへ移した限定成果物。
server/PTY/TUI/desktopは未実装。全体設計と別workで管理する。

## 重要ポイント

- `crates/protocol/src/lib.rs`: raw PTY bodyは借用、文字列だけBOM除去/lossy UTF8。IDはbyte長、domain UUID検証は別。
- `fixtures/binary-frames.json`: 固定した現行ソースの直接実行結果。decode288/encode12ケースで自己roundtripの盲点を避ける。
- `crates/sodactl/src/main.rs`: 診断用file/hex。stdout JSONとstderr JSON/終了コードを分離し、16MiB+1のbounded read。
- `scripts/smoke`: release実binaryを外部fixtureで起動。隔離worktreeの実行証拠はsmoke-environment.json。

## リスク / 確認したい点

Windows/macOS実機、全製品互換と性能比較は未実施。既存soda/sodactlを置き換えない。
初回Node→Rust切替の停止可否は全体workで確認中で、本codecには依存しない。
