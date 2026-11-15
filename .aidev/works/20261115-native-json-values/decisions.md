# 決定記録

## D1: 標準Valueの有界coreを先に独立検証

- 背景: 旧UTF16/RawJson/ECMAの公開型を一度に全置換すると多くのconsumerへ広がる。
- 決定: 標準serde Valueの有界parse/encodeを先行し、直後にrequest/reply/controller、config等を順に切替え旧moduleを削除する。
- 理由 / 代替案: 無制限のValue生成でメモリを増やしたり、旧型へ合わせる互換shimを作ったりしない。
- 影響: full/autonomous、小規模core leaf。既存旧moduleを除去済みと扱わず、親T2の残作業を明示する。

## D2: T3は後続工程で消化

- 背景: committed外部smokeとfresh finalはcoding後の工程。
- 決定: codingはT1/T2完了でtasks_done=2、T3はtest/review/deliverで完了後チェックする。
- 理由 / 代替案: 未実施検証を完了としない。
- 影響: leafの証跡を残しlocal着地後も次consumer切替へ継続。
