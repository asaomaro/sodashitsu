# 検証 · Linux端末のタブ内複数ペイン表示

一時ディレクトリの実サーバー、通常の認証付き管理WS、実ペインのPTY、実外側PTYを使った。外側PTYのANSI出力を端末モデルで再現し、利用者が見る行・列とカーソル状態を照合した。

- AC1。1・9・32ペインの全件に異なる本文を表示させ、各ペインのIDと本文が対応する異なる枠に描かれることを確認した。132×43から108×35に変えて再描画し、ズームしたタブでは一つの枠を使用した。
- AC2。一つの通常管理WSで、各ペインの最初のrunに購読・投影確認・描画後ACKを行った。外側PTYの出力を実際に止め、初回投影のサーバー確認を進めてもACKが無いことを確認した。出力を再開すると描画とACKが進んだ。外側のサイズ変更と通常キーは内側の各PTYの入力ファイルと寸法を変えなかった。
- AC3。他のタブだけを変えても同じタブを表示した。対象のズーム変更、runの交代、ログアウト、管理WSの切断、終了キーで外側の画面と端末属性を復元し、元のシェルで入力が再び使えた。

## 外部起動確認

固定候補 `7870ea39` をクリーンな別作業ツリーでビルドした。Rust TUI54件、実複数ペイン試験、単一ペインの表示・入力・巡回、再接続、X11画像貼り付けと整形を含む7コマンドが合格した。

```text
$ ./scripts/smoke --tui-tab-view
ok 1 actual panes shared one WebSocket, drew in different cells and resized locally
ok 9 actual panes shared one WebSocket, drew in different cells and resized locally
ok 32 actual panes shared one WebSocket, drew in different cells and resized locally
ok the management ACK waited for an actual tab pane to be painted on the outer PTY
ok a different tab stayed independent, and disconnect, logout, zoom and replaced run restored the outer PTY
$ ./scripts/smoke --tui-reconnect
$ ./scripts/smoke --tui-terminal-view
$ ./scripts/smoke --tui-terminal-input
$ ./scripts/smoke --tui-pane-cycle
$ ./scripts/smoke --tui-clipboard-x11
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 7 本)
```

## 保留中の初回投影の失敗対照

最初の端末投影のcommitを実TCP中継で保留し、制御の最短間隔80ミリ秒を三回以上超える間に後続の購読が発行されないことを調べた。修正前 `7870ea39` の配布用バイナリでは、初回を確認・描画・ACKする前に二つ目の購読を発行した。

```text
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab.py target/release/soda
    assert subscribed == [first], f"subscribed to another pane before the first paint: {len(subscribed)}"
AssertionError: subscribed to another pane before the first paint: 2
```

修正候補 `e3a9aaf4` では、保留を解除すると各ペインの購読・確認・描画後ACKが揃うまで次の購読を待った。初回確認済みの二つのペインに異なる出力を起こすと、元の位置に描き直され、同じrunに追加のACKを返した。終了後に別の管理接続で同じ二つのrunに入力し、実PTYのバイトと出力を確認した。

書込みとACKの準備が期限と同時に成立したときは期限を優先するようにした。最終候補 `0fda2191` をクリーンな別作業ツリーで再ビルドし、Rust54件と、追加した保留・追加入力を含む同じ7コマンドが合格した。

```text
ok a held first projection blocked every later subscription until confirm, visible paint and ACK
ok two established panes repainted later output in the same cells and kept the same runs through quit
smoke: pass (exit 0, 7 本)
```
