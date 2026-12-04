# 内部点検

requirements R1 Sol must1/should1。書込後に同run・指定engineを観測することと、個別起動がその子を生んだ因果の保証を区別し、検出した介入と未検出外部OS操作の限界をAC3へ明記する必要がある。AC2/4へ中断だけ書かれコマンド未送信の結果確認を追記する。修正/R2は未実施。

requirements R2 Sol medium: CHECK ok/FINDINGS0。rootが因果保証の限界と中断のみの別結果を本文/AC2/3/4へ追記し、内部一貫性のみを再点検。R1解消。

design R1 Sol medium findings4: must CLI全体期限とserver独立4秒/切断の関係が不明、must POSIX shellだけでは現在CtrlE/U行編集の有効性が証明できない、should interruptwritten/commandunwrittenと実PTY無本文のAC明示、nit既存4s+250ms出所の参照。未修正。

design R2 Sol medium CHECKok/FINDINGS0。期限の独立上限/切断検知時取消、標準行編集前提と未保証、二段結果AC、出所の4点を修正。

architecture R1 Sol medium findings2: must phase gate閉鎖前にcallback内で取得する全保護（output/BindingScope/master）を解放する取消順序、should 次段gateのmanual側公開と世代更新の同期点を明示。

architecture R2 Sol medium CHECKok/FINDINGS0。全保護解放後phase失効と、同ownerで世代照合/phase公開/非待機enqueueの順序を修正して内部一貫性点検。

tasks R1 Terra medium CHECKok/FINDINGS0。機能単位2項目、AC/依存/対象/限定試験と正式一回/最終点検の内部整合を確認。実装一次照合はrootが担当する。
