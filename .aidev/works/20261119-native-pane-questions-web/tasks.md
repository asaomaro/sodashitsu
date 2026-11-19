# 作業計画 — Vueのペイン内質問

- [x] T1: 質問の現在の配信型と回答の検証を実装する。
  対象: `web/src/pane-questions.ts` と単体試験、Rust側の質問に付く表示名の上限と実WebSocket試験。
  依存: なし
  AC: AC1, AC2, AC4
  点検: 型・unknown・上限・UTF-8、質問ID/UUID/選択肢・任意欄。
  検証: 通常と境界、重複、長さ、任意単選択、制御文字、未知型、最大サイズのラベルを持つ保留8件の実WebSocket。
- [x] T2: 通常接続の登録・一覧・本文・回答の所有を実装する。
  対象: `web/src/client.ts`、質問コントローラーと単体試験。
  依存: T1
  AC: AC1, AC2, AC3
  点検: 接続と選択世代、更新の取り込み、responseと再送の境界、撤回。
  検証: 順序を制御した接続・通知・応答、競合、切断復帰、未登録やマシン切替。
- [x] T3: Vueの質問一覧とnative dialogを端末画面に接続する。
  対象: `web/src/components/{PaneQuestions,WorkspaceSession}.vue` と画面試験。
  依存: T1, T2
  AC: AC1, AC2, AC3, AC4
  点検: modal・IME・端末入力と意図的な操作、発信元とフォーカス。
  検証: 実DOMの入力・必須・任意、閉じると取消、他の画面との共存。
- [x] T4: 実サーバー・ブラウザー・CLIで統合検証し利用手順を更新する。
  対象: `web/tests/`、恒久smoke、`docs/pane-questions.md` と検証記録。
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 全体点検で扱う。
  検証: 実画面で質問・回答結果、再接続、競合、撤回、期限、入力の分離、負対照。

- [x] T5: 任意テキストを空欄に戻したとき回答のキーを省略する。
  対象: `web/src/pane-questions.ts`、単体と実CLI・ブラウザーの回帰試験、生成資産。
  依存: T3, T4
  AC: AC2, AC5
  点検: 空文字、入力済みの文字列と必須欄、実CLIの回答。
  検証: 任意欄の未入力と入力後の全消去を同じ結果として扱う。
