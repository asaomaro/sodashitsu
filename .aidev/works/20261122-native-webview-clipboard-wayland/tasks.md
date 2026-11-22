# タスク · Linux WaylandのWebView画像貼り付け

T1とT2は取得先・所有権・外部の操作に関わるため独立タスク点検する。T3は横断点検と最終独立レビューで試験を点検する。

- [x] T1 · WebViewが使えるWayland専用の有界読取りを用意する。
      対象: `crates/tui/src/clipboard.rs` のWayland読取入口と単体検証。
      依存: なし
      AC: AC1, AC2, AC3
      既存の子・サイズ・期限・MIMEを使い、指定したバックエンドでのみ読む。

- [x] T2 · 実GTKのバックエンドをWebViewの画像ボタンに結び付ける。
      対象: `crates/desktop-assistant/src/webview_main.rs`、`webview_clipboard.rs`。
      依存: T1
      AC: AC1, AC2, AC3
      通常窓と専用窓が同じ明示指定を使い、画像取得の許可と失効条件を共有する。

- [ ] T3 · 隔離Swayの実GTK・WebKit・PTYで検証する。
      対象: `scripts/smoke`、Wayland画面の試験、`docs/desktop-assistant.md`。
      依存: T1, T2
      AC: AC1, AC2, AC3
      通常・専用窓、取得バイト、端末入力、制限、失効、回収、X11とTUIとIMEの回帰を確認する。
