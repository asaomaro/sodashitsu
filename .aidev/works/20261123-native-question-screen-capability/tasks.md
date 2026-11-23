# タスク · 対応する質問だけを端末向けの画面に届ける

- [ ] T1 · 現行フォームで単純な必須選択を判定する。
      対象: `crates/protocol/src/pane_question.rs` と単体試験。
      依存: なし
      AC: AC1, AC2
      1問、候補数、条件とコード・グループ・プレビューの有無を検証する。独立点検。

- [ ] T2 · 管理WSと質問brokerで登録種別を照合する。
      対象: `crates/server/src/runtime/questions.rs`、`ws/questions.rs`、`pane_invocation/question.rs`。
      依存: T1
      AC: AC1, AC2, AC3
      通常と単純選択の画面を扱い、受付、添付準備、表示と回答を同じ判定で行う。独立点検。

- [ ] T3 · 実サーバーのWSとペイン内CLIで混在を観測する。
      対象: 既存の質問試験、外部起動確認、`docs/pane-questions.md`。
      依存: T1, T2
      AC: AC1, AC2, AC3
      受理・no_screen、一覧と直接アクセス、通常のブラウザーとSSH、失効と期限の回帰を確認する。全体点検に含める。

## テスト方針

分類は検証済みのフォームを使ったRust試験で確かめる。隔離した通常の管理WS、実PTYの質問用Unixソケットとブラウザー画面の現行経路を通す。
