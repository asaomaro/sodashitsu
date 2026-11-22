# タスク · Linuxのネイティブ立ち絵

素材と画面の変更が中心で、保存・認証・プロトコルに触れない。各タスクの結合は横断点検と最終独立レビューで確認する。

- [x] T1 · 固定TypeScriptと同じ素材と可視枠を同梱する。
      対象: `crates/desktop-assistant/assets/` とLinux専用素材一覧。
      依存: なし
      AC: AC1, AC2
      固定リビジョンとの素材の一致、由来、可視枠の座標を記録する。

- [x] T2 · 起動時の素材選択、拡縮、GTK表示と終了を結線する。
      対象: `crates/desktop-assistant/src/main.rs`、`src/linux/portrait_window.rs`。
      依存: T1
      AC: AC1, AC2, AC3
      既定、ID、64〜512、実描画、GTKの閉鎖を通常のCLIから使えるようにする。

- [x] T3 · 実GTKの描画と独立した終了を検証する。
      対象: `scripts/smoke`、X11隔離試験、`docs/desktop-assistant.md`。
      依存: T1, T2
      AC: AC1, AC2, AC3
      四つの素材の実描画、選択と不正値、サーバー無しでの起動、多重起動と終了を観測する。
