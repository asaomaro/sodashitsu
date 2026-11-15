# 決定記録

## D1: RPC consumerをatomic切替し旧共通module削除は分ける

- 背景: Request/Reply/handler/feature/pump/modelの公開型が結合しており、旧型を残す段階adapterは不要という利用者方針。
- 決定: RPCと全consumerを標準Valueへ同時変更し、config等と旧共通moduleの物理削除は後続workへ分ける。
- 理由 / 代替案: 数十fileを超える差分と互換shimを避け、権限と所有を一貫して検証する。
- 影響: full/autonomous。旧moduleが残る現状を明記し、RPC部分の完了だけで親T2を閉じない。

## D2: T3は後続工程で消化

- 背景: 外部committed smokeとfresh finalはcoding後の工程。
- 決定: coding承認はtasks_done=2、T3はtest/review/deliverで実行してからチェックする。
- 理由 / 代替案: 未実施の検証を完了扱いにしない。
- 影響: 実施証跡を残しleaf着地後も次cleanupへ継続する。

## D3: 標準Valueのpure検査をnative coreへ追加する

- 背景: 複数paneのaggregate nodeをclone前に検査する必要がある。
- 決定: json::validate(&Value,Limits)->Result<usize>で構造検査/使用node数を公開し、encoderの同じwalkを使う。
- 理由 / 代替案: 旧proof型のaliasや無制限のarray clone、別のJSON予算実装の重複を避ける。
- 影響: serialized bytesの完全検査はencodeが担当。RPC T1の重要点検にcore公開API追加も含める。

## D4: pane通知の比較には標準encode済み配列を使う

- 背景: scope別pane一覧を繰り返し生成するpumpでは、巨大Valueの二重clone/encodeを避け、数値の-0.0を含む変更を検出する必要がある。
- 決定: 検証済みsnapshotから作った有界配列を標準encoderで一度serializeし、そのStringを前回値と比較する。通知envelopeは固定fieldとこの完成配列だけで組み立てる。
- 理由 / 代替案: Value比較の数値表現差の扱いへ依存せず、旧normalizeや重複key追記も使わない。
- 影響: arrayの予算とwrapper余白は維持。replyは引き続き完成Value全体を有界encodeする。
