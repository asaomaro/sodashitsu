# 実行・保存基盤の実装状況

現在のnative実行基盤の制約と確認済み範囲です。旧Nodeとの一致は受入条件にしません。全体の進捗は[migration/progress](migration/progress.md)、登録/承認は[native登録](extensions-registration.md)・[native承認](extensions-trust.md)を参照してください。

## 製品サーバで拡張を動かす

Linuxの`soda serve --state-dir ABS`が拡張ホストを所有します。指定state directory内の`extensions.json`に[native登録](extensions-registration.md)の現在形式を保存します。JavaScriptはNode.js、nativeは指定した実行ファイルを別プロセスで起動し、標準JSONのNDJSONで通信します。未登録なら拡張の子プロセスを起動せず、nativeだけならNode.jsは不要です。

拡張の通信処理には[現在のRust SDK](extension-sdk.md)と[Node.js SDK](node-extension-sdk.md)を利用できます。両方を同じホストへ登録できます。

[配布物の作成・検査](extension-packages.md)はローカルCLIから利用できます。配布物の導入台帳/登録管理・有効化は後続です。

```json
{"schema_version":1,"extensions":[
  {"id":"my-rust","execution":{"kind":"native","program":"/absolute/my-extension","args":[]}},
  {"id":"my-js","execution":{"kind":"javascript","script":"/absolute/extension.mjs","node":"/absolute/node"}}
]}
```

state directoryはサーバのprivate directory（0700）、設定ファイルは所有者だけが変更できるregular file（推奨0600）にします。省略したuser登録のcwdはstate directoryです。別の作業場所が必要なら登録の`cwd`へ絶対パスを指定します。childへ渡す通常環境はPATH/LANG/LC_ALL/TZ、HOMEはstate directory。現在の`SODA_SERVER_URL`と拡張ID/scope/run IDはホストが注入します。一般のAPIキーやサーバ認証tokenは継承しません。別プロセスはOS sandboxではありません。

workspaceのcwdからGit project rootを解決し、その`.soda/extensions.json`も検出します。未承認のproject登録は`pending`で起動しません。承認・無効状態は同じstate directoryの`extension-approvals.json` / `extension-state.json`という現在形式だけを使います。画面からの承認・拒否・取り消しと有効/無効に対応します。現在登録の追加・編集・削除は[登録編集画面とHTTP](extensions-registration.md)に対応しています。配布パッケージ操作は後続です。未承認を自動許可する入口はありません。

現在提供する拡張要求は`ext.features`と`ext.panes`です。pane一覧には`id/workspaceId/tabId/label/cwd/shell`があり、project拡張には同rootのpaneだけを返します。paneのUUIDは保存されたものを使い、PTYのrun状態は含みません。追加・削除は通知へ反映しますが、管理処理中は追従が遅れることがあります。pane変更・display・ask・agent等の業務サービスは後続実装です。機能一覧は利用可能な2要求だけを広告します。

管理HTTPはログイン済みCookieと通常のHost/Origin境界が必要です。URLのquery指定は受け付けません。 通常CLIでの一覧・ログ・再起動・再読込は [sodactl の拡張管理](sodactl.md#稼働中の拡張を管理する)を参照してください。

| 操作 | 要求 | 結果 |
|---|---|---|
| GET `/api/v1/extensions` | bodyなし | `ready/problem/extensions/problems`（一覧と読込診断） |
| POST `/api/v1/extensions/log` | JSON `{"key":"user:my-rust"}` | `key/lines/dropped` |
| POST `/api/v1/extensions/reload` | bodyなし | `completed:true` |
| POST `/api/v1/extensions/restart` | JSON `{"key":"user:my-rust"}` | `completed:true` |
| POST `/api/v1/extensions/candidate` | JSON `{"key":"user:my-rust"}` | 現在の全登録JSON、scope/root/digestと判断 |
| POST `/api/v1/extensions/change` | `operation_id/key/digest/change`、実画面の`Soda-Connection-Id` | 受理した操作の結果record |
| POST `/api/v1/extensions/operation` | JSON `{"operation_id":"UUID"}` | 同sessionの保持中record（読取のみ） |
| POST `/api/v1/extension-registrations/read` | userか既知workspaceのproject target | 現在文書/source version/診断（読取のみ） |
| POST `/api/v1/extension-registrations/edit` | operation_id/target/version/edit、実画面接続header | 登録編集record |
| POST `/api/v1/extension-registrations/operation` | operation_id | 同sessionの登録編集record（controlと照会domainを分離） |

一覧の各項目は`key/id/scope/configured_enabled/disabled_by_user/group_writable/decision/state/failures/run_id/digest/last_exit`です。`last_exit`はnullか`run_id/code/signal/at/reason`（atはepoch ms）。`problem`は最初のhost開始処理に失敗した場合の固定診断、`problems`は現在の登録/保存の診断です。`ready`は初期読込処理が終わったことを示します。登録単位の失敗はstate/last_exitで確認してください。logは最大200記録行に未完行を加えて最大201行、各行4096 UTF8 bytes、切捨て件数をdroppedで示します。

管理待ち行列は8件で、満杯やホストbusyは429、対象なし404、不正入力400、未認証/実行前に失効した認証は401、停止/内部失敗は503です。既定上限はbody8KiB、handler待機10秒。登録編集の明示POSTだけ、本文受信前の実画面認証を条件に128KiBです。再起動・再読込の受理後は接続を閉じても処理を続けるため、timeout/切断を取消成功と扱わず一覧のrunを確認してください。reload完了は読込処理の完了であり、不正登録が有効になった意味ではありません。診断を併せて確認します。

サーバ終了では受付を閉じ、拡張groupを停止・回収し、IO/request workerの実完了までstate leaseを保持します。10秒以内に終了確認できないと`ShutdownIncomplete`を返し、独立回収taskは継続します。サーバプロセスやTokio runtime自体の強制終了はgraceful回収保証の範囲外です。

```sh
./scripts/smoke --extensions
```

この終了する隔離試験は、試験専用Rust binaryとNode.js scriptを使い、実サーバの認証HTTP・NDJSON・scope・登録更新・再起動・終了を検証します。製品に試験binaryを同梱しません。`cargo test --features test-support --test extension_runtime --test extension_controls --test extension_registrations -p sodashitsu-server`を直接実行する場合は、build済みRust peerへの絶対パスを`SODA_TEST_EXTENSION_BIN`に設定します。

## 画面での管理

1. ログイン後、ヘッダーの「拡張機能」を開きます。一覧でuser/project、実行状態、承認待ち、設定自体の無効と利用者による無効を区別できます。
2. 登録を選ぶと、key・scope・プロジェクトroot・digest・実行先/引数/cwd/allowを含む全登録JSONと、現在run/最終終了を表示します。「ログを見る」で標準エラー出力を読みます。通常監視は開いている間だけ2秒間隔、登録本文は選択時と「登録内容を更新」で取得します。
3. 有効/無効、再起動、設定の再読込には確認画面があります。プロジェクトの承認・拒否・取り消しでは、rootと登録全文を確認して確定してください。設定ファイル自身の`enabled:false`は画面から解除しません。有効にする操作だけで未承認projectを実行可能にすることはありません。
4. 登録のdigestが変わると確認を破棄します。内容を明示更新して確認し直してください。閉じる/Escapeは未送信の確認を破棄します。送信済み変更は継続し、再表示すると保持している操作IDから結果を確認します。ログアウト・session失効ではprivate表示を消します。

永続変更の`change`は`{"kind":"enabled","enabled":false}`、`{"kind":"approve"}`、`{"kind":"deny"}`、`{"kind":"revoke"}`です。毎回新しいcanonical nonnil UUIDのoperation_idと確認した小文字hex64桁のdigestを送ります。実native WebSocketで登録された同sessionの画面接続を必要とし、固定文字列のIDや別sessionの接続では許可しません。拡張自身のNDJSONにはこれらの管理要求を公開しません。この境界は完全なユーザー資格情報を盗んだプログラムや同じOSユーザーを隔離するものではありません。

結果recordは`operation_id/write_id/key/digest/change/status/changed/error/effect/cleanup_incomplete`です。statusはqueued/running/uncertain/succeeded/failed/rejected/cancelled/timed_out、effectはnone/unknown/replaced。write_idは開始直前や結果不明の段階でもnullの場合があります。保存の成功・拒否・取消・不明と後処理未完了を区別します。処理中の追加保存はbusyです。画面を閉じたりHTTP応答を失っても、受理したIOと回収の所有は破棄しません。

結果はサーバメモリ内で最大32件、確定後5分です。処理中は削除せず、満杯時は古い確定結果から削除します。同IDの重複拒否は保持中だけ。別session/未知/期限切れ/削除は404、サーバ再起動でも記録は消えます。**404や通信断は「未実行」の証明ではありません。**変更は自動再送せず、現在の保存済み状態を確認してから、新しい明示確認と新規IDで次の操作を行います。再接続後は同じsessionで結果を読めます。reload/restartの結果が不明なら一覧の現在runを確認します。

画面の応答読取は一覧/logが各2MiB、候補128KiB、操作record16KiB、他の既定HTTPは64KiBです。サイズ超過や不正な応答は診断し、上限を無制限に引き上げません。閉じると定期監視と読取だけを止めます。確認画面内ではTab/Shift+Tabが循環し、キー入力は背面の端末へ送りません。

## 拡張NDJSONの行診断

行framingとログは[native stream形式](extensions-streams.md)へ置換済みです。旧Node一致/UTF16の受入は廃止しました。

## Linux の拡張process transport

`crates/extension-host` の `process` featureで、明示したprogram/args/cwd/envの子を起動し、
有界stdin/stdout/stderrと停止/終了を扱える。native設定を読むcontrollerも接続済み。
環境フィルタ/Node探索はlaunch module、同期rate/coalesce/outboxはflow moduleで実装済み。承認/scope/rateの受信pumpとrestartはcontrollerに接続済み。製品サービスと配布は後続。

```sh
cargo test --workspace --all-features --locked
cargo clippy --workspace --all-features --all-targets -- -D warnings
cargo build --release --locked
./scripts/smoke --process
```

`process`はTokio1.54.1/nix0.31.3のoptional依存。通常のcodec/診断利用はこのfeatureを要求しない。
`test-support`はnative試験用fixtureとsmokeをbuildするためのfeatureで、製品拡張の配布形式ではない。
開発/相互運用テストとprocess smokeにはNodeが必要。PATHから見つからなければ`SODA_TEST_NODE`へ絶対パスを指定する。
Rust/native子の通常実行にNodeは不要。

APIはTokioのIO/time付きruntimeを要求する。LaunchSpecのprogram/cwdは絶対パス、envは完全な指定集合。
transportはambient envを継承しない。上位hostが承認/環境解決を済ませてから呼ぶ必要がある。
`try_send_line`の成功はqueue受付であり、子側の処理完了ではない。LFを含む入力は拒否する。
`close_stdin`は受理済み行を流してEOF、`stop`は途中のqueueを打ち切って終了できる。

入力は512行/8MiBで書込中も含める。stdoutは64packet/8MiB、stderrは64packet/256KiB。
packetを利用側が保持する間もpermitを保持する。これらは予約byte量で、RSS/PSSそのものではない。
readerの最大4MiB tailと処理中packet/read bufferは別の有界作業領域。

Linuxではsetsid後、leaderをWNOWAITで未回収に保ち、SIGTERM→2秒grace→SIGKILLを送ってからreapする。
cleanup期限は3秒、読残しdrainは最大200ms。出力queueを利用側が読まなくてもstopできる。
終了reportのleader_reaped/io_drained/group_signal_error/timed_outを確認し、未完了を成功扱いにしない。
現在のbackendは短時間で終了したleaderにもgroupの2秒graceを適用する。正式な起動/停止/性能受入は未実施。

起動時はSIGCHLD購読を先に登録し、std Child生成直後にGuardで所有してからstdin/out/errをTokio pipeへ登録する。途中登録が失敗しても、所有groupへ最後のKILLを送ってから残るstd pipeを閉じ、未回収Childと既存購読を回収専用taskへ移す。追加signalは送らず、所有を失ったIDは再wait/killしない。private失敗注入の実子3段階と、Guard作成を登録後へ戻す負対照でこの境界を検証している。公開LaunchSpec/Process/NDJSON/rateの契約は変えない。

200ms drainの打切りはio_drained=falseで表し、3秒以内ならtimed_out=false。全体cleanupの3秒超過は、OwnershipLostであってもtimed_outへ反映する。reapのOS errorと期限超過を同じ意味へ潰さない。

Process dropは停止要求を出し、runtime終了/manager dropでもguardが所有groupを強制終了する。
runtimeがなくなる場合はasyncでの完全reapを保証できない。孤立zombieの最終回収はinitの責任。
別コードがwaitpid(-1)等で本childを回収することは禁止。意図的にsetsidでgroupを離れる子孫は封じ込めず、OS sandboxではない。
Windows/macOSはbackend未実装で起動を拒否する。最終製品の対応対象から外したものではない。

## Linux の拡張起動準備

`launch` moduleは環境の組立と実行先探索を行うstdのみのAPIです。`process` featureで`prepare_native` / `prepare_javascript`がLaunchSpecを返します。承認済み設定から呼び出すための準備で、登録/承認controllerから直接利用します。

```sh
./scripts/smoke --launch
```

認証・pane操作用の環境capabilityキーを除去し、project PATHの相対/空要素を除きます。現在URLは明示時だけ追加します。API_KEY等の任意の利用者変数は維持するため、全秘密情報の除去やOS sandboxを提供するものではありません。非UTF8のOS値は維持し、グローバル環境を変更しません。

Nodeは明示絶対パスを優先し、不正ならfallbackしません。未指定時はPATH順にファイル/実行bitを確認し、自己symlink/hardlinkを除外します。候補を実行してversionを調べないため、Nodeの真正性・version・依存package対応は未検証です。userの相対PATHは明示cwd基準、projectの全要素が除去されれば固定PATHへ置換します。絶対ディレクトリの信頼性や検査後のファイル置換は承認/導入境界で扱います。

nativeとJSはshellを介さずargvを渡します。シェルを使う場合は通常のnative実行としてprogram=/bin/shとargsを明示します。commandの暗黙変換はありません。Linux以外のprocess実行は未実装です。

## 拡張の流量制御と通知キュー

stdのみの`flow` moduleにTokenBucket/DebtBucketとOutboxがあります。時計は呼出側の非負ms、量はu32で、逆行時はrefillしません。

```sh
./scripts/smoke --flow
```

OutboxはUTF8 payload+LFで512行/8MiB。非破棄の応答が入らなければstickyな`StopRequired`を返し、hostは停止する責任があります。droppableは古い順に除去し、破棄数をext.droppedで通知します。marker自体が破棄された場合もcountを回収します。ext.panesの未送信値を同じ位置で置換しますが、上限を超える新値は捨て、既存の未送信値を維持します。行の余剰String capacityはBox<str>への変換で保持しません。予約payloadの上限であり、allocator/collection overheadを含む実RAM上限ではありません。

`front()`は行を保持します。既存processの`try_send_line`が成功したときだけ`ack_front()`で所有を渡し、Fullなら保持します。Outboxとtransportのstdinは別々に最大8MiBなので、結合時は最大16MiBの予約payloadと作業領域があり得ます。誤って全体8MiBや性能目標達成とは表示しません。

smokeは同じOutboxから実native/Nodeのecho子へ600通知を送り、実送信分と破棄countの保存、NDJSON/EOFを検証します。JSON routing/承認/scope/受信pump/restart/ログはcontrollerで結合済みです。rateを追加しただけでhost全体や全OSが完成したとは扱いません。

## 性能入力

[性能条件・採取](migration/performance.md)を参照。性能採取は通常の計測toolとして維持します。旧比較台帳/fixture/入口は削除済みです。

## 拡張要求・応答

[native RPC](extensions-rpc.md)へ置換しました。旧UTF16/RawJson/JS値正規化と原典比較による受入は廃止しました。

## 明示policyの受信rateとstderrログ

`process::spawn_limited(spec, ReadLimits::standard(shared.clone()))`は実stdout/stderr readへbyte桶、stdout packetへ行枠を掛けます。`SharedInput::new()`をhost全拡張へ共有すると合計桶を共有します。stdout2MiB/s burst8MiB、合計8MiB/s burst16MiB、stderr256KiB/s burst1MiB、要求50/s burst100、read片は最低1024byte課金。現在片を処理し、次read前に残る待機を取ります。16行または8msでyieldします。制御はOS sandboxではありません。

低level `spawn`は以前通りrate無指定です。controllerはstandard policyと共有totalを選びます。`ReadLimits::new`/`SharedInput::with_rate`は明示調整用で、製品設定の自動解決ではありません。待機はcancel/receiver閉鎖を監視し、mutexをawait中に保持しません。byte permitは既存通りpacket保持中も予約します。EOFまでのrate待機が既存の200ms drain期限に収まらない場合はio_drained=falseを確認し、読残しなしと表示しないでください。

`logs::LogBuffer`はUTF8 Stringとバイト容量へ置換済みです。上限・標準UTF8復号・controller保持の現在仕様は[native stream](extensions-streams.md)を参照してください。

```sh
./scripts/smoke --input
```

実Node/native子で5行/sの短い試験policyを使い、consumerを800ms遅らせた後、goの送信から6要求がburstを超えて待機すること、invalidUTF8/制御文字/末尾ログ、EOF/回収と、長いrate待機中の非改行flood子の停止も確認します。shared total/非改行read/最小課金/stderr/取消/receiver閉鎖はTokio paused clockの実IO試験でも確認します。これはアプリのformal性能比較ではありません。

## 共通persistと保存結果

`sodashitsu-persist`はdefaultでstdのみ、`runtime`でTokio、`io`でLinux向け有限read/atomic replace/協調lockを選びます。常駐する追加プロセスは不要です。`test-support`のfixtureは試験用です。Windows/macOSのIO入口はUnsupportedで、実装/検証を後続へ残します。確認済み環境はLinux x86_64のlocal filesystemです。

```sh
cargo test -p sodashitsu-persist --all-features
./scripts/smoke --persist
```

hostは全storeへ単一`OperationPool::new()`（最大2件）を共有します。`start(timeout, |ctx| ...)`は内部待ちqueueを作らず、満杯ならPoolFullです。time有効のTokio runtimeで呼びます。単一storeのwriterには`WriterGate`を共有します。タイムアウトやfuture dropでも、開始済syscallを中断できません。workerが実際に終わるまでslotとwriter busyを保持し、詰まった処理を無制限に追加しません。

`BoundedFile`はNOFOLLOW/NONBLOCKでopenした同じfdのregular/uid/mode/sizeを検査し、上限+1までのreadで増大も検出します。`ReadPolicy::private(max)`は現在uidとgroup/other write禁止を指定します。UTF8/JSONは上位domainの責任です。handleはContextを借用しworker外へ返せません。親directoryはcanonical pathとinodeをpinし、現在uid/group-other write不可を要求します。project ancestor全体の信頼性は上位storeの責任です。

保存は`ParentDir`→必要時`LockLease::acquire(ctx, &parent, target, options)`→同lease下で再読込/新bytes生成→`PreparedWrite::prepare`→`commit(ctx, Some(&lease))`です。対象は単一basenameに限定し、leaseは同じparent inode/targetで有効なものだけを受けます。lease不要の保存はNoneを明示します。一時directory0700/file0600で準備し、同じfilesystem内のrenameで置き換えます。cleanupはinode/所有markが一致する既知entryだけで、未知entryやtargetを削除しません。既存parentのchmod/removeは行いません。fsyncは追加しておらず、電源断のdurability保証ではありません。

結果を起動許可と混同しないでください。

| 結果 | 意味 / 呼出側の対応 |
|---|---|
| Finished(Ok) | workerと自前cleanupが完了 |
| Cancelled / TimedOut | 取消がcommit権より先に確定し、対象renameを開始しない。添付monitorのsettledで残るcleanupを追う |
| CommitInProgress | commit権取得後の期限。取消済みと扱わずPendingWrite::waitで最終結果を追う |
| Error effect=None | 対象rename前の失敗。準備directory作成まで無かったという意味ではない |
| Error effect=Unknown | renameを試みたが結果を断定できない。対象を再読込し、許可判定には使わない |
| Error effect=Replaced | rename成功後のエラー/panic/cleanup失敗。成功済みの対象を消さず結果を確認する |

cleanup失敗はerror/settledの`cleanup_incomplete`に残り、取消直後をcleanup完了とは表示しません。commit/cancelは同じ排他区間でdeadlineを確認して一方だけに決まり、1 operationでvisible commitは1回です。async側の受取りをdropしても取消要求が出ます。worker panicは固定Errorへ変換しますが、runtime終了や開始済syscallの有限停止まで保証しません。

lockはpid+乱数markとinodeを確かめてreleaseします。既存lockは128bytesまでで、古い候補のmtime/ctime/size/inode/contentと現在pathを再確認し、nonblocking flockを取れた場合だけ除去します。活動中の協調Rust leaseは時間だけで奪いません。同じstateへの書込みはこのleaseを使う協調writerだけで行います。leaseに従わないwriterとの全競合は保証しません。非協調same-UID/rootやnetwork filesystemに対する完全防御ではありません。

smokeは独立temp内でrelease APIのread/lock/replace、prepare後取消、commit後にresultを遅らせたPendingWrite/cleanupと、release fixture二プロセス各12回のread-modify-writeを確認します。実rename開始権直後にgateを置いた期限競合、crash後lock回収等はunit/integration試験にあります。native登録/承認のStoreへも接続済みですが、製品serverは未完成です。

## 拡張設定・承認・無効状態のstore

`registration`はnative登録、`trust`は全field/root/scope fingerprintと単一decision、`store`は共通persistを使うLinux向けIOです。Nodeをschema実行やhashに呼びません。旧config feature/旧型bridgeはありません。

```sh
cargo test -p sodashitsu-extension-host --features controller
./scripts/smoke --config
./scripts/smoke --controller
```

[native登録](extensions-registration.md)は64KiB/16件、[native承認](extensions-trust.md)は512KiB/256件、[native無効状態](extensions-state.md)は128KiBです。strict UTF8/JSONと単一current schemaを使い、BOMや旧shape/未知版は拒否します。承認はu64 at_msと最後の明示decisionを保存し、日付文字列のreader/locale順/自動間引きを持ちません。不正な既存保存は修復上書きしません。missingだけ空初期化です。

`ConfigStore::new(pool)`へhost共有poolを渡し、user/projectを毎回読みます。userはowner一致とmode022禁止、group/other readableだけならwarningです。projectは.sodaのリンク拒否、同fdの通常file/上限、root/.soda/fileのowner一致・other write禁止、祖先のowner（自分/root）とother write/stickyを確認し、canonical path一致後に読みます。group writeはそれだけで拒否せず`group_writable`へ集約します。同UIDによる差替競合の限界は残ります。

rootはworkspace.cwdから探索し、canonical UTF8/現在OS absolute/4096bytes/controlなしを確認します。.git/HEAD・gitdir pointer・bareのHEAD/objects/refs/configを走査し、gitは実行しません。pointerは固定prefixと末尾CR/LF除去だけでpath spaceを保持します。metadata read上限64KiB、bareはgix-configのno-includes parserだけを使います。取消/Unsupportedは空設定や非repositoryへ変換しません。

保存はlease後の最新read→native plan→有界encode→atomic commitです。Changed=falseなら保存しません。Finished/Cancelled/TimedOut/CommitInProgressとworker settlementを区別し、effect/cleanupを上位へ保持します。signatureはmtime/ctime/size/dev+ino/mode/uid/typeの内部観測値です。未使用旧config/approval/raw_json sourceと拡張専用fixture/generatorは削除済みです。端末の互換profile/quirkと未使用旧tools/台帳も削除済みです。製品サービスの結線・他OS・正式性能の検証は後続です。

### JSON値と応答の境界

[native JSON](native-json.md)・[native RPC](extensions-rpc.md)・[native stream](extensions-streams.md)を参照してください。旧JSON正規化/UTF16/RawJsonへの実行依存とexport/featureは解除済みです。

### 拡張ホストのcontroller（opt-in / Linux）

`controller::Controller`は、設定・canonical root・digest・project承認・disabledの有限read、起動準備後の再確認、同じ権限fence内の同期spawnとUUID登録、停止/再起動、stdout request/replyとstderr logを結びます。snapshotはworkspace/paneのUUID・対応・量を検証し、不正時は全操作権を失効します。新しい正常snapshotだけでは復活せず明示startが必要です。旧run/旧epochの処理・exitは新runへ適用しません。scope付きpanes/action/replyはqueue内でも証明を保持し、transportが行を受け取る直前に再検査します。既に承認したNDJSON行をOSの書込み途中で撤回する保証ではありません。

`Ports`は信頼するRust側のサービスadapterです。非同期処理はawait後にも`Authority`で現在run/pane/allowを確認して副作用を行い、guard内からcontrollerへ再入しません。owned_eventの投稿は専用mailboxに入り、callback内からcloseを再入しません。現時点の`NoServices`は`ext.features`/`ext.panes`だけを広告します。display/task/app/plugin等の実サービスは未接続です。特に長時間task/app処理は現在の2worker/2秒の要求経路へそのまま載せず、後続のサービス移植で非同期完了と制御処理を設計・検証してから広告します。

管理保存はtrusted `Ports::is_screen`でscreenだけを認めます。`set_enabled`/`decide`/`revoke`の返す`Ok(WriteTicket)`は**保存開始の受付**で、保存成功ではありません。adapterは`wait()`の`Finished(Ok(...))`を確認してcurrent Web APIの成功へ変換します。途中の`Uncertain`、取消/timeoutを成功扱いしません。slotは全体1件、全新規起動を止め、APIの待機をやめても独立trackerがcommit/settlementまで所有します。disable/revokeは受付直後に対象を保守的に隔離し、保存が失敗しても確定再readまで復帰させません。stopはfence内で保存を取消し、その時点のticketを`StopReport.write`へ残します。`StopReport.complete`はcontrolled childrenの回収結果だけで、完了判定には未確定writeとworkerも別途完了確認します。`Controller::resources()`は子・IO/要求workerの使用中枠、管理/承認pollのbusy、保存ticketを観測します。これは別々の時点の診断値で、原子的・永続的な静止証明ではありません。並行start/writeを行わないよう呼出側を調整し、保持された枠が残る間は未完了として扱います。開始したOS syscallを強制中断する保証はありません。

明示root再確認が失敗したときは、旧bindingを既存scope維持に残しても、新規起動は見送ります。必要状態を以後の全再読込みへ保持し、再確認成功までcacheだけに戻しません。確定したdisabled破損は、他readの一時失敗より優先して全disabledとします。これらは不確かな状態で新規起動を許さないための判定です。root削除による承認整理も同じ保存slotを使い、admission時の現在folder/root/cwdを再検査、approvedのみを取り消しdeniedは保持します。

監視はworkspace/panes変更を100ms（最長500ms）でまとめ、2秒で所有pane範囲、5秒で承認signature、timeoutの5秒再試行は3回、異常終了は1秒から倍増して5回でfailedへ移します。正常終了は自動再起動しません。停止中は通知待ちで定期起床せず、最後のuser handleを落とすと失効・子停止を要求します。同期spawn/信頼adapterの同期処理はstopのfence取得を遅らせ得ます。3秒は同期失効後のprocess manager待機部分の上限です。

追加上限は実子active+closing32、workspace1024/pane8192/snapshot4MiB、IO worker2/要求worker2、run mailbox32/全体8MiB、終了log32件/全体8MiB、各log200行×4096 UTF8 bytesです。上限やdeadlineに達した処理は拒否/待機/失効し、部分JSONを応答しません。完全なOS sandboxや全RSSの保証ではありません。単一controller/session writerが前提です。

`./scripts/smoke --controller`は独立tempで実Node/nativeを同時起動し、hello/filtered panes/features/error、UUID/runIdと環境、再起動、screen限定の無効化と保存、終了を通します。製品server/Vue/TUIや実サービスrouting、配布package、Linux以外、formal資源比較はこの確認の対象外であり、親移行タスクは未完了です。

## タスクの起動provider

実runの `agent-start` と現在main／viewの明示projectに限定する、準備・保存・起動・取消と結果確認は[拡張タスク](extension-tasks.md)を参照してください。未提供providerのmethodは告知しません。作成済みペインは通常のPTY所有・停止・保存へ接続し、一回分の指示を通常復元から再実行しません。
