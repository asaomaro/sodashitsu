# タスク · 有界な端末入力とタイトル履歴の単体検証

## 実装方針

既存7試験の契約追従と、固定依存で再実行する入口を2つのタスクにまとめる。両タスクで同じ vendor 単体群を確認するため、独立した work や subtask には分割しない。 [設計](design.md) [調査](research.md)

## 作業順序と依存関係

着手の前提は各タスクの `依存:` に従う。双方の変更ソースと試験をそろえて固定し、主担当が差分を静的に確認してから一人の担当が Cargo を順に実行する。通常入口での4構成の実行を T1 の試験修正と T2 の入口の検証に共用する。T1 を既存の隔離 workspace で先に全件実行する工程は設けない。検証と必要な独立点検を終えたタスクから、範囲ごとにローカルコミットする。

## リスク / 留意点

- 現行の根拠と旧試験の失敗の生ログを残す。OSC の試験改訂は実装値の写しではなく、承認済みの16フィールド、容量、終端を独立に観測する。タイトルの試験値32も契約から導く。 [設計の観測表](design.md#単体試験の観測) [前作業の検証記録](../20261128-native-kitty-cli-images/test-result.md)
- 一時 workspace の lib が現行 checkout のソースを指すこと、lock 照合が Cargo 起動より前に走ることを静的に確認する。default feature の異なる4構成を個別に実行し、非ゼロ終了と集計条件の失敗を見落とさない。 [設計の入口](design.md#検証入口とデータ)
- T1 は `tests` の変更なので全体の `cross` で点検する。T2 は固定依存と失敗の判定経路を担うため個別に `taskcheck` を行う。両方のコミット差分を独立した最終レビューにかけ、修正差分も再レビューする。 [リポジトリ規約](../../../AGENTS.md)

## テスト方針

- コーディング時の一括検証で `./scripts/smoke --terminal-vendor` を実行する。既存 release target を共有し、VTE `std,ansi`／`no_std` core／`no_std,ansi` と kernel default（serde 有効）の単体群を `--release --locked --lib` で順に実行する。構成ごとに実行件数・失敗0・skip 0・終了コードを記録する。旧 OSC 6件とタイトル1件の失敗生ログに対応付ける。
- 通常入口の隔離コピーと PATH 上の試験用 Cargo で、fixture lock の identity 不一致、Cargo 非ゼロの伝播、終了0でも `ignored` が正数、終了0でも試験集計が欠落する場合を確認する。依存不一致では Cargo を起動せず、実行・集計エラーでは後続構成を起動しないことまで記録する。
- 同じ Cargo 担当が root workspace の既存試験 `cargo test --release --locked -p sodashitsu-terminal --test native_parser --test native_engine` と、同パッケージの `--lib` の `live::tests::inline_png_` と `live::tests::kitty_` の各絞り込みを順次実行する。静的確認として `cargo fmt -- --check` と `git diff --check` を実行する。
- コミット後の test 工程で、作業ディレクトリ外の別 worktree から `CARGO_TARGET_DIR=/workspaces/sodashiitsu-rust/target` を指定して `./scripts/smoke --terminal-vendor` を起動する。コミット済みの入口が `.git` がファイルの環境で作用することと4構成の集計を確認する。既存の端末スモークだけを対象に起動確認し、全 server/Web ビルドを重ねない。同じ Cargo 担当が別 worktree でも順に実行し、`test-result.md` に結果をまとめる。 [設計の異常系と検証手順](design.md#異常系と検証手順)

## タスク

- [x] T1: OSC 6件とタイトル履歴1件を、承認済みの境界・終端・順序を検知する単体試験へ更新する。
      対象: `third_party/vte/src/lib.rs::tests::{parse_osc_max_params,exceed_max_buffer_size,exceed_fixed_osc_buffer_size,osc_c0_st_terminated,osc_containing_string_terminator,fixed_size_osc_containing_string_terminator}` と `third_party/alacritty_terminal/src/term/mod.rs::tests::window_title` / 根拠は research A1・A2、design「単体試験の観測」
      依存: なし
      AC: AC1, AC2
      検証: 両タスクの凍結後、通常入口の全 vendor 単体群で既存7件が成功し、想定した境界・取消後の復帰・最古項目の除去を観測する。必要な製品側の既存試験も同じ担当が実行する。
      点検: cross。試験差分のため個別 taskcheck は省く。

- [ ] T2: 固定 lock で vendor 単体群を実行する入口と手順を追加し、異常系と通常端末の既存試験を確認する。
      対象: `scripts/smoke` の Cargo/target 解決と `--terminal` 隣の分岐・使用法、新規 `scripts/smoke_terminal_vendor.py`、新規 `fixtures/terminal-vendor/Cargo.lock`、`.aidev/config.yml::smokeCommands` の `--terminal-vendor` 登録、`docs/terminal-core.md` の端末検証手順（既存 `cargo test` を `--release --locked` に揃え、入口を追加）。依存の参照は root `Cargo.lock` と `third_party/{vte,alacritty_terminal}/Cargo.toml` の lib/feature/依存定義、前作業の照合済み scratch lock。既存試験は `crates/terminal/tests/{native_parser,native_engine}.rs` と `crates/terminal/src/live.rs::tests::{inline_png_*,kitty_*}` / 根拠は research A3、design「検証入口とデータ」「異常系と検証手順」
      依存: なし
      AC: AC3, AC4
      検証: 通常入口の4構成と異常系4ケース、通常端末の既存試験を実行する。コミット後の外部 worktree 検証は test 工程で実施する。
      点検: taskcheck。固定依存照合、実ソース参照、構成分離、集計検査、失敗の伝播、一時 workspace の扱い。
