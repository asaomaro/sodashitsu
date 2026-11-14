# Rust binary frame の互換検証

現在の Rust 成果物は診断用コーデック/CLIと拡張hostの部品。Rust サーバ、既存 sodactl 全コマンド、TUI/desktop は未実装。
既存 `soda`/`sodactl` への置換インストールはしない。実利用の state-dir や pane を操作しない。

開発には Rust 1.100.0（rust-toolchain.toml）、fmt/clippy が必要。smoke の検証側には Python3 を使う。
現行 oracle の再採取だけ Node.js 26 と固定した参照 worktree が必要で、Rust binary の実行に Node/Python は不要。

```sh
cargo fmt -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
cargo build --release --locked
./scripts/smoke
./target/release/sodactl compat frame-inspect --hex 0200500018004869
# {"cols":80,"paneId":"","rows":24,"text":"Hi","type":2}
./target/release/sodactl compat frame-inspect --file /path/to/frame.bin
```

`--hex` は空白なしの偶数桁 ASCII hex、`--file` は raw binary。診断入力の上限は16 MiB。
正常時は stdout に1行 JSON、エラーは stderr の JSON。終了コードは正常0、IO1、codec/引数/上限2。
この上限は CLI だけで、wire/library に新しい上限を追加したものではない。
`--help` は開発用の範囲を表示する。

library は INPUT/OUTPUT の raw body を借用し、不正UTF8を変更しない。
文字列である pane ID/snapshot は現行 TextDecoder と同じ置換と先頭 BOM 除去を行う。
ID は255 UTF-8 bytesまで。UUID/寸法のdomain検証は後続server層で行う。
Rust encode API は有効 UTF-8 の str と u16 寸法が入力で、JavaScript内部のNumber coercionや孤立UTF16は再現しない。

[fixtures/binary-frames.json](../fixtures/binary-frames.json) は旧ソースを実行したdecode288/encode12ケース。
元commit/hash/Node/正規化範囲を含む。固定seed byte列、BOM/不正UTF8、ID境界、エラー優先順も比較する。
採取をやり直すときは次を使う。参照ソースの hash が変わった場合は自動的に拒否する。

```sh
node .aidev/works/20261114-binary-frame-compat/capture-oracle.mjs
```

検証済みOSはこの作業時点では WSL2/Linux x86_64 のみ。Windows/macOS の build/実機検証は未実施。
この結果から server/TUI/desktop の互換性や性能改善を達成済みとは判断しない。

## 拡張NDJSONの行診断

```sh
./target/release/sodactl compat line-inspect --hex 7b7d0aff0a
# {"bytes":2,"kind":"line","text":"{}"}
# {"bytes":1,"kind":"bad_utf8"}
./target/release/sodactl compat line-inspect --file /path/to/extension-stdout.bin
./scripts/smoke --lines
```

stdoutは行ごとのframingイベントを1行JSONで返す。既定の行上限は4 MiB。
不正UTF8/長すぎる行も診断結果としてexit0。hex/IO/引数の失敗はframe-inspectと同じ終了コード。
この入口では入力fileを1chunkとして扱う。未完成の末尾はEOFでflushせず、結果を出さない。
BOMを除去するがbytesには含める。CRLFはCR除去後の行長を数える。

[行fixture](../fixtures/extension-lines.json) は現行LineReaderの148ケース/2,199ステップ。
Rustテストではpush/next/drainごとの結果とheldBytesを照合し、分割で変わる境界挙動も維持する。
`capture-oracle.mjs`（extension-line-codec work）でhashを確認して再採取できる。

既定featureのextension-host crateは行codec、launchの環境/Node探索、flowの同期rate/outboxを公開する。opt-inのprocess transportは次節を参照。
JSONのメソッド別検証、設定済み拡張の承認/scope/流量/coalesce/再起動を担うhost controllerは未実装。
完成行のqueue全体をこのcodecだけで制限するものではない。基本のqueue制限・process起動/停止は次節のprocess featureで扱う。設定済み拡張の承認/scope/rate/coalesce/restartは上位host controllerの後続実装で扱う。

## Linux の拡張process transport

`crates/extension-host` の `process` featureで、明示したprogram/args/cwd/envの子を起動し、
有界stdin/stdout/stderrと停止/終了を扱える。既存拡張の設定を自動で読んで動かすhost controllerは未実装。
環境フィルタ/Node探索はlaunch module、同期rate/coalesce/outboxはflow moduleで実装済み。承認/scope controller、JSON routing API、rateの受信pump連結、restart、配布は後続。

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

`launch` moduleは環境の組立と実行先探索を行うstdのみのAPIです。`process` featureで`prepare_native` / `prepare_javascript` / `prepare_legacy`がLaunchSpecを返します。承認済み設定から呼び出すための準備で、登録/承認controllerは後続です。

```sh
./scripts/smoke --launch
```

旧実装の17キーを除去し、project PATHの相対/空要素を除きます。現在URLは明示時だけ追加します。API_KEY等の任意の利用者変数は維持するため、全秘密情報の除去やOS sandboxを提供するものではありません。非UTF8のOS値は維持し、グローバル環境を変更しません。

Nodeは明示絶対パスを優先し、不正ならfallbackしません。未指定時はPATH順にファイル/実行bitを確認し、自己symlink/hardlinkを除外します。候補を実行してversionを調べないため、Nodeの真正性・version・依存package対応は未検証です。userの相対PATHは明示cwd基準、projectの全要素が除去されれば旧仕様の固定PATHへ置換します。絶対ディレクトリの信頼性や検査後のファイル置換は承認/導入境界で扱います。

nativeとJSはshellを介さずargvを渡し、legacy登録はraw commandを`/bin/sh -c`へ維持します。既存の登録commandを解析・再生成せず、過去に埋め込まれたNodeパスも書き換えません。Linux/WSL2以外では明示拒否します。Windows/macOS、実環境切替、formal性能予算は後続です。

環境の比較データは`fixtures/extensions/launch-environment.json`（72合成ケース）。`scripts/generate-launch-oracle.mjs REFERENCE_DIR OUTPUT`で旧TS builderを直接実行して採取し、原本hashと唯一のimport置換を記録しています。

## 拡張の流量制御と通知キュー

stdのみの`flow` moduleにTokenBucket（要求枠）/DebtBucket（受信量の借入待機）とOutboxを追加しました。旧rate定数と原典から実行した8系列・1,760操作、送信queue4系列を比較しています。`fixtures/extensions/flow-control.json`に原本/抽出hashと型消去方法を記録しています。時計は呼出側の非負ms、量はu32で、逆行時はrefillしません。

```sh
./scripts/smoke --flow
```

OutboxはUTF8 payload+LFで512行/8MiB。非破棄の応答が入らなければstickyな`StopRequired`を返し、hostは停止する責任があります。droppableは古い順に除去し、破棄数をext.droppedで通知します。marker自体が破棄された場合もcountを回収します。ext.panesの未送信値を同じ位置で置換しますが、旧実装と異なり上限を超える新値は捨て、旧値を維持します。行の余剰String capacityはBox<str>への変換で保持しません。予約payloadの上限であり、allocator/collection overheadを含む実RAM上限ではありません。

`front()`は行を保持します。既存processの`try_send_line`が成功したときだけ`ack_front()`で所有を渡し、Fullなら保持します。Outboxとtransportのstdinは別々に最大8MiBなので、結合時は最大16MiBの予約payloadと作業領域があり得ます。誤って全体8MiBや性能目標達成とは表示しません。

smokeは同じOutboxから実native/Nodeのecho子へ600通知を送り、実送信分と破棄countの保存、NDJSON/EOFを検証します。JSON routing/承認/scope、timerを持つ受信pump、restart/stderrログ整形は後続です。rateを追加しただけでhost全体や全OSが完成したとは扱いません。

## 契約台帳と性能入力

[契約台帳](migration/contracts.md)と[性能条件・採取](migration/performance.md)を参照。`./scripts/smoke --contracts`は台帳の構造/証跡hashと固定perf入力の一致を検査し、source再実行やformal性能合格とは区別する。

## 拡張要求のJSON header

optional `json` featureはprotocolのserde/serde_json RawValueを使い、method/id/paramsの外枠を検証します。既定featureはstdのみです。`test-support`は`json`も含みます。method/id文字列は1–64 UTF16 code units、数値idは有限f64。孤立surrogate、重複propertyの最後の値、-0/Number丸めを原典85ケースと比較しています。

```sh
cargo test -p sodashitsu-extension-host --features json --test requests
./scripts/smoke --requests
```

`RequestDecoder`は連続不正行を20まで数え、停止要求をstickyにします。有効headerを解析した時点で0へ戻し、その後の内部handler障害だけを1加算します。通常の未知methodや業務エラーで加算するAPIではありません。4つの旧実装traceの全stepを比較しています。実Node/native fixtureもinvalid UTF8/4MiB超/不正JSON/reset/停止後の無視を通します。停止実行は上位controllerの責任で、smokeは判定後の子のEOFと回収を確認します。

paramsは元の行を借用したraw JSONです。overflow→null等のJS stringify正規化や重複fieldの除去は行いません。forward/replyへの直結は未実装です。RawJsonの構文検証はtreeを展開せず、32,768階層を検証します。直接APIの入力上限は呼出側の責任です。processでは既存4MiB LineReaderを通し、借用中はpacket/byte予算を保持します。request部品の追加をhost全体のrouting/承認/scope/pump/restart完成とは扱いません。

## 明示policyの受信rateとstderrログ

`process::spawn_limited(spec, ReadLimits::standard(shared.clone()))`は実stdout/stderr readへbyte桶、stdout packetへ行枠を掛けます。`SharedInput::new()`をhost全拡張へ共有すると合計桶を共有します。stdout2MiB/s burst8MiB、合計8MiB/s burst16MiB、stderr256KiB/s burst1MiB、要求50/s burst100、read片は最低1024byte課金。現在片を処理し、次read前に残る待機を取ります。16行または8msでyieldします。制御はOS sandboxではありません。

低level `spawn`は以前通りrate無指定です。将来の承認済みhostは必ずstandard policyと共有totalを選ぶ責任があり、登録/承認controllerは未実装です。`ReadLimits::new`/`SharedInput::with_rate`は明示調整用で、製品設定の自動解決ではありません。待機はcancel/receiver閉鎖を監視し、mutexをawait中に保持しません。byte permitは既存通りpacket保持中も予約します。EOFまでのrate待機が既存の200ms drain期限に収まらない場合はio_drained=falseを確認し、読残しなしと表示しないでください。

std `logs::LogBuffer`はStderrPacketを保持したまま`push(bytes)`し、EOFで`finish()`してからsnapshotを取ります。push上限4096bytes、ログ200行・1行4096 UTF16 units、途中行も表示、古い行はdroppedへ加算。制御文字/DEL/bidiを?へ置換します。元JSは名前MAX_BYTESと異なりUTF16 unitsで切るため、surrogateペアを跨ぐ切断も維持します。snapshotはUTF16 unitsであり、将来のJSON/表示境界で対応が必要です。BOMを保持し、Node StringDecoderと同じ時点で未完バイトを保留/EOF復号します。45原典traceを全step比較しています。Debugには本文を出しません。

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

lockはpid+乱数markとinodeを確かめてreleaseします。既存lockは128bytesまでで、古い候補のmtime/ctime/size/inode/contentと現在pathを再確認し、nonblocking flockを取れた場合だけ除去します。活動中の協調Rust leaseは時間だけで奪いません。旧Nodeはflockを使わないため、新旧writer同時稼働の全競合は保証しません。初回の計画停止と同時writerの整理は後続の切替検証へ引き継ぎます。非協調same-UID/rootやnetwork filesystemに対する完全防御ではありません。

smokeは独立temp内でrelease APIのread/lock/replace、prepare後取消、commit後にresultを遅らせたPendingWrite/cleanupと、release fixture二プロセス各12回のread-modify-writeを確認します。実rename開始権直後にgateを置いた期限競合、crash後lock回収等はunit/integration試験にあります。設定/承認schemaやserverを完成したものではなく、次のextension-config-approval workでstoreへ結線します。

## 拡張設定・承認・無効状態のstore

`extension-host`のoptional `config`はpure schema/digest/保存model、`store`は共通persistを使うLinux向けIOを追加します。Nodeをschema実行やhashに呼び出しません。既定featureは引き続きstdのみです。

```sh
cargo test -p sodashitsu-extension-host --features store
./scripts/smoke --config
```

設定は64KiB/16件、strictなEntry/views/allow/defaultを原典から検証しています。固定Zod4.6.5の文字数制約は**Unicode code points**で、request headerやlogのUTF16 unitsとは異なります。Unicode17の禁止文字表を固定し、診断に本文を入れません。`ValidatedEntry`はschema通過だけの証明で、起動許可ではありません。fileのdecodeはUTF8 fatal/先頭BOM除去、直接JSON parserのBOM拒否とは区別します。

`ConfigStore::new(pool)`へhost共有poolを渡し、user/projectを毎回読みます。userはowner一致とmode022禁止、group/other readableだけならwarningです。projectは.sodaのリンク拒否、同fdの通常file/上限、root/.soda/fileのowner一致・other write禁止、祖先のowner（自分/root）とother write/stickyを確認し、canonical path一致後に読みます。group writeはそれだけで拒否せず`group_writable`へ集約します。元仕様のsame-UID差替競合の限界は維持します。

`resolve_project_root(ctx, workspace_cwd, explicit_folder)`は.git/HEAD、gitdir file、bareのHEAD/objects/refs/configを走査し、gitをexecしません。pane.cwdを渡さないでください。canonical rootのUTF16<=1024/禁止文字を確認します。.git/config各readには64KiB上限を追加し、超過をrootの根拠へ採用しません。原典が無制限に受け入れる巨大.git fileとの差はfixture/testに記録しています。非UTF8のcanonical OS pathも不採用です。取消・Unsupportedは「gitの外」や空設定へ変換せず伝播します。

fingerprintはJS相当のUTF16 JSONからSHA256を取り、v/root/id/command/description/enabled/ソート済allow/onUnresponsive/cwdの固定順です。元実装が除外しているtabView/viewsは追加しません。instance keyはuser:id、またはproject:SHA256(root):idです。

`ApprovalStore`は既存sessionRootを使い、lease取得後に最新記録を読み直して対象だけを変えます。512KiB/256件のstrict保存schema、approved優先のlookup、deny/revoke/revokeApprovedOnlyと最後の記録順を維持します。missing fileは空でproblemなし、corrupt/unreadable/futureは記録なしとproblem。future（数値version>1、1e400も含む）とunreadableは書換えを拒否し、corruptだけ明示操作で再作成できます。変更のないrevokeは保存を省略し、corruptの修復は省略しません。signatureはmtime/ctime/size/dev+ino/mode/uid/typeの変更を観測する内部値です。

承認操作にはhostが決定時のUTC時刻atを渡します。lock待機前にcaptureし、通常は原典同様の固定ISO millisを使います。storeは保存schemaの1–40 code pointsを検証します。256超では比較用stampが全て固定ISOならstableに間引き、原典のUTF16 maxが選んだstampが非ISOなら`LegacyOrderingRequired`でdataを保持します。任意legacy文字列のICU照合順を同等達成したとは扱いません。比較に使われない片側のlegacy atは保持できます。

`StateStore`は128KiB/256の順序付きdisabled keysを読みます。missingは空、その他の不正読込みはFailであり、hostは**全拡張を無効**として扱います。明示変更ではcorrupt（future版を含む）を再作成でき、unreadableは上書きしません。known外のuser等を除去し、unknown projectを維持、超過時だけ古いunknown projectから削ります。sessionの単一writerが前提で、同一storeのcloneはbusyを共有します。別instanceを同じstate pathへ同時に書くことをsession lockの代替にしません。

writeは`WriteOutcome`のFinished/Cancelled/TimedOut/CommitInProgressを確認します。PendingWriteで最終結果を追い、Persistence errorのeffect/cleanup情報を失わず上位へ渡します。生成JSONにも512/128KiB上限を掛けて保存前に拒否します。[共通persist](#共通persistと保存結果)のpool/lease/取消/atomic/OS制約を継承します。

この層は拡張を起動しません。上位hostは起動直前にcanonical root/現在設定/digest/承認/disabledを再読込して一致を確認する責任があります。未確定writeでは新規起動を見送り、取消対象runは隔離/停止します。scope/routing/pump/restart/package導入は後続です。storeの追加だけでhost全体やserverの完成とは表示しません。

原典fixtureはparser157+edge20、path18、Unicode746ranges、stringify41、digest15/key8/lookup9、approval10/state9のread、approval5/state7のmutation、retention3、実file32/root13/git-config10です。実root12ケースは一致し、巨大.gitの1ケースは上記の明示拒否を確認します。release smokeは独立tempでuser/project/root/digest/approve/deny/revoke/disabled/reload/future保持を通し、登録commandを実行しません。

### JSON値と応答の境界

`protocol/json-values` はNodeのJSON.parse後の値を送信する場合の表現を再現します。有限f64はryu-js、非有限値はnull、負のゼロは0、文字列はUTF16の孤立surrogateもescapeします。objectは重複keyの最後の値と最初の位置を保ち、array index keyを先頭へ数値順に置きます。反復索引とwalkerを使い、入力・出力・所有scratch容量・workを制限します。allocatorの管理費まで含むRSS上限ではありません。native handlerでの数値検証は`number_semantic`で行い、Infinityをnullに変える送信処理と分けます。

`extension-host/json-values`のreplyはidなしの要求には応答せず、欠落resultと明示nullを区別します。完成した行だけをOutboxへ渡し、LFはqueue/transportで一度だけ加算します。business errorや生成予算の失敗はbad-lineを増やしません。既定incomingは4MiB、outbound値は8MiB、最終応答はLF込み8MiBです。scratch既定64MiB、work既定512Mi単位。予算超過時のhost判断は後続controllerで扱います。

`./scripts/smoke --json-boundary`は独立tempのNode/native子プロセスに90ケースの要求を出させ、原典の応答bytesとの一致、生成上限超過後の応答、不正行通知とreset、LFと子の終了まで確認します。このfixture dispatcherはサービスrouting/認可を実装していません。原典比較は数値4119・文字列47・container143・deep10・応答90・通知9。Rust追加の深さ500000は資源/stack試験で、原典互換の主張とは分けます。

### 拡張ホストのcontroller（opt-in / Linux）

`controller::Controller`は、設定・canonical root・digest・project承認・disabledの有限read、起動準備後の再確認、同じ権限fence内の同期spawnとUUID登録、停止/再起動、stdout request/replyとstderr logを結びます。snapshotはworkspace/paneのUUID・対応・量を検証し、不正時は全操作権を失効します。新しい正常snapshotだけでは復活せず明示startが必要です。旧run/旧epochの処理・exitは新runへ適用しません。scope付きpanes/action/replyはqueue内でも証明を保持し、transportが行を受け取る直前に再検査します。既に承認したNDJSON行をOSの書込み途中で撤回する保証ではありません。

`Ports`は信頼するRust側のサービスadapterです。非同期処理はawait後にも`Authority`で現在run/pane/allowを確認して副作用を行い、guard内からcontrollerへ再入しません。owned_eventの投稿は専用mailboxに入り、callback内からcloseを再入しません。現時点の`NoServices`は`ext.features`/`ext.panes`だけを広告します。display/task/app/plugin等の実サービスは未接続です。特に長時間task/app処理は現在の2worker/2秒の要求経路へそのまま載せず、後続のサービス移植で非同期完了と制御処理を設計・検証してから広告します。

管理保存はtrusted `Ports::is_screen`でscreenだけを認めます。`set_enabled`/`decide`/`revoke`の返す`Ok(WriteTicket)`は**保存開始の受付**で、保存成功ではありません。adapterは`wait()`の`Finished(Ok(...))`を確認して従来Web APIの成功へ変換します。途中の`Uncertain`、取消/timeoutを成功扱いしません。slotは全体1件、全新規起動を止め、APIの待機をやめても独立trackerがcommit/settlementまで所有します。disable/revokeは受付直後に対象を保守的に隔離し、保存が失敗しても確定再readまで復帰させません。stopはfence内で保存を取消し、その時点のticketを`StopReport.write`へ残します。`StopReport.complete`はcontrolled childrenの回収結果だけで、移行前には未確定writeとworkerも別途完了確認します。`Controller::resources()`は子・IO/要求workerの使用中枠、管理/承認pollのbusy、保存ticketを観測します。これは別々の時点の診断値で、原子的・永続的な静止証明ではありません。並行start/writeを行わないよう呼出側を調整し、保持された枠が残る間は未完了として扱います。開始したOS syscallを強制中断する保証はありません。

明示root再確認が失敗したときは、旧bindingを既存scope維持に残しても、新規起動は見送ります。必要状態を以後の全再読込みへ保持し、再確認成功までcacheだけに戻しません。確定したdisabled破損は、他readの一時失敗より優先して全disabledとします。これらは原典より保守的な追加拒否です。root削除による承認整理も同じ保存slotを使い、admission時の現在folder/root/cwdを再検査、approvedのみを取り消しdeniedは保持します。

監視はworkspace/panes変更を100ms（最長500ms）でまとめ、2秒で所有pane範囲、5秒で承認signature、timeoutの5秒再試行は3回、異常終了は1秒から倍増して5回でfailedへ移します。正常終了は自動再起動しません。停止中は通知待ちで定期起床せず、最後のuser handleを落とすと失効・子停止を要求します。同期spawn/信頼adapterの同期処理はstopのfence取得を遅らせ得ます。3秒は同期失効後のprocess manager待機部分の上限です。

追加上限は実子active+closing32、workspace1024/pane8192/snapshot4MiB、IO worker2/要求worker2、run mailbox32/全体8MiB、終了log32件/全体8MiB、各log200行×4096 UTF16 unitsです。上限やdeadlineに達した処理は拒否/待機/失効し、部分JSONを応答しません。完全なOS sandboxや全RSSの保証ではありません。単一controller/session writerが前提です。

`./scripts/smoke --controller`は独立tempで実Node/nativeを同時起動し、hello/filtered panes/features/error、UUID/runIdと環境、再起動、screen限定の無効化と保存、終了を通します。製品server/Vue/TUIや実サービスrouting、配布package、Linux以外、formal資源比較はこの確認の対象外であり、親移行タスクは未完了です。
