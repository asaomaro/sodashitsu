# タスク: nativeワークスペース操作

## 分割判定
既存domain→Hub→HTTPの一本の操作契約。10前後のproduct filesを想定しsubtask化なし。実装はrootが直列、独立点検を別contextへ依頼。重要taskはT1/T2、試験と文書のみのT3はcrossへ。

- [x] T1: 純粋なタブ/ペイン木編集と焦点・metadata変更、厳密なEdit decodeと境界テスト
  対象: `crates/domain/src/operations.rs`（追加）, `lib.rs::SessionDocument`, `crates/domain/tests/operations.rs`（追加）; research A1
  依存: なし
  AC: AC1, AC2, AC3, AC4
  点検: taskcheck。状態・木・順序・プロトコル。検証後local commit。
- [x] T2: 既存Hubへaccepted topology intent/PTY/保存を結線し認証済RESTを公開
  対象: `crates/server/src/runtime/panes/{mod,hub,topology}.rs`, `runtime/http.rs`, Hub unit; research A2,A3
  依存: T1
  AC: AC1, AC2, AC3, AC4, AC5, AC6
  点検: taskcheck。process/保存/認証/取消。検証後local commit。
- [ ] T3: 実HTTP/WS/PTY/再起動受入、current API文書とsmoke/進捗同期
  対象: `crates/server/tests/topology.rs`（追加）, `tests/common/mod.rs`, `scripts/smoke`, `docs/server-runtime.md`, `docs/migration/progress.md`, 親tasks; research A4（実在はtests/panes.rs/terminal_stream.rsと確認済）
  依存: T2
  AC: AC1, AC2, AC3, AC4, AC5, AC6
  点検: 試験/文書のみのため個別taskcheckなし、crossと最後のfresh final。local commit後committed外部worktree smoke。

## テスト方針
- domain: nested split/collapse/残存ID、背景closeの焦点、最後のtab/workspace、move anchor、zoom、0/1/NaN/depth/invalid label、元document不変、ID厳密decode。
- server unit: domain save pause下でcaller取消後も完了、save失敗で通知/構造不変、生成rollback/reap、削除save失敗時の停止済slot保持。
- 実HTTP: 隔離state/port/cwd/shell。add/split入力・非対象PTY継続/対象reap・WS通知・不正/auth/Origin・通常restart同ID/not_running。
- 関連crate tests/clippy/fmt/check、既存server tests。全体の同一検証は理由なく重複しない。外部smokeはcommitted own targetで実施。
- 回帰修正はfix-only負対照→exact復元→正対照。新機能の正常/異常の独立assertを重視し実装をなぞるだけの試験を避ける。
- 全task後cross、test工程、fresh final review、local deliver。push/PRは親全task完了まで無し。
