# レビュー記録

## タスク点検ログ

### T1 R1
CHECK: findings
FINDINGS: 1
- [must] CreateOnlyの実rename前に外部machines.jsonが出現するとatomicはConditionChangedを返すが、caller/intent失効と同扱いでknown=trueの旧empty catalogを公開し続ける。原因を区別して実disk衝突はsealする。 — 根拠: runtime/machines/catalog.rs::execute、persist/atomic.rs::commit_with_check(CreateOnly) [conv:-]
修正前report1。actual grant/intentの拒否だけをworker自身が記録し、他のatomic ConditionChangedをunsafe扱いにする。最終チェック直後の実CreateOnly衝突を制御して回帰/旧guard陰性/復元後通常検証を行い、R2へ渡す。

### T1 R2
CHECK: ok
FINDINGS: 0
worker自身のactual grant/intent拒否とatomic ConditionChangedを区別し、実CreateOnly衝突はsealed。追加回帰と書き直したチェック3陰性/復元後12通常試験が成功し、独立再点検で追加指摘なし。計17有効guard/1無効試験（件数外）。fmt/check/diffcheck成功。T2以降/startup/外部formal未受入。

### T2 R1
CHECK: ok
FINDINGS: 0
fixed remote argv/Connect stdin、actual authenticated SSH/Hello/caps/seq、unreaped leaderとgroup signal/reap/FD実join、waiter取消とactual budget2/4保持を独立点検し追加指摘なし。復元後19関連試験（catalog12/SSH7）成功、T2重要guard9はcompile/namedFAILED/exact SHA復元。子累計26有効guard。Root一次Tokio/OpenSSH/既存kernel所有pattern照合済、新unsafe無し。actualRust Bとの共同受入/公開サービス/正式外部/全移行完了をここで代替しない。

### T3 R1
CHECK: findings
FINDINGS: 1
- [must] RealmReadyのoneshot送信成功後、receiverの未poll取消でbuffer内Readyだけがdropし、B realmが未回収になる。送信成功と利用側の実採用を区別し、未受領値dropにも実RealmCloseの所有を持たせる。 — 根拠: runtime/machines/link/driver.rs::event(RealmReady)、link.rs::request [conv:-]
修正前report1。未採用ReadyをRAII deliveryで包み、元のrequest permitとbounded cleanup intentを持たせる。typed APIの実pollでだけadoptし、送信前/送信後buffered dropの両方でactual RealmCloseへ移す。Drop中に新unbounded taskを起こさず、同じ32slot/queueを使い、受付不可ならlinkを閉じる。独立R2/陰性/関連再検証を行う。

### T3 R2
CHECK: findings
FINDINGS: 1
- [must] 未受領Readyのcleanupがqueue中で5秒を超えると通常要求と同じ期限切れ分岐でintentを破棄し、B realmと所有権を失う。期限切れcleanupはlink停止などで終結させる。R1のbuffered取消はRAIIで修正済み。 — 根拠: runtime/machines/link/driver.rs::send、link.rs::Delivery::drop [conv:-]
修正前report1。通常の未送信user要求と、既にB realmを所有する内部Closeを期限切れ分岐で区別し、後者はfail closedとする。個別taskcheckは上限2に達したため追加ラウンドを作らず、この最小修正/回帰/旧guard陰性を記録してcrossとfresh finalへ判断を渡す。

T3 R2修正の一次再確認: Wanted::Closeは観測者が消えても送信し、queue期限/Close拒否なら当該linkをsealする。未送信queryの取消/期限、32slot共有、Ready delivery drop/adopt/stop、control相関不正/未知応答/physical IO failureの全経路をRootが点検。新規回帰4件と追加陰性5実行（改修途中の再確認含む）を成功。T3 control19、復元後関連38/0failed/0ignored、fmt/check/diffcheck成功。mustは修正済み、最後の最小差分の独立判断は個別上限に従いcross/fresh finalで行う。追加個別ラウンドを記録していない。

### T4 R1
CHECK: findings
FINDINGS: 2
- [must] stop/drainと新規scope受付が同じ境界で直列化されず、終了成功の後に新しいowned taskが起動できる。 — 根拠: runtime/machines/scope.rs::Owner::{stop,wait}、Registry::open [conv:-]
- [must] control32枠の一時的不足でowner logoutのclose_realmがBusyとなり、共有link全体を閉じて他ownerの接続を失わせる。失効要求を有限に保持する。 — 根拠: runtime/machines/scope.rs::close、link.rs::Handle::close_realm、親architecture「realmと再接続」 [conv:-]
修正前にreport2。Owner.stopとRegistry.openのaccepted slot取得を同じentries admissionで直列化し、owned workerも送信前にcurrentを確認する。Closeはscope workerが元の5秒絶対期限とintentを保持したままSemaphoreの空きを待ち、入場後も元期限を使う。飽和回帰は実32件のcontrol要求/実Bを使う（初回はvirtual channel16上限で32枠が埋まらず停止した試験構成を破棄、成功/陰性件数外）。受付競合と他owner維持の回帰を追加し、重要guard陰性/復元/独立R2へ渡す。

### T4 R2
CHECK: ok
FINDINGS: 0
stop/admission直列化とfinite owned Closeのslot待ち修正を独立再点検し追加指摘なし。Root最終一次点検でresume ACK不明時の既存scope/capability保持を最小修正し、専用回帰と旧guard個別陰性を追加した。このR2は最後の一行差分の独立判定を代替しない。上限2を守り、cross/fresh finalでその差分を必ず確認する。

### T5 R1
CHECK: findings
FINDINGS: 1
- [must] 実spawn後のFD登録失敗ではfallback reaperだけがPID/Poolを保持するが、manager workerは通常backoff/停止へ進み、actual reap前にcomplete=trueや同profile再試行へ進める。 — 根拠: runtime/machines/ssh/process.rs::spawn/ChildOwner::drop、manager.rs::run/Owner::wait [conv:-]
修正前report1。Reservationのunstarted/started/実終了をtracking watchで保持し、managerのAttempt生成失敗でもactual cleanupを待つ。fallback reaperは実try_wait後だけ終了をpublishし、所有不明はShutdownIncompleteでmachine admissionを閉じる。manager drainはworker/変更ownerだけでなくshared process Pool全枠の返却も待つ。実PID生成→登録失敗注入→reap保持の回帰と、外部probe reservation保持の回帰を追加した。通常17件成功、個別陰性/復元/独立R2へ渡す。

### T5 R2
CHECK: ok
FINDINGS: 0
登録失敗後のactual cleanup tracking/旧PID回収前の同profile retry阻止/Pool全枠終了待ちを独立再点検し追加指摘なし。復元後71関連試験（catalog12/SSH7/link19/scope16/manager17）とproduction check/fmt/diffcheck成功。T5有効陰性16、初回のredundant close試験passは件数外。これを公開API/実起動/正式外部/親共同受入の完了とはしない。T6以降へ継続。

### T6 R1
CHECK: findings
FINDINGS: 2
- [must] disabledにはworkerが無いのにreconnectがWaitingを作り、global serialを15分保持した後でmanagerをsealする。変更前に再接続可能な状態を検査する。 — 根拠: runtime/machines/manager.rs::reconnect/wait_reconnect、operations.rs::Job::run(Reconnect) [conv:-]
- [must] Checking中のcancel_requestedとactual cleanup failureが重なるとcancelledが先にterminalとなり、実回収不明をCancelled/cleanup_incomplete=falseで隠す。 — 根拠: runtime/machines/operations.rs::Job::finish、machines/operations/book.rs::cancelled/fail [conv:-]
修正前report2。disabled/既終了workerは状態を書き換える前に拒否。reconnectの待機はcatalog serialを解放し、枠待ちのために必要な他profile disableを塞がない。待ちの期限/stopをcleanup成功に変換しない。finishはactual effect/cleanup uncertaintyを取消より優先する。実PIDの登録失敗後、fixture自身の子だけを別reapしてactual ECHILDを作る回帰と、private5SSHのcapacity待ち→別profile無効化の回帰を追加。20正常試験成功、重要guard陰性/復元/独立R2へ渡す。

### T6 R2
CHECK: ok
FINDINGS: 0
再接続のeligibility/serial解放/停止と期限、取消とactual cleanup uncertaintyの優先修正を独立再点検し追加指摘なし。復元後91関連試験（catalog12/SSH7/link19/scope16/manager17/operations20）、production check/fmt/diffcheck成功。T6個別有効陰性14/子累計96実行。04公開HTTP-CLI/実起動T7/正式外部T8/親共同受入は未完了として継続。

### T7 R1
CHECK: ok
FINDINGS: 0
actual instance共通化/Shared設置/normal shutdownとfailed startupの実資源回収/旧record非修復/partial retry/公開timeout後owner保持を独立点検し追加指摘なし。全module allowを除去し04待ちの限定expectだけをD17へ明示。復元後machines97/既存bridge54/通常runtime4/transport1の156関連outcomes、production check warnings0/fmt/diffcheck成功。重要guard4 compile/namedFAILED/exactSHA復元、子累計100有効実行（unique logical数ではない）。全体suiteの無理由二重実行を避け、正式全体はT8外部へ残す。T3/T4最後の最小差分はcross/fresh finalへ引き続き渡す。

### Cross R1
CHECK: findings
FINDINGS: 6
- [must] 採用されない Resume Ready を新規作成と同様に閉じると、再開に必要な既存 realm が失効する。 — 根拠: crates/server/src/runtime/machines/link.rs:75 [conv:-]
- [must] Resume 応答後に detach 期限を上書きしてから検査するため、期限後にも Active を公開できる。 — 根拠: crates/server/src/runtime/machines/scope.rs:557 [conv:-]
- [must] 旧接続の停止待ちの間に失効した変更要求でも新しい SSH を起動する。 — 根拠: crates/server/src/runtime/machines/operations.rs:371、crates/server/src/runtime/machines/manager.rs:500 [conv:-]
- [must] 保存不明を実回収より前に確定し、後から判明した回収不明を receipt に反映できない。 — 根拠: crates/server/src/runtime/machines/operations.rs:485、crates/machines/src/operations/book.rs:376 [conv:-]
- [must] 無効 profile の置換の保存が既知でも、probe 回収失敗で予約済み publication を省く。 — 根拠: crates/server/src/runtime/machines/operations.rs:452 [conv:-]
- [must] 外部 smoke は leader の children だけを読み、SSH 子を観測しないまま成功し得る。 — 根拠: scripts/smoke_machine_ssh.py:77 [conv:-]

### Cross R2
CHECK: findings
FINDINGS: 1
- [must] 保存先の不整合で known=false でも実回収が成功し保存効果が None の場合、SaveUnknown が Failed になる。Unknown として保存効果と回収結果を保持する。 — 根拠: crates/server/src/runtime/machines/operations.rs:500、crates/machines/src/operations/book.rs:383 [conv:-]
R1の6件は修正確認済み。R2の限定修正は回帰と元条件の負対照を追加し、上限2のため独立最終レビューで再点検する。

## 最終レビュー R1
CHECK: findings
FINDINGS: 3
- [must] Disable/Remove の保存が既知でも旧 SSH の回収が不明になると、manager の catalog が旧版のままになる。 — 根拠: crates/server/src/runtime/machines/manager.rs:728 [conv:-]
- [must] Replace/Enable/Reconnect で旧 SSH の回収失敗が Stopped→Closed に変わり、操作の cleanup_incomplete が false になる。 — 根拠: crates/server/src/runtime/machines/manager.rs:584、crates/server/src/runtime/machines/manager.rs:621 [conv:-]
- [must] Book の取消と watch 通知の間に新しい SSH を起動できる。起動直前に受付停止と Book の確定済み取消も確認する。 — 根拠: crates/server/src/runtime/machines/operations.rs:225、crates/server/src/runtime/machines/operations.rs:302 [conv:-]
R1は前回の cross の修正、外部ログの643件とSHAを確認。3件を coding へ差し戻す。

## 最終レビュー R2
CHECK: findings
FINDINGS: 1
- [must] 表示状態が Waiting/Pausing になると接続確立中または退役中の実 SSH 子を待たず Reconnect を期限切れにでき、後続の実回収不明が receipt に残らない。 — 根拠: crates/server/src/runtime/machines/manager.rs:105、crates/server/src/runtime/machines/manager.rs:247、crates/server/src/runtime/machines/manager.rs:536、crates/server/src/runtime/machines/manager.rs:939 [conv:-]
R1の3件は修正確認済み。R2の指摘を coding へ差し戻す。

## 最終レビュー R3
CHECK: findings
FINDINGS: 1
- [must] worker 初回実行前に再接続/置換が入ると、引継ぎ済み SSH を古い意図のまま保持し、Reconnect が終わらず、置換は旧 SSH が生きたまま Paused を公開できる。 — 根拠: crates/server/src/runtime/machines/manager.rs:788、crates/server/src/runtime/machines/manager.rs:970 [conv:-]
接続中と Pausing 中の実回収追跡、111件と2件の成立した負対照、外部起動確認を照合済み。引継ぎから最初の worker poll までの競合は別途差し戻す。

## 最終レビュー R4
CHECK: ok
FINDINGS: 0
独立再レビューは、公開前の回線の登録、初回poll前の手動再接続と一時停止、実回収後の次の接続/Paused を確認した。最終修正の関連113件、負対照2件、外部の実OpenSSH起動結果を照合。最終レビュー通算 must=5、全件修正済み。公開API/CLI/Vueと親結合は後続の受入範囲。

## 最終レビュー R5
CHECK: findings
FINDINGS: 2
- [should] 回収結果から OpenSSH 自身の終了コード 0 は分からない。試験用相手の終了ステータスと区別する。 — 根拠: crates/server/src/runtime/machines/ssh/tests.rs:174、crates/server/src/runtime/machines/ssh/process.rs:238 [conv:-]
- [should] タイムアウト時にも子・試験用相手の回収と隔離フォルダの削除を待ってから失敗を報告する。 — 根拠: crates/server/src/runtime/machines/ssh/tests.rs:122、crates/server/src/runtime/machines/ssh/tests.rs:174 [conv:-]

## 最終レビュー R6
CHECK: ok
FINDINGS: 0

`a9e3784..9ed6c42` の限定差分で、自然終了・回収の観測範囲と、期限切れ後の明示停止および試験用相手の回収を独立再レビューした。関連7件を確認し追加指摘なし。
