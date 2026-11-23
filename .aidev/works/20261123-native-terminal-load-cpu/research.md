# 調査 · 端末出力のCPU時間

## A1 · 直結時のプロセス別時間

同じWSL2の隔離環境で、固定Node版とRust版を実TUIの直結に揃え、各1・9・32ペインで同じ出力を16秒再生した。1ペインのCPU秒はNodeのサーバー0.65・TUI0.72、Rustのサーバー1.02・TUI1.61。9・32ペインもRustのTUIが約1.6秒を使った。1回ずつの実験であり、正式値は直結の3試行ずつで確認する。保存した診断は[経路比較の全記録](../20261123-native-paired-linux-direct/evidence/transport-load-cpu-diagnostic.jsonl.gz)。

## A2 · Rustサーバー

同じ固定実行物を1ペインで直結し、各PIDのユーザーCPUの命令位置を500µsごとに観測した。サーバー1996標本のうち、`RenderCache::buffer`465、行スタンプをキーとするハッシュ表の要素取り出し353、行データのJSON文字列化129、行スタンプのハッシュ77。実際の `crates/terminal/src/render.rs::RenderCache::buffer` は各更新で以前のキャッシュから保存行すべてを取り出し、別の表へ入れ直す。エンジンの行スタンプは行の論理IDと変更世代。異なる行や変更済み内容は異なるスタンプになる。根拠は `third_party/alacritty_terminal/src/grid/row.rs::RowStamp`。

## A3 · Rust TUI

同試行のTUI3312標本のうち、`Projection::receive`631、SipHash182、Serdeの一時データ構築と再読取が複数箇所に現れた。Cライブラリ内の標本は1461で集約した。実装は `crates/tui/src/projection.rs::apply` が内部タグのenumとして汎用の一時表現を作り、フィールドを振り直す。`begin` でヘッダーの全行キーを複製して別の集合に置き、`rows` でハッシュ表を操作し、`commit` で全行の表を作り直す。保持済みの行はArcで共有できる。フレームの正当性を先に検査し、現在の表示を触らず次の表を組み立てれば、同じ境界のまま処理を減らせる。

Nodeの実装では `packages/tui/src/render/Renderer.ts` が最後の格子を保持し、`packages/tui/src/render/Screen.ts` がセル差分をANSIにする。今回のRust計測では `screen::paint_row` の標本は29。本作業ではまずRustで多く観測された転送投影とキャッシュの処理を狙う。Node参照は固定 `176b2025`。

## A4 · 最初の候補を再計測

固定 `836cfff6` の短縮負荷6試行が成功。1・9・32ペインのRust CPUは9.940・10.587・10.175%、固定Node 7.292・8.820・9.309%。正式比較とは異なる論理CPU0–3を使った。実TTYのタブ表示、再接続、質問、待機一覧もすべて通過した。 [短縮生値](evidence/first-optimized-quick-load.json.gz)

同じ候補の1ペイン診断で、TUIのユーザーCPU1649標本のうち `Projection::begin` 364、Cライブラリ552、行表の破棄90。サーバーは1505標本のうち `RenderCache::buffer` 622。行のキーは `RowStamp::token` の小文字16進2値が通常で、TUIは各ヘッダーで通常キーをStringへ割当し、行表にも複製する。表記を変えず内部の通常キーから割当を除く。 [CPU標本](evidence/first-optimized-1-pane-profile.log.gz)

既存Web試験で、表示中のアプリのペインID属性と担当情報ボタンの同じ属性に1つのlocatorが一致した。固定基準 `eed0a514` と最適化候補 `5301a9ed` の両方で同じstrict-mode失敗を再現し、試験では表示領域をaccessible nameで識別する。 [基準の生ログ](evidence/browser-existing-locator-negative.log.gz)

前の確認対象を直した後、一覧を閉じた後の残存端末でも同じ属性の重複が現れた。アプリと端末をともに領域のラベルで識別する。 [二つ目の生ログ](evidence/browser-surviving-locator-negative.log.gz)
