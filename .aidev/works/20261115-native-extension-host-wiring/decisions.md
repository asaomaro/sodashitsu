# 決定記録

## D1: 新coreは分離済み、接続はatomic、未使用artifact削除は次leaf
- 背景: registration/trustを独立に実装して検証済み。残るStore/Controller/launchは同じ公開型に結合しており、一時旧型bridgeは利用者方針に反する。
- 決定: producer/consumerを一括直接切替し、旧公開module/featureを解除。未使用file/oracle/toolの物理削除は単独検証できる次cleanup leafに分ける。
- 理由 / 代替案: 新coreとartifact削除の独立seamを既に分け、実行経路変更だけをreviewする。
- 影響: 本workだけで親T2や全compat処理の削除完了を宣言しない。

## D2: T3は後続工程で消化
- 決定: coding承認tasks_done=2、外部smoke/fresh final/local deliverはtest/review/deliverで実施。

## D3: Git設定は有界なstandard parserへ
- 背景: 旧root helperはJS空白/first-key/不正section維持を再現しており、本体に不要。
- 決定: gix-config 0.62.2のno-includes constructorと値だけのevent filterを採用し、入力64KiBを先に制限。
- 理由 / 代替案: 独自Git parserの再実装を避け、引用/boolean/section/最後の値を通常通り読む。依存crateは増えるが、独立release probeは実行体646792bytes/peakRSS4608KiB。製品比較の合格とは扱わず正式性能は後続。
- 影響: sha1 featureが必要というcompile probe結果を反映。承認fingerprintは別のSHA256のまま。

## D4: gitfileのpath spaceを保持
- 背景: root primary確認でGit公式read_gitfile_rawは固定prefixとCR/LF除去だけで、JS trimのようにpathのspaceを落とさないと確認（research A9）。
- 決定: strict UTF8と同じ形でpointerを扱い、spacesを含む正規pathのnative試験を置く。
- 影響: designのASCII余白という曖昧な記述を具体化。旧挙動再現や追加FS解決は行わない。

## D5: crossでJSON/RPC概要のconsumer説明を同期
- 背景: T2の資料対象からnative-json/extensions-rpcの旧consumer説明が漏れていた。
- 決定: 該当2文書もT2へ含め、実行依存解除とdead file物理削除を区別する。
- 理由 / 代替案: sourceや現行acceptanceを変えず、資料の不整合だけを直す。
- 影響: coding unplanned_lookups=1、cross再点検。
