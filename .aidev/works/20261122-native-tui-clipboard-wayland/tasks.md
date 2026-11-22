# タスク · LinuxのWayland画像クリップボード

読取り経路を個別点検し、実スモークも含む横断点検を行う。完了した機能変更はローカルのコミットに残す。

- [x] T1 · 現行の画像読取りにWaylandを結線する。
      対象: `crates/tui/src/clipboard.rs`
      依存: なし
      AC: AC1, AC2, AC3
      環境からWaylandとX11を選び、固定TypeScript版と同じWaylandコマンドを使う。期限、子プロセス回収と画像選択は既存処理を共有する。Wayland指定時にX11へ落ちないことを個別に点検する。

- [x] T2 · 既存の実PTY受け入れ試験でWaylandを起動する。
      対象: `scripts/smoke_terminal_clipboard.py`、`scripts/smoke`、`docs/tui.md`
      依存: T1
      AC: AC1, AC2, AC3, AC-I1
      独立したWaylandで実画像、通常キーの前後、対応画像がない場合、run切替とログアウト、端末復元を観測する。X11の同じ観測も固定候補で再確認する。
