# 判断記録: 選択 SSH 先での TUI/CLI 残る補助・管理機能とローカル専用境界（T9.04.remote）

## D1. SSH 接続先での TUI/CLI 提供範囲とローカル専用境界の扱い
- **決定**: 既存の SSH 接続先で動作する機能（`Ctrl+B m` マシン切替・リモート PTY 入出力・`Ctrl+B [` スクロールバック・`Ctrl+B G` リモート Git・`Ctrl+B f` ファイル送信・`sodactl machine list` / `state --machine` / `pane info|status --machine`）を維持し、ローカル専用機能（`Ctrl+B S/F/H/a/b/w/i/O/N`）はリモート選択時に無音無視せず明示的な優先通知（`priority_notice`）を出してライブ PTY 入力を継続する。
- **理由**: サーバー側 `bridge/dispatch.rs` で非対応のローカル管理画面（予約・分岐・履歴・グラフ・作業紐付け・ローカルワークスペース・PJ 参照・ワークスペース管理）を SSH ブリッジへ無理に拡張するのではなく、提供範囲とローカル専用境界を実装・文書・実測で完全に一致させるため。`Ctrl+B b`（`LocalAction::LocalWork`）と `Ctrl+B a`（`LocalAction::Graph`）だけが無音 return していたため優先通知を追加し、`docs/tui.md` の `Ctrl+B Shift+O` 記述矛盾も解消した。
