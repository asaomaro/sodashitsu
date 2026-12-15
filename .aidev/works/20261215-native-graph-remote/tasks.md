# タスク計画: 別機器のグラフを確認・操作する（T8.18.graph-remote）

## タスク
- [x] T1: `sodactl` と TUI の `remote_nodes` / `Endpoint::Remote` デコード修正・単体試験・`soda`/`sodactl` ビルド
      AC: AC1
      対象: `crates/sodactl/src/graph_reads.rs`, `crates/sodactl/src/graph_reads/wire.rs`, `crates/tui/src/view/tab/graph/forms.rs`
      検証: `rustfmt --edition 2024 --check <変更 .rs>`, `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodactl --lib graph`, `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui --lib graph`, `cd web && npx vitest run candidate/native-graph-remote.test.ts`, `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda -p sodactl --bin sodactl`
- [x] T2: 実 OpenSSH A↔B＋実 Chromium 採用版 Vue＋実 `sodactl` 遠隔グラフ E2E スモークの実装と実行
      AC: AC1, AC2
      対象: `scripts/smoke_graph_remote.py`
      検証: `python3 -m py_compile scripts/smoke_graph_remote.py && env -u DISPLAY -u WAYLAND_DISPLAY timeout -k 5 180 /usr/bin/python3 scripts/smoke_graph_remote.py`
- [ ] T3: 進捗台帳同期（`T8.18.graph-remote` 受入）・標準スモーク・独立最終レビュー・マージ
      AC: AC3
      対象: `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261215-native-graph-remote/{decisions.md,test-result.md,review.md}`
      検証: `migration-progress.py --check --previous`, `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）, 独立最終レビュー（`FINDINGS: 0`）, `./scripts/aidev verify --strict`

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/sodactl/src/graph_reads.rs`, `graph_reads/wire.rs` | リモートノード／リンク存在時の `sodactl graph show` / `graph link` デコードと表示 | `cargo test --release --locked -p sodactl --lib graph`, `scripts/smoke_graph_remote.py`, `./scripts/smoke --graph-cli` |
| `crates/tui/src/view/tab/graph/forms.rs` | リモートノード／リンク存在時の TUI ローカルグラフ読込みとローカルリンク編集 | `cargo test --release --locked -p sodashitsu-tui --lib graph`, `aidev smoke` (17/17) |
