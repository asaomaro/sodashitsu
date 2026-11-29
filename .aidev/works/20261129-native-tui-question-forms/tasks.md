# タスク：Linux端末版でテキストの質問フォームに答える

## 実装方針

共有契約、Vue、TUI、結合検証を一つのworkの4段階として実装する。CLIの質問が対応画面に届き、同じ質問とrunの結果が戻るところまでが受け入れ単位になる。各段階は関連する検証と点検を通した後にコミットし、作業ブランチへpushする。対象欄の実装アンカーと現行の呼び出し元を読んでから変更する。 [設計](design.md) [構造設計](architecture.md) [調査の実装アンカー](research.md#実装アンカー)

## 作業順序と依存関係

下の `依存:` に従い、このworkはVueの確認後にTUIへ進む。共有型とfixtureの変更を確定させ、検証中の同じRustソースに編集が入らないようにする。独立点検は、契約・サーバー所有のT1、画面状態と送信所有のT2、接続・入力所有と復帰のT3に掛ける。結合テスト・文書のT4は全タスク後の `cross` 点検で確認する。

## リスク / 留意点

- 検証実行、一次資料照合、チェック欄、工程記録とGit操作は主担当が受け持つ。Rust検証に入る前に編集を止めて対象差分を固定する。既存のrelease targetを使い、Rustテストは `cargo test --release --locked` に必要な対象を指定する。整形は `cargo fmt -- --check` で確認する。
- 共有fixtureに、6形式の初期状態と条件表示、補足の許可・拒否、および現在の回答・正規化済み結果を入れる。Rustの定義・結果検証とVueの送信変換の両方で読み、TUIは同じRustの規則を経由する。描画・入力・接続の境界は実際にその機能を使うテストで確認する。
- `RICH_FORM` の現行 `no_screen` は、テキスト複数問の正例へ更新する。`Full` が必要な添付や成果物は `Text` 登録だけでは `no_screen` となるケースで確認し、既存の固定タブと単純質問の検証を維持する。 [従来のTUIスモーク](../../../scripts/smoke_terminal_questions.py#L166)

## テスト方針

- 共有型・能力・競合はRustの関連テスト、Vueの型・下書き・送信は既存のunitとPlaywright質問設定、端末はTUIの単体と実PTYで確かめる。実ブラウザーでは表示や送受信フレームを観測して合否を判定する。隔離state・ポート・試験用ペインと管理WS中継を使う。 [ブラウザーE2E規約](../../conventions/e2e-observe-browser.md)
- 回帰修正に負対照が必要な場合は、正例の成果物を固定・保存し、該当差分だけ戻した版を実ビルドして期待する理由で失敗することを確かめる。生出力を記録し、差分の復元と一致を確認して保存済みの正例を再利用する。追加機能のすべてに負対照を要求せず、回帰と重要な所有・入力境界に絞る。 [負対照の規約](../../conventions/regression-negative-control.md)
- タスク内で済んだ全量検証は繰り返さない。test工程ではコミット済み差分を別worktreeから、固定した `soda`・`sodactl` と関連ブラウザーで起動し、受け入れ記録を残す。全タスクの `cross` と結合検証後に新しいコンテキストで最終レビューし、修正は影響する検証と独立再レビューを通す。strict検査後に履歴を保ってmainへマージし、mainもpushする。 [リポジトリの進め方](../../../AGENTS.md)

## タスク

- [ ] T1: 共有フォームに形式別の初期値と補足を加え、型付き参照・表示条件・送信検証・正規化結果を結線する。管理WSに `Text` を加え、能力別の受付・通知・確定とCLIの結果検証を通す。定義・入力・期待する送信と結果を共通fixtureに置き、Rustで上限、拒否、接続資格と能力境界を検証する。
      対象: `crates/protocol/src/pane_question.rs::Form,Outcome`、`crates/protocol/src/pane_question/{sources,tests}.rs`、`crates/server/src/runtime/questions.rs::Broker,Screen`、`crates/server/src/runtime/ws.rs::Method` と `ws/questions.rs`、管理ブリッジ入口、`crates/server/src/runtime/panes/tests/pane_question_ws.rs`、`crates/sodactl/src/pane_question.rs::run`、`fixtures/questions/`（共通fixture追加）。根拠: research A1, A2, A5, F9
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC6, AC7, AC8
- [ ] T2: Vueに新しい定義、初期値、入力欄、表示条件・回答処理を結線する。共通fixtureで変換を照合し、ブラウザーで補足を含む下書きの操作と、既存の添付や成果物の描画・回答を確認する。
      対象: `web/src/pane-questions.ts::initialQuestionAnswers,visibleQuestions,questionResponse`、`web/src/{question-screen,client}.ts`、`web/src/components/{PaneQuestions,PaneQuestionChoices}.vue`、`web/tests/{pane-questions.test.ts,question-screen.test.ts,pane-questions.spec.ts}`、`web/playwright.pane-questions.config.ts`、T1の共通fixture。根拠: research A5
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC8
- [ ] T3: 通常ローカルTUIの接続を `Text` に登録し、本文・更新・回答と結果不明を6形式のオーバーレイに結線する。描画後の新しい確定・取消、ローカル編集とスクロール、既存入力のACK、閉じた後の復帰を実装する。固定・遠隔経路と単純選択を保ち、Linux専用宣言2か所をそろえる。入力、描画、フィードそれぞれの関連テストを通す。
      対象: `crates/tui/src/connection.rs` の `pane_transfer,workspace_management`、`crates/tui/src/connection/tab.rs::TabConnection`、`crates/tui/src/connection/tab/questions.rs::Questions`、`crates/tui/src/view.rs` の `WorkspaceTab`、`crates/tui/src/view/tab.rs::Viewer` と `view/tab/{questions,machine}.rs`、`crates/tui/src/{input,interactive}.rs` と関連テスト。根拠: research A3, A4, A6
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
- [ ] T4: 実CLI・実PTY・ブラウザーで操作とCLI結果を照合できる結合ケースを整え、固定した実バイナリで試す。`RICH_FORM`、添付の `no_screen`、外部回答、入力漏れ・結果不明の境界を確認し、通常起動とキー操作、対応範囲、現行の結果を文書化する。本段階のテストと文書をコミットし、別worktreeの正式検証へ渡す。
      対象: `scripts/smoke`（固定成果物の入口）、`.aidev/config.yml`（必要な正式スモーク指定）、`scripts/smoke_terminal_questions.py:77,166`、`scripts/smoke_pane_questions.py`、`web/tests/pane-questions.spec.ts`、`web/playwright.pane-questions.config.ts` と `web/playwright.config.ts`、`docs/tui.md:154`、`docs/sodactl.md:73`、`docs/pane-questions.md`。根拠: research A3–A5、design「受け入れ基準との対応」
      依存: T2, T3
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
