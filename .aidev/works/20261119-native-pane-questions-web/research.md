# 調査 — 現行WebSocketとVueを接続する

- Rustの `crates/server/src/runtime/ws/questions.rs::command` と `handle` が登録・一覧・一件読取・回答・解除を提供する。 `questions_changed` はヒントだけを送り、一覧の取り直しが必要。呼出が画面の資格を失うと同じWebSocketで失敗する。
- `crates/protocol/src/pane_question.rs::Form` は16KiB、回答8KiB、最大12問、選択肢20件の現在の入力型を定義する。 `crates/server/src/runtime/panes/question.rs::QuestionOrigin` のIDとラベルが発信元。回答には質問とrunのIDを送る。
- `web/src/client.ts::Client` は接続世代を使用し、切断で要求をすべて取り消す。 `WorkspaceSession.vue` は通常接続と別マシンの接続を分け、ファイルなど既存モーダルの操作と復帰を管理する。 `App.vue` の監視用接続は端末を表示する接続と別。
- 元のNode版に同梱された `third_party/ask-form/ask-form.js::buildChoice` と `collect` では、単一選択を空のままにすると必須かどうかに関わらず未回答になる。また一問でノートが無い場合は `instant` を用いる。今回のRustの任意単一選択と明示送信に合わせ、Vueの最小フォームには標準の入力要素を使用する。追加フォームの部品と契約は後続の設計で判断する。
- `scripts/smoke_pane_questions.py` が実PTYから質問を出す手順を検証している。ブラウザーは `web/playwright.config.ts` の配布用サーバーと実ログインの導線を再利用できる。試験では画面の操作・フォーカス・DOMと実CLIの結果を観測する。

- `crates/domain/src/validate.rs::text` は表示名を16KiBまで許容する。長い制御文字列など、JSONでは文字が最大6バイトに展開する。3つのラベルを8件保持すると質問用の1MiBのフレームを超え得るため、識別子を保ったまま質問の発信元表示名だけを256バイトへ短縮する。
