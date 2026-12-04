# 内部点検

requirements R1 Sol medium must1/should1。名前再割当て後の別操作と一操作中のinstance固定を区別し、初期名を最初の有効な指定engine観測で確定する時点/確定前の予約解放/確定後の生存名保持/準備とのUUID一致を本文とAC3へ明記した。

requirements R2 Sol medium CHECKok/FINDINGS0。操作中固定と再割当て後の別操作、初期名確定前後の寿命を区別した。

design R1 Sol medium findings4: must初回未命名NameSetの像採取条件、must prompt/keysへalias解決済4UUIDを渡す既存wire契約、should named startでready観測とname pending/failed/unknownのreadiness/exit組合せ、nit worker根拠P10参照。修正前に記録。

design R2 Sol medium CHECKok/FINDINGS0。初回held像、既存4UUID送信wire、namedstart成功/未確定/失敗の組合せとP10参照のR1四点を解消。coverage design5/5。

architecture R1 Sol medium findings2: must 元WS grantを取る前に観測側auth/clients guardが残っていないことと保持中Sourceを明記、must 名前表のlive/予約と元WSBound outcomeの原子公開/切断との勝敗/lock順を定義。

architecture R2 Sol medium CHECKok/FINDINGS0。Sourceのみ保持して元grant取得、同NameTable区間によるlive/予約/Bound原子確定とWSdrop勝敗を明記。

tasks R1 Terra medium CHECKok/FINDINGS0。依存/対象/AC・限定検証・正式一回・役割分担の内部整合を確認。
