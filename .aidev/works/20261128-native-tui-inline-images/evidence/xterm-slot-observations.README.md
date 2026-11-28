# Xterm390 の画像保持枠の追加観測

- archive: `xterm-slot-observations.tar.gz`
- bytes: `25918`
- SHA-256: `9531ab26dfb6d42987889980ac641d743f09f181412a5fe2d7c6d37b9aa51bc3`

主担当が固定 Xterm390 の一次実装を直接読み、Sodashitsu を起動しない実端末の対照で調べた。短い通常・代替画面の確認だけでは、長い画像表示でも呼び出し元の画像を保持できるとは言えない点を記録する。

| 代替画面での画像描画・消去 | 開始前の通常画面の赤 | 代替画面の青 | 通常へ戻った赤 | 通常へ戻った青 | 通常へ戻った緑文字 |
|---|---:|---:|---:|---:|---:|
| 1回 | 144 | 144 | 144 | 0 | 226 |
| 20回 | 144 | 144 | 0 | 0 | 226 |

値は同じ隔離 X11 画面上の RGB 画素数。通常画面の赤と代替画面の青には同じ色レジスタを使った。カーソルは画像外へ移した。主担当は両方の復帰後の PNG を直接確認した。これは端末の挙動の観測で、Rust 製品の合格件数やメモリ比較には数えない。

一次資料は固定版の [graphics.h](https://raw.githubusercontent.com/ThomasDickey/xterm-snapshots/xterm-390/graphics.h) と [graphics.c](https://raw.githubusercontent.com/ThomasDickey/xterm-snapshots/xterm-390/graphics.c)。前者の16スロットと、後者の割当て・消去処理を確認した。空きが無い場合の再利用は通常・代替画面をまたぎ、画素の消去だけではオブジェクト枠を解放しない。取得 URL・SHA・byte 数は archive の `root/coding-xterm-source-index.json` にある。この固定版で確認した制限を、すべての Sixel 端末や別版へ一般化しない。

archive は主担当の照合メモ・tool 応答、producer、出力列、実画面 PNG、実コマンドと入力の SHA を含む。端末バイナリ・ライブラリ・外部ソース全文は含めない。実端末は先行調査と同じ隔離した Ubuntu Xterm390 を使い、個別の一時ディレクトリとユーザー・マウント・ネットワーク・PID 名前空間で検証した。共有 driver の引数にある固定 soda は未使用で、両ケースとも `product_started:false` と記録している。

この観測を D12 と設計の入力に追加する。通常画面への明示消去を避ける製品の責務と、端末自身の保持枠による破棄を区別する。既定と明示 Sixel の変更・再受け入れは、この archive 自体が証明するものではない。
