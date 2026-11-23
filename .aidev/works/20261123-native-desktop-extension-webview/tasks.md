# タスク · Linuxの操舵室WebViewと拡張

- [x] T1: 実拡張両SDK・実PTY・登録承認を隔離して起動できる検証を作る。専用画面の通常ログインと実描画を観測する。固定描画スクリプトのWebKit差をハッシュ限定のCSPで修正する。独立点検対象。
      対象: `scripts/smoke_desktop_extension_webview.py`、`web/scripts/build-display.mjs`、`crates/server/src/runtime/assets.rs` / [A2](research.md#a2--rust版で使う既存機能) [A4](research.md#a4--webkitの初回実機で見つかった差)
      依存: なし
      AC: AC1, AC2, AC4
- [ ] T2: 両版の実GUI操作と保留した旧操作で動作を確認する。新しい拡張runのカウント、旧画面の消去、その窓の実管理WSと描画子の終了、別認証の同じPTYと拡張設定の継続、再ログインでの実表示を観測する。発見した不整合は対象の境界で直す。独立点検対象。
      対象: `scripts/smoke_desktop_extension_webview.py`、必要な場合の該当機能と検証記録 / [A2](research.md#a2--rust版で使う既存機能) [A3](research.md#a3--運用と切断を測る既存の道具)
      依存: T1
      AC: AC1, AC2, AC3, AC4
