# 決定記録

## D1: 機能を維持して保持表現を改善する
前workの32履歴端末約525MiBという実測から採用リスクを検出した。まず旧候補比0.70以下という内部改善目標を置き、Nodeを超える退行を解消する。親の正式予算は別途未判定。表現/unsafe/CPUとの両立はresearch/designで比較し、安易に機能や互換を削らない。ユーザーの新たな方針確認は現段階で不要。

## D2: 16byte storageをtest-onlyで先行し、切替を共同taskで行う
safe enum24byteとinteger pointer12byteの案を比較し、provenanceを保つ16byteを採用。unsafe核だけ先にcfg(test) moduleで点検し、以後semantic/accessの共同compileを行う。T5はtest/review工程で消化しcoding承認時の未チェックを許容する。子work層は増やさず、通常task単位のlocal commitとする。

## D3: activation時のstorage境界を補完
Termからextra-only restoreを呼ぶためcopy_extra_fromの可視性をcrate::termまでにし、Default hot pathのfrom_partsをinlineにした。T3の明示file一覧外のstorage.rs調整としてunplanned_lookups=1を数える（既存A1のprivate境界）。公開Session/CellRefには影響しない。
