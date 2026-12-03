# Linuxデスクトップの立ち絵とCORE音声の設定タスク

## 実装方針

外見と音声を選択・保存し、試し聞きと通常利用まで通す一つのworkとする。保存と起動時解決、音声の照会と所有、設定窓の結線、結合検証と利用手順を4件に分ける。subtaskを作らず、各タスクで通常のビルドが通る状態にする。[設計](design.md) [構造設計](architecture.md)

## 作業順序と依存関係

下の `依存:` に従って直列に進める。実装のTerraは担当差分のみ編集し、対象、変更内容、確認すべき点を報告して手を止める。rootが差分と入力を固定し、検証と必要な独立点検を行ってから、チェック欄・aidevの記録を更新し、タスクごとに作業ブランチへコミット・pushする。

## リスク / 留意点

- `Store::load/save` の変更と同じタスクで呼び出しを更新する。既存の設定窓には一時的にURLだけが見えていても、保存候補は読み込んだ全設定から作り、URL以外の項目を保つ。同じ文書を扱う旧形式の別経路は追加しない。
- 設定窓とリマインダーでプロファイルを共有し、音声処理の所有は各経路が持つ。同梱CLIが子孫を回収し、設定窓の所有者は直接子の終了まで開始枠を返さない。Python資産、端末UUID、既存の通常CLIとVueの利用経路を保つ。
- T1の永続化、T2の応答契約と音声所有、T3の草稿と終了順には `taskcheck` を掛ける。T4の検証と文書は全体の `cross` で点検する。

## テスト方針

- 既存release targetで `cargo test --release --locked`、通常のreleaseビルド、`cargo fmt -- --check` を使う。各タスクで変更に関係する範囲を確認し、同じ候補・同じ条件での全体テストを重複して流さない。
- 実画面の結果は隔離X11のGTKから観測する。表示値・焦点・操作可否・描画に加え、保存先、隔離ALSAの出力、子の終了と管理WSを照合する。別のテスト用接続は前提の用意とサーバー状態の確認に使う。実稼働の資格情報、保存先、PTY、音声ハードウェアから隔離する。[E2E規約](../../conventions/e2e-observe-browser.md)
- 保存済みの旧通常配布物を負対照に使い、同じCLI入口で話者照会が利用できず、同じGTK設定入口で必要な操作欄が現れないことを観測する。旧版と正例の配布物の由来・SHA・mode、旧版の生の結果を残し、正例で保存した同一の修正済み配布物を同じ条件で再実行する。ビルド失敗は機能の負対照に数えない。不具合修正に回帰試験を足す場合は、修正箇所だけを戻した失敗と復元後の正例も記録する。[回帰試験規約](../../conventions/regression-negative-control.md)

## タスク

- [x] T1: 設定の全項目を比較保存し、立ち絵を次回起動時に適用する。
      対象: `crates/desktop-assistant/src/preferences.rs::{Document, Store::load, Store::save, settled}`、`src/portrait_catalog.rs`（新規）と `src/lib.rs`、`src/main.rs::endpoint`、`src/linux/portrait_window.rs::{Options::parse, run}`、`src/linux/live_portrait_window.rs::{run, animates}`、`src/linux/settings_window.rs::{work, load, render}` の既存呼出しの最小適応。根拠は research A1〜A4 と構造設計。
      依存: なし
      AC: AC1, AC2, AC6, AC7
      完了確認: URL未設定の正規文書、URLのみの現行Rust文書、不正形式、全項目の競合とID分離を対象のRust試験で確認する。現行のURL保存で他項目を保つことを確かめる。通常 `soda-desktop-assistant` をビルドし、隔離GTKでオフライン静的表示とCLIの明示優先、連動窓の動きと状態表示の代表例を確認する。`taskcheck` は比較置換と起動値の解決に掛ける。

- [x] T2: COREの話者照会と試し聞き用の処理所有を作り、リマインダーの保存値を起動時に適用する。
      対象: `crates/server/src/runtime/voice/{mod,wire}.rs` の `Worker`、`read_line`、`wav` と `src/bin/soda/voice.rs::{Options, render}`、`crates/protocol/src/voice_speakers.rs`（新規）と `src/lib.rs` の `json` feature登録、`crates/desktop-assistant/src/{voice_profile,settings_voice}.rs`（新規）、`src/reminder_voice.rs::{Profile, Voice}`、`src/linux/reminders_window.rs::run`、desktopの `src/lib.rs` と必要な `Cargo.toml` feature。根拠は research A5〜A9 と構造設計。
      依存: T1
      AC: AC1, AC3, AC4, AC5, AC7
      完了確認: 話者応答の型・ID・上限、期限・停止、パイプの終端と直接子の回収を対象のRust試験で確認する。通常 `soda` と `soda-desktop-assistant` をビルドし、実COREの `soda voice speakers` と実再生の既存経路を隔離出力で確認する。リマインダーの起動時保存値と、明示プロファイルの話者分離を既存のGUI経路で確認する。`taskcheck` はプロトコルと子プロセス所有に掛ける。

- [x] T3: 設定GTKを結線し、草稿・競合・試し聞きと閉鎖を扱う。
      対象: `crates/desktop-assistant/src/linux/settings_window.rs::{run, work, window, render}` と `src/linux/settings_window/draft.rs`（新規）。T1の `preferences::Store` と素材カタログ、T2の `settings_voice` を利用する。根拠は research A1・A2・A5・A6、GTK調査と構造設計。
      依存: T1, T2
      AC: AC1, AC2, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      完了確認: 保存・再読込みと後続の編集、旧音声操作結果、閉鎖時の受付済み処理を対象のRust試験で確認する。通常のGTKをビルドし、パス選択から試し聞き・停止・保存・再表示までを実キー操作で通す。別窓競合の再読込みと、受理済み保存または音声処理中の閉鎖を隔離環境で確認する。`taskcheck` は草稿の世代と各処理の終了順に掛ける。

- [x] T4: 通常利用の結合試験と利用手順を揃える。
      対象: `scripts/smoke_desktop_preferences.py`（新規）、`scripts/smoke` の `--desktop-reminders` と `--desktop-live-portrait` 周辺、`scripts/smoke_desktop_connection_settings.py::{expect_document, save, close_during_save}`、`docs/desktop-assistant.md` の設定・立ち絵・リマインダー。参照入口は `scripts/desktop_accessibility.py::Screen`、`scripts/smoke_desktop_live_portrait_gui.py::{frame, focused_key}`、`scripts/smoke_desktop_reminders.py`。根拠は設計の受け入れ基準対応と構造設計。
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      完了確認: 通常のsmoke入口から実GTK、CORE、隔離ALSA、サーバー、PTYで利用経路を観測できるようにする。現行Rust設定の正規形式やUIの変更で影響を受ける既存smokeは、新しい画面・保存値を正しく検証するよう追従し、既存の競合・失敗・互いの窓への非干渉の観測を保つ。利用手順には次回適用、CLI優先、プロファイルと話者の選択、試し聞きと停止を記載する。タスクでは候補に対して試験入口と関連の既存smokeを確認し、正式な結合検証はwork単位で行う。

全タスクの後に `cross` を行い、coding承認後にコミットSHAを固定して、作業フォルダ外の別worktreeの通常release配布物（`soda`、`sodactl`、`soda-desktop-assistant`）で正式なsmokeと結合検証を実施する。正例・負対照・再実行の証跡を `test-result.md` に残し、別コンテキストで全差分の最終レビューを行う。修正した場合は影響範囲を再検証し、その差分も再レビューする。strict検査後にmainへ `--no-ff` で統合・pushし、設計に従って進捗と親台帳を根拠付きで同期する。
