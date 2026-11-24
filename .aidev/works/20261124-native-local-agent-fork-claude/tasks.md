# タスク · Claude Code の同じ場所への分岐

- [x] T1。通常管理WSの読み取り専用の可否確認を、厳密な元のID、現行のフック報告と前面の観測に結線する。短いIDと拒否理由のみを返し、pane socket・別機器・無効な候補が起動へつながらないことを確認する。独立点検対象。
      AC: AC1
      対象: crates/protocol/src、crates/server/src/runtime/ws、crates/server/src/runtime/panes
- [x] T2。元のClaudeプロセスの物理cwdとディレクトリの実体を有限ワーカーで固定する。関係する変更を検出し、確認画面で設定の場所へ暗黙に落ちないことを試験する。独立点検対象。
      AC: AC2, AC3
      依存: T1
      対象: crates/pty、crates/server/src/runtime/panes、crates/server/src/runtime/ws
- [x] T3。確定した場所で子を既存トポロジーと端末所有者から用意する。操作の上限、同時要求、子のシェル準備、元または子の変更、期限を扱う。独立点検対象。
      AC: AC2, AC3
      依存: T2
      対象: crates/server/src/runtime/panes、crates/server/src/runtime/ws
- [x] T4。起動直前の現行会話と作業場所の確認、固定のClaude引数、追跡入力とその確定結果を通常管理WSへ通す。確実な取消と部分・不明、子を閉じる条件を区別する。独立点検対象。
      AC: AC2, AC3
      依存: T1, T2, T3
      対象: crates/server/src/runtime/panes、crates/pty、crates/server/src/runtime/ws
- [x] T5。固定配布バイナリと実PTY、現行資格と普通の入力、古い会話・誤った場所の負の対照を記録する。aidev smokeと差分全体の独立最終レビューを行う。
      AC: AC1, AC2, AC3, AC4
      依存: T4
      対象: crates/server/src/runtime、scripts、docs
