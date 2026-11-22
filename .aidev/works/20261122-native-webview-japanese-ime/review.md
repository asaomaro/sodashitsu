# 独立レビュー · Linux WebViewの日本語IME入力

## 最終独立レビュー R1

固定候補 `1837a6c6` の製品経路は合格した。試験について次を修正する。

- [should] D-Busの起動前に `HOME` とユーザー用XDGディレクトリを隔離し、実際に起動したポータルにも適用する。 [conv:-]
- [should] 修正前を確認する対照に、現在の回帰試験と同じスクリプトと手順を使う。 [conv:regression-negative-control!]
- [should] 確定直後、Mozcを有効にしたまま画像を貼る。変換中と確定直後の画像POSTもWebKit側の中継で確認する。 [conv:e2e-observe-browser]
