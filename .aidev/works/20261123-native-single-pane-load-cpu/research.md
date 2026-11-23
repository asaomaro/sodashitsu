# 調査 · 1ペイン時の端末出力CPU

## A1 · 固定測定

[前回の正式比較](../20261123-native-terminal-load-cpu/test-result.md) の改善候補 `5301a9ed` は1ペインのCPUが8.685%、同じ期間の固定Nodeが7.683%。9・32ペインでは予算内。条件は実TTY、直結2本、1 MiB、64 KiB/s、132x43、履歴5000、各3試行。新しい候補にも同じ採取を使う。固定Nodeの元ソース `packages/tui/src/render/Renderer.ts` と `Screen.ts` は [前回の調査](../20261123-native-terminal-load-cpu/research.md#a3--rust-tui) に照合を保存した。

## A2 · 残りの処理

`5301a9ed` の固定バイナリーの1ペイン診断では、サーバー1402標本中、約607が `RenderCache::buffer`。毎回普通と代替バッファの全行を `RowStamp` で照合する。現在の `crates/terminal/src/render.rs::RenderCache` のキーは `third_party/alacritty_terminal/src/grid/row.rs::RowStamp` でローカルのグリッドが生成する。通信や拡張から文字列をキーとして受け取る処理とは別の表。

TUI1091標本中、保持行のハッシュ表参照279、ハッシュ90、Serdeの `ignore_value` と `skip_to_escape` は計117。現在の `crates/tui/src/connection/tab.rs::receive` は管理WSのイベント名と対象を読む。`crates/tui/src/projection.rs::Projection::apply` はイベント名と、型の決まった本文を順に読む。既知の投影型を接続の型付きイベントに渡すと、本文の厳密な検査を保ったままイベント名の同じ読み取りを1回除ける。公開APIの単一投影読み取りは現在の型の判別を使う。 [PC標本](../20261123-native-terminal-load-cpu/evidence/optimized-1-pane-profile.log.gz)

## A3 · 追加改善後に残る解析とハッシュ

固定 `d09a6e7d` の直結正式試行では、1ペインのCPUが6.999%、同組の固定Nodeが6.637%。PSSの予算には全条件で達し、9・32ペインのCPUも予算内。1ペインではCPUが5.5%超過した。[実測](test-result.md#最初の追加候補)

この候補の1ペインの追加診断ではTUIの1206標本中、行キーのハッシュ表参照278、ハッシュ97、JSONの値の読み飛ばし66と文字列の読み飛ばし41。サーバーは1295標本中、`RenderCache::buffer` 417。`connection/tab.rs::receive` は同じフレームから `kind` と `frame_target` を別々に読んでいる。対象のフィールドを借用することで二重走査を減らす。`projection.rs::RowKey` の生成済み表記は同じ二つの `u64` に落ちる。キーの全値とランダムシードを保持しつつ、通常のキーのハッシュ入力から余分なenum識別子を減らせる。[固定診断の全標本](evidence/first-followup-1-pane-profile.log.gz)
