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

## D6: 生存paneのDOM所有をUUIDで固定する
背景: nested flex slotの親splitがcollapseすると同じpaneでもcomponent pathが変わり、購読modelは生存しているのに新widgetが初回snapshotを受けず空になる構造上の危険がある。決定: native Layoutを再帰的に座標へ射影し、同じDOM親のUUID keyed leaf/componentを維持する。最小leaf180x120とResizeObserverで寸法を決め、ratio/zoom/keyboard/pointer previewはPaneLayoutが所有する。理由: layout変化だけでPTY/購読/widgetの所有を作り直さない。影響: design/architectureの内部配置を更新。current Rust ZoomPaneのfieldはenabled、resize_split/zoom_paneのTS variantは未定義だったため追加し、researchの既存実装の断定を訂正した（アンカーfileは正しかったがvariant確認の追加lookup1件）。Terminal初回自動focusを削除し、Appのuser selection/focus revisionだけで完了後focusを扱う。

## D7: T3点検のpointer所有順序を修正
背景: R1 must1を修正前にreport。別splitterのblurが新drag所有を消し、setPointerCaptureがTypeErrorになった。決定: 旧gesture cancel→新target.focus（旧blur完了）→新drag所有設定→captureの順にする。理由: blurによる取消を旧所有に閉じる。影響: 他splitterからdragして比率を保存、再dragをEscapeで戻す、UIキーがPTYへ出ないことを実browserへ追加。fix-only baselineへ戻しVue/Rustを再buildすると同試験が失敗、sourceとcompiled asset SHA exact復元→再build→positive成功。script/生ログ/SHAを保持。全20browserは19成功/1旧Tab順失敗後、拡大button追加に試験を追随しtargeted成功。最初のpartial20runはrequestedView重複抑止を調整したためexit130で中断し、合格数へ計上しない。

## D8: T4のmobile試験でzoom操作後のUI focusを修正
背景: 実9/32/64paneと63unsubscribe/HTTP取消/late focusは成功したが、mobileのzoom解除後にkeyboardで戻れなかった。拡大button自身のfocus assertionでも失敗し、pendingによるnative button無効化でbodyへ落ちることを確認。決定: zoomのtrigger/selection/focus revisionを捕捉し、完了後同じ意図・対象のままusableなtriggerへだけfocusを戻す。理由: UI操作をキーボードで継続でき、遅いreplyは別focusを奪わない。影響: App::zoomをT4対象へ追加（追加lookup1、累計2）、test/docのみの分類を重要taskcheckへ変更する。T3上限を再設定せず、T4が新たに発見した回帰修正差分を点検する。修正単独の負対照も実buildで行う。

## D9: T4 zoomのUI focusとattentionの負対照
背景: D8のpositive2caseを実browserで確認。決定: 復帰処理全体とfocus revision guardを別々に外す2負対照を実施。理由: button復帰だけでなく遅いreplyで別focusを奪わないことも捕まえる。影響: 各baselineでVue/Rustを実buildし対応test失敗、source/assets SHA exact復元→positive再build→2case成功。script/生ログ/zoom-restoration.jsonを保持。新しい64pane/races/inputの5caseは現行実PTY/DOM/ブラウザframeで検証し、3OS/正式PSS比較へは流用しない。

## D10: プログラム準備前にraw入力を送る試験競合を解消
背景: final serverのreconnect試験が一度stream timeoutとなり、単独再実行は成功した。旧試験はsubscribe登録/初期snapshotをraw program準備完了と扱い、tty.setraw前にCを送っていた。決定: fixtureに起動gateを設け、reconnect試験では1秒意図的にprogram開始を遅らせてRED準備markerを待つ。他のcold raw入力試験もmarkerを待つ。理由: PTY受理とアプリがraw入力を受けられる状態は別の契約。影響: marker待ちだけを外す負対照で同timeoutが確実に発生し、source SHA exact復元後server62全成功。Rust fixtureをT4対象へ追加、追加調査1件（累計3）。製品の入力処理や期限を緩和していない。

## D11: 観測上限の通知理由を保持
背景: shared budget超過でobservation_limit通知の直後にprotocol_error通知が上書きし、Vueには具体的な理由が残らなかった。決定: protocolの終了処理へOperationError(observation_limit)を渡し、最後の通知を観測上限として保持する。理由: 入力停止を維持しながら利用者が表示量超過を判別できるようにする。影響: Client/unitをT4対象へ追加し、最終通知のassertionを強化。T4 R2とcross/fresh finalでこの修正も点検する。

## D12: T4 local検証と点検の完了
背景: T4 R1/R2は指摘0件。決定: 追加lookupはD6/D8/D10の累計3とし、4task local commit後にcross→test外部smoke→fresh finalへ進む。理由: 製品の受入はtask単体の成功で完了しない。影響: 現server62/frontend91/browser25の178uniqueを確認。browser全25はD11前、D11後は関連3browserを再buildして確認し、current全25はcommitted外部web smokeでも検証する。clippy全workspace/all-targets/all-featuresとfmt成功。外部17smoke/fresh final/親T6全体・性能はまだ受入済みとしない。

## D13: test R1外部smokeで生存paneの不要な再購読を修正
背景: 外部b76cc7aの--webは24/25でnarrow close後focus失敗。testをsent_back、coding承認を外して再開。独立target/config exact復元/external cleanは確認済み。rootのfocus/close呼出traceで、端末へのfocus自体は成功し、83ms後にfocus呼出なしでtextareaが失われることを再現した。原因: selectedがdomainから消えた直後、visible watcherが一瞬の空集合をClient.viewへ送り、生存paneまでdraining→unsubscribe/status null→widget再生成していた。決定: itemsが残りselectedだけが未修復の場合はvisible配信を待ち、items watcherの後継選択へ集約する。理由: DOM/モデル/入力所有を生存paneのまま保つ。影響: close後の新しい入出力markerとtextarea node identity、不要なunsubscribe不在の回帰を追加する。診断コードはsource exact復元で撤去、raw traceのみ保持。T4のtaskcheck上限は増やさずcross R2とfresh finalで再点検する。

## D14: survivor guardの負対照と再点検
背景: D13のguardだけを外してVue/Rustを再buildすると、新caseで同じclose後focus失敗が再現した。決定: source/assets SHA exact復元→再build→既存narrowとsurvivorの2case成功を確認し、cross R2へ提示。理由: 単にfocusを再設定するのではなく、生存widget/input所有と購読を維持する。影響: cross R2指摘0、T4を再完了し追加local fix commit後、coding再承認→test R2のcommitted外部17smokeへ進む。追加caseでbrowserは26、重複を除く最終対象は179。T4/cross上限を増やしていない。

## D15: fresh final R1の受理済みresize結果を保持
背景: fresh final R1 should1で、owner世代変更後の受理済みresize失敗が捨てられる指摘。reviewへ記録してsent_back、test/coding承認を外し再開。決定: 未送信jobは従来通り破棄し、送信済みrequestの失敗はhidden/new runでもcaptured pane/run付きで通知する。Appは短いpane/runとサイズ変更の失敗を表示し、新しい入力先を変更しない。理由: 古い未送信処理と受理済みの結果不明を混同しない。影響: unit hidden/new-runの2caseと、実HTTPで受理後replyを保留しtabを切り替えて503とするbrowserを追加する。T4/crossの上限を増やさず、fresh final R2で修正差分を再点検する。

## D16: resize受理済み結果の負対照とlocal修正commit
背景: D15を修正しhidden/new-runの2unitと、serverが200で受理したresizeのreplyを保留→tab切替→503にする実browserを追加。決定: owner世代で通知を抑止するguardだけを戻す負対照を行った。理由: 通知漏れをunitと利用者が見るalertの双方で捉える。影響: negative unit2件とVue/Rust実再buildのbrowserが失敗、source/assets SHA exact復元→positive93unit/1browser成功。元pane/runとサイズ変更の結果不明を示し、新しい入力先を変更せず再送しない。T4/crossの点検上限は増やさずfresh final R2へ。追加caseで最終対象はserver62+frontend93+browser27=182 unique。

## D17: local deliverと継続
背景: fresh final R2ゼロ、current182unique・committed b400c18専用target外部17smoke・config exact復元/external clean・strict verify成功。決定: base5efd4e7からのproduct累計22file/942insert/187deleteとしてlocal deliverする。理由: userの各task local commit/全task後に履歴維持pushという事前指示を適用する。影響: review通算should1（修正済）、taskcheckとは別集計。remoteなし・tracker none、途中push/PRなし。leaf後に停止せず親の残taskを継続する。backlog刻印はなく、親T6の完了分/残scopeと進捗表を同期した。
