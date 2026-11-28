# 実装・実端末の検証証跡

`verification-observations.tar.gz` は 701 ファイル、1,829,952 bytes。
SHA-256: `a49c8c8849b103471d2c8f7cd4eb9f172d01a5fc3796cfdc872e7f3222e116e0`。

- `candidate-v1`〜`candidate-v5`: 凍結ソース SHA、実コマンド、終了、元ログ、保存バイナリの SHA。v1/v2 はコンパイル・新規試験の停止、v4 は整形停止。v3 と最終 v5 は成功。ELF 本体は含めない。
- `gui-v3-r1`〜`gui-v3-r4`: 原失敗のログ、実画面と観測、入力試験ソースの写し。GPU反映の同期、管理接続の失効、入力復帰待ち、外側端末の保持枠を順に切り分けた。成功扱いに変更していない。
- `gui-v5-r1/run-806e54c6cfdba3657b6b4149`: Kitty 6・Xterm 9 の実画面ケースと、実 TTY の ACK 故障ケース。nonce、対象 UUID、実入力、購読・ACK と画素を記録。`xterm-default-caller-red.json` は長い明示 Sixel の呼び出し元の赤0画素を記録する。短い1 commitと既定文字経路では元画像が残る。
- `negative-missing-v3`: 正常画像を欠落時に持ち越す変異が意図した条件で失敗し、ソース復元と保存正例で成功する記録。
- `negative-ack-v5`: タブ側を変異し単一側を実行してしまった R1 の失敗記録。検出成功には数えない。
- `negative-ack-v5-r2`: 実際の単一 viewer の write を ACK 後へ移した変異で `image ACK preceded TTY write` を検出。同じ保存正例は成功。ソース・共有 target の製品は復元済み。
- `related-*` と `viewer-*`: 既存7スクリプトの成功、旧購読総数の失敗とケース別の実測、extended_keys の依存不足による停止。追加キー試験を全数成功とは扱わない。
- `tool-results` と `root-drivers`: ツールの応答、主担当の実行ラッパーと直接照合。再現の条件と判断は `test-result.md`、D8〜D13を参照。

全試験は隔離状態・専用接続を使用。既存稼働状態・認証情報は使用しない。正式な資源比較、他の端末・OS、すべての Kitty/Sixel 命令の対応はこの証跡の主張に含めない。別 worktree の正式起動確認は後続の独立記録とする。
