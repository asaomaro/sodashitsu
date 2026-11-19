# 作業計画 — 複合型のペイン内質問

- [x] T1: Rustで追加型の定義と回答を検査する。
  対象: crates/protocol/src/pane_question.rs とその試験。
  依存: なし
  AC: AC1, AC2, AC3, AC4
  点検: 厳密型、Unicode境界、不完全な回答、結果とフォームの相関。
  検証: 有効と無効な定義、複合型と従来型、重複、空と省略、同一応答、最大10,000コードポイントと48KiBの集約。
- [x] T2: サーバーとCLIの本来の入出力へ接続する。
  対象: runtime/ws/questions.rs、runtime/ws.rs、runtime/http.rs、runtime/questions.rs、sodactl/src/pane_question.rs と関連試験。
  依存: T1
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 現行run・画面の所有、結果の正規化、受信メソッドの制限、CLI結果の検査。
  検証: 実runから大きい定義と回答、型が不正な回答の後に正しい回答、WS切替、取消、従来の他メソッドの上限。
- [x] T3: Vueの定義と回答の型、入力の初期化を接続する。
  対象: web/src/pane-questions.ts、必要な現在の利用箇所、Vue単体試験。
  依存: T1, T2
  AC: AC1, AC2, AC3, AC4
  点検: Rustの契約と初期値、UTF-8とコードポイント、列と行の相関、キーの継承。
  検証: 混在、既定、上限、誤値、保持、シリアライズと現在の契約。
- [x] T4: 現行ダイアログで編集、並べ替え、行別選択を操作できるようにする。
  対象: web/src/components/PaneQuestions.vue と必要な小部品、実ブラウザー試験。
  依存: T3
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 全体点検。既存の接続・回答の所有は共通処理を使用する。
  検証: キーボードとドロップ、表、IME、送信中、古い質問の入力を破棄し、他操作後のフォーカスを奪わない。
- [x] T5: 利用手順と隔離した配布・実動作を受け入れる。
  対象: docs/pane-questions.md、scripts/smoke、実CLIとVueの結合試験、記録。
  依存: T2, T3, T4
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 全体点検。
  検証: 配布用ビルドの実CLI・実PTY・Chromium、負対照、独立最終レビュー。

- [x] T6: 編集欄の指定行数とフォントをブラウザーで反映する。
  対象: PaneQuestions.vue、コンパイル済みアセット、既存の複合質問の実ブラウザー試験。
  依存: T4, T5
  AC: AC1, AC4, AC5
  点検: 表示のみ。独立最終レビューに含める。
  検証: rows 1と2の実測高さ、継承フォント、既定等幅、入力と実CLIの結果を確認する。
