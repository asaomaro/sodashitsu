# 調査 · Linux TUIの選択ペインのカーソル

固定TypeScript版の `packages/tui/src/render/Renderer.ts` は全ペインの描画後に、選択中のカーソルだけを外側へ出す。`packages/tui/src/render/paintPane.ts` は割り付けの列・行より外にあるカーソルを省く。Rustの単一ペインの `crates/tui/src/screen.rs::paint` も、投影の可視範囲と内部カーソルの非表示を照合し、外側モードが既知なら端末カーソルを出す。未知なら同じセルの色を反転する。

`crates/tui/src/tty.rs::Terminal::enter` が、問い合わせの応答で現在の表示・非表示を確認できた端末だけに実カーソルを使う。終了時は問い合わせで得た初期状態と画面を復元する。既存の複数描画は `view/tab.rs::present` で実出力を終えてからACKする。

固定実行物の実2ペイン試験では選択ペインの本文 `P0200` の位置に対してカーソルは [5, 2] と期待されるが、現状は別の位置 [104, 36] にあり非表示だった。外側PTYの実ANSIを `web/scripts/observe-tui.mjs` へ入力して観測した。 [複数表示と入力](../20261122-native-tui-tab-input/test-result.md)
