# 判断の記録

## D1: 親T6の同時表示を継続
背景: Web操作leafは5efd4e7で着地したが表示は1pane。決定: 次のfull/autonomous leafで多重購読とlayout/ratio/zoomを結線。理由・代替案: ユーザーは全taskを確認不要で継続するよう承認済み。charterなし、旧互換/初回引継ぎなし。影響: local task commit、最後のみpush、T7以降と正式性能は親に残す。requirements独立R1ゼロ、researchはrootが実装/一次UI資料を照合した。

## D2: ACK待ちを接続全体に制限
背景: 現在8subscription/各3秒ACKを64へ単純拡張するとordered browser paint待ちが累積する。決定: 64subscriptionと全体1transaction、round-robin配信、subscribe replyと初回表示を分離する。理由・代替案: perPane WSの常駐/接続上限を増やさず受信queueを限定できる。影響: Clientはvisible集合/active入力の所有へ置換、旧select adapterは残さない。render payload予算は論理値であり実heap/PSSと区別する。

## D3: 上流点検とT1検証
背景: design/architecture/tasksの独立点検はいずれもR1ゼロ。tasksはdoccheck start後、委譲前にAC行の箇条書きprefixを直しcoverage12/12・gap0とした（指摘由来の修正ではない）。決定: 4task直列で実装。理由: scopeは共同結線が必要で30product files未満。影響: T1の64実pane購読・65番目capacity・unsubscribe・future ACK・3秒timeout・current再起動を含むserver62件成功、scheduler1inflight/巡回unit成功、taskcheck R1ゼロ。新unit最初のborrowコンパイル失敗は一時変数へ分離して解消しraw保持。
