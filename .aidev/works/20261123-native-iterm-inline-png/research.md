# 調査 · 端末内のPNG

## A1 · 固定TypeScript版

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/terminal/TerminalHost.ts` と `KittyGraphics.ts::display` では、Kitty入力の一部をセル指定のiTerm2 PNGに変えている。実際の出力は `OSC 1337;File=inline=1;size=…;width=…;height=…;preserveAspectRatio=0:… BEL`。ブラウザーの `packages/web/src/term/imageAddon.ts` でxterm addonを読み込む。`@xterm/addon-image` 0.9.0の `IIPHandler.ts` は復号、`ImageStorage.ts::addImage` はセルごとにタイルを保ち、右端で切って各行の列を戻す。変換器が別に追加するカーソル移動はKitty制御から来る。この作業の直接iTerm2出力には加えない。固定版の設計は `.aidev/works/20260926-kitty-graphics/design.md`。

## A2 · Rust側が所有する端末と行順

`crates/terminal/src/live.rs` のLiveSessionがPTYの分割バイトを `third_party/vte` のProcessorへ渡す。 `third_party/vte/src/lib.rs::advance_osc_string` は64KiBに上限を置き、CAN/SUBで中止し、STは2バイトを待つ。既存のANSI HandlerはOSCを同じ順で実端末へ渡せる。 `third_party/alacritty_terminal/src/term/cell.rs` のCellExtraは稀な属性用。履歴と画面にまたがるセルと、その更新を示すRowStampを再利用できる。 `crates/terminal/src/render.rs::RenderCache` は行のスタンプを鍵に通常・代替の両方を撮り、`crates/server/src/runtime/ws.rs::display` が既存の購読IDとシーケンスで開始・行・完了を送る。現行上限は1フレーム1MiB、全16MiB。

## A3 · ビューと既存クライアント

`web/src/protocol.ts::TerminalModel` は通常・代替の参照と対象を完了時に照合する。 `web/src/terminal.ts::NativeDisplay` と `web/src/components/TerminalPane.vue` は受け取った文字セルからxtermの表示を組み直す。元のPTYストリームが来ないため、ブラウザーへaddonを登録するだけでは画像に到達しない。既存のxterm表示領域と `viewportY` で可視セルを特定する。 `crates/tui/src/projection.rs` も同じ購読を厳格に読む。画像なしの描画と既存のテキスト機能を維持し、現在の画像属性を受け取っても端末画面を切断しない。Webの既存CSPは `img-src 'self' blob:`。

## A4 · PNG検証とリソース

固定のbase64依存と、ローカルにキャッシュ済みのRust `png` 0.18.1を使える。PNGデコーダーの内部上限に加え、画像の辺・画素・出力サイズを確認してから割り付ける。APNGや追加フレームは扱わない。申告サイズと検証済みPNGの長さを一致させ、扱うURLはブラウザーで生成する画像Blobだけ。画像を持たない通常の端末はこれまでと同じセル容量を保つ。

実装ではCRCと復号を確認した後に、PNGの画素・パレット・透明度に必要なチャンクだけを配送用に残す。Rustが復号しない圧縮テキストやICCメタデータをブラウザーに渡さない。下層の実行試験では、縮小により最古の通常行が履歴へ移る既存動作を画像片と文字D・Qの位置で照合した。上限に達した場合は、グリッドの論理範囲から外れてキャッシュにだけ残る行を落としてから、画像枠を再確認する。
