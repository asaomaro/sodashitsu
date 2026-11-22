# 検証 · Linuxのネイティブ立ち絵

固定候補 `c98f50ed` をクリーンな別作業ツリーでビルドし、GTK 3、Xvfb、独立したD-Bus、マウント、PIDとネットワーク名前空間で起動した。PNG3枚、SVG、素材の由来のJSONのGit blob IDが固定TypeScriptと同じであることを確認した。

- AC1。四つの素材について実GTK画像の境界からX11の画素を取得し、元素材の可視枠の色と照合した。指定を省略すると女性船長を描画した。描画中に各PIDの子プロセスは無かった。
- AC2。GTK画像の実寸は女性船長92×192、男性船長251×512、ロボット船長41×64、アイコン96×96だった。未定義ID、上下限外、小数、値なし、フラグの重複はディスプレイを渡さずに起動し、使用法エラーで終了した。
- AC3。サーバーとセッションのない環境で二つの窓を同時に開いた。片方を実GTKの「閉じる」で終了した後、他方のプロセスと画素を再確認し、その窓も別に閉じられた。

```text
$ ./scripts/smoke --desktop-portrait
ok unknown portraits, invalid sizes and duplicate arguments failed before GTK initialization
ok four original assets painted at the expected visible aspect and size in real Gtk windows
ok closing one offline portrait left the other window drawn and able to close independently
$ ./scripts/smoke --desktop-connection-settings
$ ./scripts/smoke --desktop-conversation
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 4 本)
```

Linux X11で描画を検証した。設定5シナリオと会話4シナリオ、デスクトップの既存Rust試験11件と会話プロトコル3件も通った。
