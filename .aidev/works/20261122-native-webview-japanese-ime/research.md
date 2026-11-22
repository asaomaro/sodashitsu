# 調査 · Linux WebViewの日本語IME入力

- Rust版 `web/src/components/TerminalPane.vue` はxtermのキー・データとCompositionEventを扱う。既存コードは変換中の `keydown` と画像取得を抑え、確定済みのデータを通常キーと同じ `Client.input` に渡す。Chromiumの `web/tests/terminal-clipboard.spec.ts` は合成したcompositionイベント中の画像取り込みを回帰確認している。
- 固定TypeScript版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/web/src/components/TerminalPane.vue` と `packages/web/src/term/TerminalRegistry.ts` もxtermを端末描画・入力の部品に使用する。既存の入力部品に実IMEが届く経路を確認する。
- 実X11、GTKのFcitx5モジュール、Fcitx5とMozcを隔離して起動した。専用WebViewの事前試験で、物理 `n i h o n` と変換中に実PTYが空のまま、SpaceとEnterの後に `日本` のUTF-8が届いた。生ログは `/tmp/soda-native-webview-ime-nonroot-pilot.log`。
- 利用者と同じ非root UIDを維持したユーザー名前空間から実IMEを起動できた。`unshare --user --map-current-user --keep-caps --mount --propagation private --net` と一時XDGディレクトリ、専用D-Bus・Xvfbで分離する。rootに写像した初回はMozcサーバー起動待ちで再現できなかった。
- 現在は通常Vueで同じ物理入力、変換中の画像ボタン、確定後の通常キーと画像を通して、WebKit上の変換イベントと、通常管理WS・実PTY・画像保存をまとめて照合する必要がある。

## 通常画面での追加観測

確定前にPTYへ文字が来なかった。確定直後、配布Vueの端末入力で `input` に「日本」、続いて開始無しの `compositionend` に「日本」が来た。xterm 6.0.0の `src/browser/input/CompositionHelper.ts` は終了イベントだけでも入力要素の部分文字列を遅れて送る。この経路で実PTYに「日本本」が入った。ローカル対照は `/tmp/soda-native-webview-ime-diagnostic.log`。FcitxとWebKitの前編集については [GTK入力モジュール](https://raw.githubusercontent.com/fcitx/fcitx5-gtk/master/gtk3/fcitximcontext.cpp) と [WebKitGTKのGtkIMContext連携](https://raw.githubusercontent.com/WebKit/WebKit/main/Source/WebKit/UIProcess/API/gtk/WebKitInputMethodContextImplGtk.cpp) を参照した。

標準WebKit入力メソッドコンテキストの `set_enable_preedit(true)` を窓の初期化で呼ぶと、同じ配布Vueに変換開始・途中・確定が届いた。従来のVueを埋め込んだ `04753a1b` のサーバと、設定を加えたGTKバイナリの組で、変換前のPTY入力なし、「日本」が一度、変換中の画像読み取りなし、確定後のPNGの正常入力を確認した。生ログは `/tmp/soda-native-webview-ime-native-only-pilot.log`。
