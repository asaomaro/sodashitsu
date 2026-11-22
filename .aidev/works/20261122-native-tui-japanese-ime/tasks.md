# タスク · Linux端末の日本語IME入力

試験と文書を扱うため、境界をまたぐ結合は横断点検と最終独立レビューで確認する。製品側の修正が必要と分かった場合は該当タスクを分け、コードの点検を行う。

- [ ] T1 · GTKの実IMEを隔離する起動手順を共用する。
      対象: `scripts/smoke_desktop_webview_ime.py`。
      依存: なし
      AC: AC1, AC3
      XDG、D-Bus、マウント・ネットワーク・PIDの境界を二つの試験で使えるようにする。

- [ ] T2 · 実VTEとFcitx5/MozcからRust TUIの日本語入力を確認する。
      対象: GTK VTEの試験と既存の実PTY・WS中継部品。
      依存: T1
      AC: AC1, AC2, AC3
      変換前、候補表示、確定後、通常キー復帰、TUI終了後の実PTYを照合する。

- [ ] T3 · 起動確認を登録し、利用時の確認範囲を記録する。
      対象: `scripts/smoke`、`docs/tui.md`。
      依存: T1, T2
      AC: AC1, AC2, AC3
      固定した配布物でIME、既存WebViewのIME、TUI入力の回帰を確認できるようにする。
