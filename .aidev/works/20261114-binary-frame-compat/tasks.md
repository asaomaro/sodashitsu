# タスク: binary codec と診断 CLI

## 実装方針

protocol→CLI→外部起動確認の順に限定実装。別workへ分けるほどではなく単一workとする。
全体server/terminal/UIへ範囲を広げない。

## 作業順序と依存関係

下の `依存:` に従う。Rust toolchainは1.100.0を固定し、最初に実際のcargoが動くことを確認する。

## リスク / 留意点

BOM/lossy UTF-8、byte長と文字数、エラー優先順、snapshot LEが互換性の要点。
原典fixture採取/照合は主エージェントが担当。別contextは実装の正確性/内部整合を点検する。

## テスト方針

golden decode288/encode12、実binary CLI、fmt/clippy/test/release build、外部worktree smoke。
T1/T2はprotocol/CLIの外部挙動に触れるため独立taskcheck。T3の文書/検証scriptはcrossと最終reviewへまとめる（AGENTS.md）。
最後のcross/独立review/修正差分再reviewを省略しない。

## タスク

- [x] T1: Rust workspaceとborrowed codecを作り、外部goldenで比較する。
      対象: `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `crates/protocol`（新規） / research A1/A2
      依存: なし
      AC: AC1, AC2, AC4
      点検: 独立taskcheck必須。
- [x] T2: file/hexを読む実CLIと終了コード/JSON/上限のintegration testを作る。
      対象: `crates/sodactl`（新規） / design「インターフェース / データ構造」、fixtures/binary-frames.json
      依存: T1
      AC: AC3, AC4
      点検: 独立taskcheck必須。
- [x] T3: release実binaryのsmokeと開発手順を追加し、全検証と独立reviewを通す。
      対象: `scripts/smoke`, `docs/compat.md`, `README.md`, `AGENTS.md`, `.aidev/config.yml`（新規/更新） / design「テスト / 起動確認」
      依存: T1, T2
      AC: AC4
      点検: 文書/scriptはcrossと全体review。検証自体はtest工程で消化。
