# タスク · GTK通知判断

通信・保存とGUIの入力境界に関わるT1・T2は独立点検する。T3で固定成果物の全体を検証する。

- [x] T1: 共有判断を現在のデスクトップ管理接続に結び、相関、状態と操作の中断を扱う。
      対象: `crates/desktop-assistant/src/notices.rs::{receive,Feed}` / [A2](research.md#a2--現行のサービスとデスクトップ)
      依存: なし
      AC: AC1, AC2
- [ ] T2: GTKの行に明示操作・保存と失敗の表示をつなぎ、既存の端末を開く機能を保つ。
      対象: `crates/desktop-assistant/src/main.rs::{Launcher,render,add_rows}` / [A2](research.md#a2--現行のサービスとデスクトップ)
      依存: T1
      AC: AC1, AC2
- [ ] T3: 固定X11/GTK・配布Vue・実PTYで判断の双方向反映、保存、遅延、切断と旧対象を検証する。
      対象: `scripts/smoke_desktop_notice_browser.py` と `web/tests/notifications.spec.ts` / [A3](research.md#a3--検証経路)
      依存: T1, T2
      AC: AC1, AC2, AC3
