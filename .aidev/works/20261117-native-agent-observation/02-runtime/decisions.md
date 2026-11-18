# 実装方針

## D1: 工程配分 / actual結線
- scopeは親T2のまま。T1はactual caller/Source/有限resources、T2はHub/owner/physical IO、T3で初めてactual HTTPを公開する。T4の外部smokeはtest、fresh final/checkはreviewへ配分しcoding承認時は未checkを許す。child scopeの合格でDOMや親全ACを受入しない。
- global2のadmission leaseは受理Jobとactual blocking closureへ強参照で渡し、observer/ownerが消えても実IO終結前に資源を返さない。OperationPoolはIOの実数/settlementを担い、HubはIO awaitを持たない。current Source/actual authとrun/画面/foregroundはownerの最終採用で再検査する。
- 既存CallerGrantへはreadonly native-runtime一致照合だけを追加し、汎用FS/入力/拡張権限基盤を再構築しない。Sourceのapp instance epochをpaneへ流用せず、membership/PJ epochとHub/owner actual runを組み合わせる。

## D2: 頻度境界
- 親D4に従いglobal8開始/秒はT1 resourcesで既存Windowを使い、run間隔250msはT2 ownerで検査する。拒否はBusy、追加queue/IO無し。自動再試行や全pane pollを導入せず、前回の確認が古くなればunknown/staleとして利用者へ示す。

## D3: actual owner での run 固定と採用点
- actual PTY owner の生成時に owned Probe を保持し、Hub が実 Slot/run を照合した最初の明示観測で Tracker を遅延生成してその run に固定する。全 launch 系の署名へ UUID を追加せず、run 不明の Tracker や推測の活性を作らない。異なる run の受理は禁止し、停止・再起動では別 owner/Tracker になる。
- Source の `with_current` は callback 内の再入/await/通知を禁じる既存契約。最終 guard 内は actual auth/Source/stop/deadline と固定 scalar DTO の採用点だけとし、oneshot の wake/send は guard 解放後に行う。観測は確認時点の snapshot で、採用以降・network到着時点のOS状態を保証するものではない。Tracker の process pin 更新/解放も guard 外とする。
- physical IO 完了と owner 採用を別段階として試験できる test-only AdoptionGate を追加した。実製品の待機・queue・タイマーは増やさず、明示観測なしのIOはゼロ。Ticket は実 worker と owner の両方で保持し、実 IO 終結後でも採用/棄却まで admission を返さない。
- 読解アンカー補完: core DTO の実ファイルは `model.rs`（`dto.rs` ではない）、files scope は `runtime/files/scope.rs`（`workspace_files/` ではない）、core smoke example は推測した `owned_observation.rs` ではなかった。3 回の探索し直しとして coding の unplanned_lookups に加える。既存一次資料の再照合は Root が行い、reviewer へ委譲しない。

## D4: 既知変更と取得不能を分ける
- 親designの `stale` 定義を再照合し、input/output/resize revision・前面 stamp・sample と capture の前面不一致という「既知の変更」は stale に統一した。取得不能/途中不明は unknown、closed は cancelled、unsupported は unsupported。Kind が確定し画面だけ不明な場合の observed/state unknown は維持する。
- 最初の停止テストは固定30msだけで waiter の未完了を見ており、観測 drain を省いても PTY 自身の grace 待ちに隠れて通った。この陰性不成立を計上せず、test-only で実 ExitObserver を受け取り、実 PTY の reap+IO drain を確認した後に観測 IO の待機を検査した。修正後の同じ変異は指定 FAILED となった。

## D5: T2 R1 must の停止待ちを Hub から分離
- 観測の実 drain を pane owner に保持したまま Slot::retire を直列 Hub の Stop/削除から await すると、他 pane と全体 stop が待たされる指摘を受けた。Stop は run の実 completion watch と最大1つの owned waiter/pane へ分離し、実 owner+PTY+観測IOの終結を確認するまで成功を返さない。caller が消えても waiter は Hub の JoinSet に残し、shutdown で join する。追加 Stop は Busy。
- 削除/Close は全対象へ独立 stop を送った後、観測をまだ所有する対象があれば保存・削除公開前に Busy を返す。停止はそのまま進行し、実IOが終結してから再操作できる。通常の保存失敗等と同じく、失敗結果が停止の巻き戻しを意味するものではない。新規未公開 pane の rollback は維持する。
- stop と遅れた observation acceptance の間に隙間を作らないよう、同一 atomic の STOP/ACTIVE arbitration を置く。STOP 確定後に新規 Active を作れず、先に受理した Active は実 settlement/採用まで保持する。queued Info/render reply は観測 drain の前に閉じ、閉鎖時に Hub が Slot.retire へ落ちて観測IOを待たないよう Busy を返す。
- 実 owner completion は通知直後・JoinHandle ready 直前でも確定済みなので finished 判定に含める。agent Job は完了済み owner だけ refresh し、停止直後に NotRunning を返せる。live owner の観測IOを await しない。
- R1修正の探索: topology/owned stop waiter の範囲、domain ClosePane shape、StateFiles domain CAS のfixture条件を追加照合した。D3の3回に加え3回、coding unplanned_lookups 合計6。新規 stop_jobs.rs はT2のHub停止所有の実装範囲とする。

## D6: actual HTTP と Shared の結線
- Shared は Hub が所有する同一 Context を必須で保持する。source/authorityが似た別Contextを新造せず、HTTPは現在のCookie→strict raw DTO→同一admission→actual Hub/ownerだけへ進む。body2KiB/response4KiBと専用AgentFailure wrapperを使い、既存sanitizeで固定agent codeを消さない。
- listenerを閉じる時点でagent admissionをstopし、既存のowned transport drain内でpanesとagent resourcesを両方待ってからauth/namespace解放へ進む。ownerが失われた場合もphysical workerが残ることをactual blocked closure/HTTPで確認し、Resources.shutdownを省いた変異でFAILEDを確認した。shutdown callerが消えてもowned manager/drainを失わない。
- 再利用するHTTP fixtureとabort-owner hookはLinuxのcfg(test)だけに置く。実Cookie/HTTP/native private process/actual observerを使い、実行や権限の架空成功を作らない。正式smokeはCLIの新規利用から開始し、normal restartだけを検証する。
- HTTP fixtureでReplyの相関getterを直接3つと推測したが実物はrequest()だった。model.rsで再照合しtest呼出を訂正。アンカー補完1回を足しcoding unplanned_lookupsは合計7。media陰性初回は誤った変異を不成立として破棄し、guardを外す変異でやり直した。

## D7: cross R1 の owner 自発停止を最終採用へ渡す
- 最初の tick の後に query timeout / terminal resource error 等で owner-local closing になると、外部 stop watch が false の同じ周回で worker結果を採用し得た。最終採用へ実 owner の closing を渡し、Source採用guardも含めて取消として扱う。root/foreground消失の早期検出や次周回のtickだけへ依存しない。
- Linux cfg(test)のfault hookは、actual ownerのpre-select境界でlocal closingを立てる。kernel closeが欠けたguardを覆い隠さないよう、試験時だけOS停止signalを実sampleの採用判定後に遅らせる。sample/実run/Cookie/Source/IOはactual経路のままで、架空のready/完了を返さない。実query timeoutの発生条件自体をこのテストで検証したとは主張しない。
- shared actual completion分岐でclosingをfalseへ変異すると、実HTTPがobservedを返して指定testがFAILEDとなることを確認し、全バイト/SHA256復元した。新しい1論理/1変異を足しruntime計42論理/46variant。unplanned lookupは増やしていない。
