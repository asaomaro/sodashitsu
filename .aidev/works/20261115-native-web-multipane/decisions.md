# 判断の記録

## D1: 親T6の同時表示を継続
背景: Web操作leafは5efd4e7で着地したが表示は1pane。決定: 次のfull/autonomous leafで多重購読とlayout/ratio/zoomを結線。理由・代替案: ユーザーは全taskを確認不要で継続するよう承認済み。charterなし、旧互換/初回引継ぎなし。影響: local task commit、最後のみpush、T7以降と正式性能は親に残す。requirements独立R1ゼロ、researchはrootが実装/一次UI資料を照合した。

## D2: ACK待ちを接続全体に制限
背景: 現在8subscription/各3秒ACKを64へ単純拡張するとordered browser paint待ちが累積する。決定: 64subscriptionと全体1transaction、round-robin配信、subscribe replyと初回表示を分離する。理由・代替案: perPane WSの常駐/接続上限を増やさず受信queueを限定できる。影響: Clientはvisible集合/active入力の所有へ置換、旧select adapterは残さない。render payload予算は論理値であり実heap/PSSと区別する。

## D3: 上流点検とT1検証
背景: design/architecture/tasksの独立点検はいずれもR1ゼロ。tasksはdoccheck start後、委譲前にAC行の箇条書きprefixを直しcoverage12/12・gap0とした（指摘由来の修正ではない）。決定: 4task直列で実装。理由: scopeは共同結線が必要で30product files未満。影響: T1の64実pane購読・65番目capacity・unsubscribe・future ACK・3秒timeout・current再起動を含むserver62件成功、scheduler1inflight/巡回unit成功、taskcheck R1ゼロ。新unit最初のborrowコンパイル失敗は一時変数へ分離して解消しraw保持。

## D4: T2独立点検の解除優先と失敗再取得
背景: T2 R1 must2件を修正前にreportした。決定: terminal_beginで接続のtransaction ownerを記録し、hidden化時のrender待ちをcancel raceで解放して、in-flight paneからunsubscribeする。失敗entryを明示し、次view（再選択）でretireしてstatus/subscribeを新規取得する。理由: 64×80msの末尾待ちを3秒ACK期限内へ収め、一時503/capacityを永続的な表示不能にしない。影響: 64paced解放+held paint/再選択unitを追加。優先解除・paint取消・失敗entry再取得の各修正だけを外して個別失敗rawを保持しsource SHA exact復元、90unit成功。実64paneのview切替通信はT4で同時layout結線後に行う。旧browserの同じpane再選択で購読を作り直す前提は廃止されるため、初回paint保留試験を明示再接続へ変更した。

## D5: T2 R2のstatus read待ちも中断する
背景: R2 must1を修正前にreport。追加paneのstatus HTTPが止まると、既存draining paneの解除にも到達できなかった。決定: entry cancellationでstatus fetchのAbortControllerを中断しread待ちとのraceを解放する。理由: 不要な読み取りでACK期限を塞がない。影響: 実HTTPを無視するdeferred mockでも解除が進み、元のreadが遅く返っても購読/描画しないunitを追加。修正だけを外して失敗→SHA exact復元→91unit成功。catchでmalformed protocolのrejectを飲み込まないことも既存試験で維持。点検上限2回を増やさず、R2修正はcross/fresh finalで再点検する。R1版全19browser成功、R2版は再buildしてreconnect/firstpaint/late delete/attentionの4browser成功。実64view切替はT4必須。
