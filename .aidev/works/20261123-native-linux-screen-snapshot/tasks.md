# タスク · X11の画面取得

- [x] T1: モニターの識別・bounds・選択期限と一回の消費、対象の一致、PNGの上限を実装する。独立点検対象。
      対象: `crates/desktop-assistant/src/screenshot.rs`、同ファイルの試験（一覧と再読込み・取消の読取り0回、確定1回、期限内外、同寸法の別モニター、寸法・画素とバッファ上限） / [A1](research.md#a1--固定typescriptの画面取得) [A2](research.md#a2--現行rust-gtkと永続化)
      依存: なし
      AC: AC1, AC2, AC3
- [x] T2: ネイティブの操作、選択したモニターの一回の取得とプレビュー、明示先への新規保存を結線する。実X11で取得窓が写らないこと、選択モニターの寸法・実画素と一枚のプレビュー、保存先競合・書込み拒否、取消と閉じる位置、確定保存の終了を検証する。X11以外の方式は画面に理由を出し、読取り0回で拒否する条件も確認する。独立点検対象。
      対象: `crates/desktop-assistant/src/linux/screenshot_window.rs` とCLI、`scripts/smoke_desktop_screenshot.py` とXvfb補助、`gdkx11`とCairo Xlibの依存ロック、検証記録 / [A2](research.md#a2--現行rust-gtkと永続化) [A3](research.md#a3--実機での再現方法)
      依存: T1
      AC: AC1, AC2, AC3, AC4
