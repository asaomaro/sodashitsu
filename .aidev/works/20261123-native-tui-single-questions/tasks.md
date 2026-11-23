# タスク · Linux端末版で単純な質問に答える

## 実装方針

フォーム分類と表示用データを共通化する。管理接続の質問処理を組み込んだ後、通常のLinux端末に表示と入力をつなぐ。その時点で実行時に質問の登録を有効にする。一つの操作を実CLIまで通して検証するため、一つのworkで進める。

## 作業順序と依存関係

下の依存関係に従う。独立点検は T1–T3 で行い、実機スクリプトと文書の T4 は全体点検で確認する。

## リスク / 留意点

- 質問の本文取得とその後の操作を同じ接続・質問・発信runに限定する。期限や別画面との競合はサーバーの確定に従い、結果不明の回答を再送しない。
- 既存のTTY入力停止と描画の読み捨て境界を用いる。フォーム表示中に受信したペインの更新は既存と同じ上限を持つ。
- 事前に固定したTypeScriptの動作を基準にし、実CLI、実TTY、既存ブラウザーの経路を確認する。

## タスク

- [x] T1: 現行フォームから端末表示用の値を型として抽出し、分類と同じ条件を使う。
      対象: `crates/protocol/src/pane_question.rs::Form`、同ディレクトリの `tests.rs`
      依存: なし
      AC: AC1, AC4
- [ ] T2: 管理WSに質問登録、変更通知、一覧、本文、回答の状態を持たせる。質問ID・runの一致と要求の寿命を検証する。
      対象: `crates/tui/src/connection/tab.rs::TabConnection`、`crates/server/src/runtime/ws/questions.rs`
      依存: T1
      AC: AC3, AC4
- [ ] T3: 通常起動で質問登録を有効にし、既存の外側TTYの停止・復帰にフォーム、選択、スクロール、回答・取消をつなぐ。
      対象: `crates/tui/src/view/tab.rs::Viewer`、`crates/tui/src/interactive.rs`、`crates/tui/src/input.rs`
      依存: T2
      AC: AC1, AC2, AC3, AC4
- [ ] T4: 実CLIと外側TTYの再現スクリプト、固定対象と操作の利用説明を追加する。
      対象: `scripts/smoke_pane_questions.py`、`scripts/smoke_terminal_default_launch.py`、`docs/tui.md`
      依存: T3
      AC: AC1, AC2, AC3, AC4
