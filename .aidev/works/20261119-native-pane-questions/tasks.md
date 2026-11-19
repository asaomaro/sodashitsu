# 作業計画 — ペイン内プログラムの質問

- [x] T1: 定義・回答・結果の型と有界なJSON検査を作る。
  対象: `crates/protocol/Cargo.toml`、`crates/protocol/src/{lib,pane_question}.rs` とその子。
  依存: なし
  AC: AC1, AC2, AC3, AC4
  点検: 定義、回答の交差検査、厳密JSON、結果の状態とサイズ。
  検証: 単一・複数・自由入力、未知や重複、必須、境界値、Unicode、結果とエラー。
- [x] T2: 認証した発信元と画面、待機・一回の確定を台帳へ結び付ける。
  対象: `crates/server/src/runtime/{questions,lifecycle,mod,panes/owner,panes/question,panes,panes/hub}.rs` とそのテスト、`crates/protocol/src/pane_invocation.rs`。
  依存: T1
  AC: AC1, AC2, AC3, AC4
  点検: 発行する資格、実run、登録済み画面、停止・期限、取消・結果の競合、容量。
  検証: 二画面の競合、実runの停止と失効、別runtimeの拒否、ソケットと画面のdrop、無購読・再登録・期限。
- [x] T3: ペインソケットの認証と専用枠、ペイン内のCLIを接続する。
  対象: `crates/server/src/runtime/{pane_invocation,mod}.rs`、`crates/sodactl/src/{main,pane_invocation,pane_question}.rs` とそのテスト。
  依存: T1, T2
  AC: AC1, AC3, AC4
  点検: 初期短い枠・質問専用枠、UIDと現行run、読取り・返信の境界、切断・停止、CLI入力と終了。
  検証: 実Unix peer、期限、偽のcapability、短い操作を同じ枠で待たせないことと終了後の回収。
- [x] T4: 通常WebSocketの画面登録・一覧・本文・回答を接続する。
  対象: `crates/server/src/runtime/{ws,ws/questions}.rs`、ペインとブリッジの実WS試験。
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 通常資格、本文レス通知、再接続、厳密JSON、枠と出力の所有。
  検証: 実WebSocket、登録と再接続、二画面の競合・期限・停止、実terminalのCLIと端末通信の継続。
- [x] T5: 配布用の実起動、負対照、使い方と最終独立レビューを記録する。
  対象: `scripts/{smoke,smoke_pane_questions.py}`、`.aidev/config.yml`、`docs/pane-questions.md`、検証記録。
  依存: T1, T2, T3, T4
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 実起動の画面認証、発信元を別の端末・runに偽装できないこと、結果と枠の回収。
  検証: 隔離配布用バイナリの実PTY・CLI・WS、通常停止、負対照と独立レビュー。
- [x] T6: ペインごとに定義受信前の枠を確保し、WebSocketの終了待ちより先に画面を解除する。
  対象: `runtime/{questions,pane_invocation,pane_invocation/question,ws}.rs`、ペイン内の質問とWS試験、検証記録。
  依存: T5
  AC: AC2, AC3, AC4, AC5
  点検: 認証後・定義受信前の一ペイン一枠、受信側とサーバー側の終了、切断と回収。
  検証: 二行目を送らない接続の競合、別ペインの実応答、閉じる接続が残っていても即時no_screen、負対照。
