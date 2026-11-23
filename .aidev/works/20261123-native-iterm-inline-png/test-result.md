# テスト結果 · ローカルWeb端末のiTerm2 PNG

- 端末crateの58件に合格した。STを途中で分割した出力、BEL、右端、下端、幅変更時の文字と画像片の移動、代替画面、上書き、消去された履歴の枠の解放、破損PNG、非対応の指定、OSCの中止を確認した。圧縮テキストを含むPNGから配送に不要なメタデータを取り除いた。
- サーバーの投影試験1件と文字TUIの関連13件に合格した。同じ画像の連続区間と安定した行キーを確認した。画像が1MiBのフレームまたは16MiBの取引に収まらない場合にも、文字の完了を送れることを確認した。
- Vue単体600件と製品アセットのビルドに合格した。
- 固定配布サーバーが配信するVueとChromiumで、3場面に合格した。実PTYで描いた画像の画素はRGBA 255・51・16・255。同じrunの新規購読、部分上書き、消去、ペイン切替、同じペインの別run、選択とカーソル、8枚到達後の文字と入力、スクロールバーを使った履歴への移動を確認した。関連するローカルグラフ3件と端末クリップボード10件も合格した。

AC1とAC2は実PTYのセル・行送りとブラウザー上の画面、AC3は境界・破損・上限と文字の継続、AC4は製品が配信したWeb画面と受信フレームで確認した。Kitty、Sixel、残りのiTerm2派生、SSH越しの画像表示、独立文字端末での画像描画はこの受入の範囲外。実機はWSL2上のChromium。

固定ビルドのコミットは `b8caa73ccf1838f91264b5bdeeb3a0ebac12c1df`、SHA-256は `0967b21a6f16ce49ff0d3f1eb8cc9504ca7bd215495a34ac5f53e57afb1a1a06`。 [全ログ](evidence/inline-png-verification.tar.gz)

## 失敗の証跡

最初のテストの縮小時に、既存の端末が最上行を履歴に送る動きが想定と異なった。Rust画像片は隣接する文字DとQに従っていた。修正した試験では同じ2セルの文字と画像片を照合した。

```text
---- live::tests::inline_png_reflows_with_cells_and_keeps_alternate_images_separate stdout ----
assertion `left == right` failed
  left: None
 right: Some((1, 0, 0))
```

最初のPlaywright起動はローカルのコマンドシムがテストの読み込みと同じパッケージを共有しなかった。ルートの依存にあるCLIの入口をNode.jsから直接起動した。

```text
Error: Playwright Test did not expect test() to be called here.
Error: No tests found.
```

ホイール1回では大きなデルタでもスクロールバーが384pxから375pxまでしか動かず、画像を含む先頭の行は表示されなかった。ブラウザーのスクロールバーを上端へドラッグし、先頭マーカーを観測してから画素を判定するよう直した。診断の前後位置も証跡に含めた。

```text
Locator:  locator('.pane-surface[data-active=true]').locator('.terminal-image-tile')
Expected: 2
Received: 0
Timeout:  8000ms
```

## 起動確認

既存の端末起動経路を使う機能。分離した固定コミットで、配布サーバーの実TUIとChromiumを動かした。

```text
smoke: 20261123-native-iterm-inline-png
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_viewer.py "$SODA_SERVER_BIN"
ok Linux terminal viewer: inner/outer PTY, cells, cursor, no forwarding, restore on quit, signal and logout
$ cd web && node node_modules/@playwright/test/cli.js test terminal-inline-images.spec.ts

Running 3 tests using 1 worker

(node:2182959) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/3] tests/terminal-inline-images.spec.ts:66:1 › painted PNG follows a committed PTY, survives same-run subscription and leaves no image in another run
[2/3] tests/terminal-inline-images.spec.ts:128:1 › the ninth image leaves eight painted tiles and terminal input remains usable
[3/3] tests/terminal-inline-images.spec.ts:139:1 › scrollback brings image tiles back with their underlying text rows
  3 passed (17.5s)
smoke: pass (exit 0, 2 本)
```
