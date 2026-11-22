# 設計 · LinuxのWayland画像クリップボード

## 入力先と選択

通常Linuxの `WAYLAND_DISPLAY` があるとWaylandから取得する。固定TypeScript版どおり `wl-paste --list-types` でPNG、JPEG、GIF、WebPの優先順を適用し、選んだ形式に `wl-paste --type MIME` を使う。Waylandで画像を読めない場合は同じ実行へCtrl+Vを送り、X11の選択を別に読まない。Waylandの補助プロセスの環境にはWAYLAND_DISPLAYとXDG_RUNTIME_DIR、必要最小限のPATHを渡す。SSHおよびWSLのWindows側は画像取得を行わない。 [TypeScriptの挙動と実環境](research.md)

取得・保存・入力の順番は受け入れ済みの経路を使う。画像は4KiBの形式一覧と16MiBの本体の境界を持ち、合計2秒の読取り期限または取消で補助プロセスを終了して回収する。HTTPは現在の接続・runに固定し、成功時に検証済みパスをその時点のブラケットペーストに従って送る。 [現行Rustの結線](research.md)

## 検証

- AC1。専用のheadless Wayland上で実際に4形式を取得し、内側・外側PTY、保存バイトと前後の入力順を照合する。
- AC2。実Waylandで文字のみの選択、明示したWaylandが利用不可の経路、SSH、通常Ctrl+Vへの復帰を確認する。X11側の独立スモークを回す。
- AC3。画像HTTPの成功応答を保留したまま切替・run再起動・ログアウトを行う。実TTYの出力を保留しても補助プロセスの期限と回収、別runに以前の入力が送られないことを観測する。
- AC-I1。実TTYの拒否表示、巡回、処理中のCtrl+B qと画面・属性の復元を確認する。
