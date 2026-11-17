# テスト結果: actual workspace file runtime

## T1: actual caller / same-publication PJ epoch
Source12（既存7＋新5）、actual AuthService/StateFiles caller3、app回帰52の67 unique passed/0failed/0ignored。raw t1/source.log/caller.log/apps-regression.log。復元後Source12/caller3だけ正常sourceで再buildしpass、server all-targets clippy -D warnings/global fmt成功。再実行/filtered外/compile試行を加算しない。全serverは今255caseだがこのtaskで全255を実行したと主張しない。

PJ変更/解除/往復・削除/同ID document復活でepoch非再利用、同PJの再publication/label/cwd/focus/layout/他PJ変更はtarget不変、同read docとepoch/current guard/一時publication conflictを確認。apps CallerGrantをprivate共通moduleへ移し、型・actual auth/Clients check・same-session意味は維持した。旧module/reexportは残さない。privateactual token issue→loginを使い、bootstrap tokenはsession権限にならないこと、logout/rotate/client stopで既存cloneも拒否、redacted Debugを確認。新caller testはGUI/WS grantの証拠ではない。

5論理guardの一箇所変異（PJ ABA/無関係publication/新documentとmapの同publication/actual session/liveClients）でactual Cargo rebuild/named FAILED/nonzero、finally byte/SHA完全復元をnegative.json/rawへ記録。変異中の他edit/build/review無し。targetの一時getterには未接続のT2消費までcfg_attr(not(test),expect dead_code)があり、T2で削除する。

初回fixtureのpane.labelをStringと誤りcompile E0277になったrawはsource-compile-initial.log/caller-compile-initial.log。Option<String>へ合わせて修正し、compile失敗を機能合格やnegativeへ混ぜない。

## T1時点の未検証の穴
T2 actual scope/readonly owner、T3 known ticket一回保存/actual effect/cleanup/lease・shutdown、T4実認証HTTP/body、T5実binary全結線/外部恒久smokeは未実装。served Vue/keyboard/focus/PTY非漏洩は03/親、他OS/正式性能/残Git・remote/operator/desktopと上位全機能は未完了。

## T2: actual readonly scope / bounded IO ownership
Actual AuthService/StateFiles/Clients/Source/ControllerLinkとprivate PJを使う15 unique passed、0 failed/ignored（t2/lease-positive.log）。初回13caseにglobal128document限界とabandoned observerを追加。実HTTP/Hub/GUI grantの証明ではない。scope同owner/epoch/physical identity再利用・TTL非延長、per-session8/global64 scope・per32/global128 document、explicit PJ無し/不明workspaceのIO前拒否、PJ解除/ABA/物理root差替え/別runtime session拒否、logout後late read ticket非公開、SourceBusy一時扱い、queue8/actual worker2を確認した。

停止testはblocking closure入口のbarrierで止め、observerだけTokio仮想時計で5秒期限切れにし、shutdown待ち取消後のretry/repeatとclosed admission/結果非公開を確認。実syscall5秒測定ではない。abandoned observer testはbaselineからのStateFiles参照+1をactual closureが保持し、caller future abortでも失わず、release後shutdownがjoinする。blocking barrierは実file FDを既に開いた証拠ではない。

8論理保護（別runtime auth/scope owner/document TTL/scope per-owner/document global/document per-owner/late auth/closure namespace lease）の一箇所変異でactual rebuild、各named FAILED/nonzeroを記録（t2/negative.jsonと各raw log）。finally exact bytes/SHA復元。コンパイル失敗/時間超過をnegativeへ数えていない。clippy all-targets -D warnings通過（t2/clippy.log）。復元後正常sourceの再build結果はt2/restored.log、fmtはt2/fmt.log。

初回は既存Source::publish_fixtureを見落とし同名追加してE0592（t2/initial.log）。重複を削除。次のt2/compile-fix.logは12/13pass後、Tokio仮想時計とblocking workerの組合せでshutdown timeoutの自動進行を待ち続け、rootが試験を取消（exit130）。仮想時計の明示advanceへ直したt2/clock-fix.logは13pass。取消試行を合格/negativeへ加算していない。test buildのunfulfilled lint expectationはcfg_attr(not(test))へ限定し、未接続production module全体の暫定dead_code expectationはT4のHTTP/Shared結線で除去する。

T2 taskcheck R1 should1を修正。15caseのlogout testを強化し、blocking test barrier内の実Context.ensure_liveがcancelを観測するまで待ち、release前の失効intentと結果Cancelledを検証する。Clients::RevocationSinkにcoalesced watch<()>を追加（session情報/増殖queue無し）、ownerはactual auth再検査後cancel。通知だけ除去したrevocation-intent-negative.logはnamed FAILED/nonzero、revocation-negative.jsonでexact復元。T2の有効negativeは当初8+修正1=9、unique positive caseは増やしていない。初回8のlate-auth negativeは修正前callback保護への証拠、新しい通知と冗長となった現testへ同じ有効性を主張しない。復元後はrevocation-restored.log、shared Clientsの回帰lifecycle-regression.log、clippy/fmtはrevocation-clippy.log/revocation-fmt.log。

## T3: known ticket一回保存 / actual commit settlement
files provider全33 unique passed（T2既存15+T3新18）、0 failed/ignored。raw t3/all-positive.log。all-targets clippy -D warningsはt3/all-clippy.log。実private FS/AuthService/Source/StateFiles fixtureにより、bytes/UTF8/CRLF/mode/hash、known ID duplicateの別text非作用、unknown/別owner/期限切れID非作成、busy時idle非消費、metadata/hash競合拒否を確認。queue/pendingは共通8permit、active2/write1、二つ目write待ち中もreadonly実行可能。

Core final file検査後のcurrent predicateの直前/直後をtest barrierで止め、PJ ABA/actual logout/短いprecommit deadlineはeffect noneで拒否し、committed後のPJ喪失/stop/期限はactual IOを最後までjoinしてsavedへsettleする。設定上の10秒を短いprivate deadlineで同じpathへ注入した検証であり実10秒測定ではない。queued deadline/stop、preparing stop、cancelled shutdown observer後のretry、nonterminal TTL保持、失効後known statusを確認。実temp内foreign entryによりcleanup失敗を発生させ、replaced/failed/cleanup=trueとforeign非削除を確認。実rename OS errorのuncertain effectはunknown、worker panicもunknown/no replay。owner async task abortでも実committed closureを手放さず、cleanupが実effectをunknown receiptへ残す。actor異常の結果検査はprivate recordを読み、Fault後のHTTP認可成功を主張しない。

10論理保護の一時変異→actual Cargo rebuild/named FAILED/nonzeroをt3/negative.json/各rawに記録。no-replayは同じidle判定の受付前/guard内再検査2箇所を一つの論理保護として変異。他はqueue admission/write lane/PJ epoch/precommit期限/replaced effect/cleanup truth/uncertain effect/PendingWrite/非terminal TTL。全てfinally exact byte/SHA復元、変異中他edit/build/review無し。追加予定のqueued-stop mutationはanchorが2箇所ありassertで編集前停止したため実行していない・加算しない（valid10）。復元後sourceの再buildはt3/restored.log、fmtはt3/fmt.log。

compile初回はglobからのcore alias曖昧E0659とInput::Saveのmatch未網羅E0004（t3/initial.log）。新write testsでも同じaliasのE0659（t3/writes-initial.log）を明示super::coreへ修正。compile失敗を合格/negativeへ混ぜない。HTTP/body/実binary/served Vueは後続T4/T5/03で未結合。

T3 taskcheck R1 should2を修正。新3caseで全files36 unique（既存15+新21）、ordered-cancellation.logは36pass。pending失効はactual ownerが別workspaceの有効scope IOを完了した後、まだblocked commitをreleaseする前のCancelled/queue全枠解放を直接assertし、時間超過だけを判定根拠にしない。logout後のold owner結果はprivate recordで確認し認可成功を捏造しない。nonwritable ticketはUnsupported/Idleのまま拒否する。pending sweep guardを除去してPJ/logout双方の新testがnamed FAILED、writable guard除去もnamed FAILED、taskcheck-negative.jsonでexact復元。2論理保護/3namedcaseで加算はlogical2、T3合計logical12（同じpending guardを二重計上しない）。修正後再build・clippy/fmtはtaskcheck-restored*.log。

## T4: actual authenticated HTTP / startup + shutdown
実TCPの7unique integration（workspace_files.rs）と実Server shutdown1の8新caseがpass（t4/tls-fixed.log/preflight-positive.log/shutdown.log）、Core/provider既存36の回帰もpass（provider-regression.log、重複加算無し）。scope/list/read/search/save/statusをactual Source/Auth/FSへ接続し、preseedは完全に現行native SessionDocumentのprivate fixture。旧Node import/変換/初回引継ぎではない。実session cookie/bootstrap login、別owner ID拒否/logout、通常native restartでvolatile ticketから再作成無し、actual FS/text/hash/mode/競合を確認。GUI/WS capabilityは不要なsession APIとして提供。

strict map/unknown field/duplicate key/string enum/path/UTF8 text limits、401/404/409/429固定file codeと共通Host/Origin/413保護、no-store/retry-after、unauthenticated 16KiB超本文は401先行、body無しの大Content-Length peerも収集を待たず401。最大decoded512KiBのcontrol textがescaped JSONで2MiBを超える実request/responseを通し、overdecodedは400、small/save各wire超過は413。TLSは専用private CAで署名したserver証明書を実検証しHTTPSで保存、hostname/Host/Origin/method/current sessionを維持。

実Server shutdown testは実HTTP Save応答後・current predicate通過後のactual blocking commitをbarrierで止め、transport停止が先にcompleteしないこと/namespaceを他Serverが取れないことを確認。解除後actual bytes置換とcomplete reportを確認。test-only pause hookは実Core Contextのcommit境界で、private Source mutationではない。Sharedに非optional file serviceを接続、constructor失敗途中もManagerGuardがstopを所有する。

5論理保護（auth before body/fixed error regeneration/large extractor/small request policy/transport actual join）を各一箇所変異してactual Cargo rebuild/named FAILED/nonzero、finally exact bytes/SHAをt4/negative.json/各rawへ保存。unauth negativeは全16KiB超bodyの401対413直接assert、shutdown negativeも実際に早くcompleteしたことをassertし、process timeoutを失敗扱いにしない。復元後再buildはrestored-http.log/restored-shutdown.log、clippy/fmtはrestored-clippy.log/restored-fmt.log。

初回HTTPS fixtureの自己署名CA証明書をserver end-entityへ使いCaUsedAsEndEntityで失敗したrawはhttp-tls.log（6pass/1fail）。TLS検証を弱めず、専用CA+CA:FALSE/serverAuth/SAN証明書へ修正し7pass（tls-fixed.log）。初回5case http-initial.logは5passだが別uniqueには加算しない。実binaryの恒久files smoke/外部committed targetと広い関連回帰はT5、served Vueは03/親で未結合。

## T5: 実binary / 関連回帰 / 恒久入口
実binaryの新規private HOME/PATH/cwd/state/PJ/portだけで、実WS connectionを作りApps current revisionによるPJ設定→list/search/read/save/status→別text再送非作用/競合→PJ喪失/ABA→通常native restartでold ticket非再作成と通常PJ保持→joined SIGTERMまで成功（process-fixed.log/process-private-cwd.log、同一scenarioの再実行は加算しない）。実model/実credentials/稼働serverを使っていない。Node source/旧設定のimport/コンバート処理は本体にもscriptにも無し。

server lib全292pass（server-lib.log）、関連integration6fileの37pass（server-integration-fixed.log: panes6/runtime7/terminal_stream9/tls4/topology4/files7）。同じT1〜T4/scoped caseは二重加算せず、Rust329 unique＋process1 scenario。全consumer workspace all-targets compile、server all-targets clippy -D warnings、global fmtとsmoke shell/Python syntax pass。全workspaceの無関係suiteを同じ理由で重ねて実行していない。新しい恒久--filesはCore/public DTO/actual provider/HTTP/TLS/Server IO停止と実binaryを結ぶ。設定は26入口。

関連回帰の初回server-integration.logはpanesの過剰入力fixtureが現行constructorのMAX_PANESで先に拒否され5pass/1fail、その時点でCargoが後続testbinaryへ進まなかった。D7のtest-only修正で不正wireを作り直した後、全37caseが成功。productの上限/互換処理を変更していない。最初のbinary smokeはApps effectをreplacedと誤認して失敗しprocess-initial.logを保存、現行appliedに合わせて修正。失敗/compile/filtered/rerunをuniqueやnegativeへ混ぜない。

外部committed独立targetの正式smokeと子全体fresh finalは後続test/reviewで実施する。Vue/keyboard/focus/PTY非漏洩の親全結合は03/親、他OS/正式性能/残機能は未完了。

## 受け入れ基準の子scope判定
| AC | 02-runtimeの確認 | 親/03へ残すもの |
|---|---|---|
| AC1 | actual session/explicit PJ/同publication epoch/ABA/root identity/別owner/旧ticket作用拒否 | served UIでの操作 |
| AC2 | Core accepted証拠に加えactual API path/link/size/UTF8 DTO拒否、同じpinned producerへ直接接続 | UI表示の説明 |
| AC3 | queue8/active2/write1/期限/上限、write待ち中readonly継続、PTY関連回帰 | 巨大tree/遅いIOとserved UI/PTY操作の親全結合 |
| AC4 | 実version競合/rename/effect/cleanup/unknown/known ID再送非作用 | draft保持・保存結果のUI |
| AC5 | actual logout/PJ喪失/stop/observer取消/owner abort/namespace lease/通常restart | UIの取消・focus/PTY非漏洩 |
| AC7 | taskchecks/cross、31 logical negative/exact復元、related regression/独立targetsmoke | 02 fresh final後に子review、03完了後の親統合review |
| AC6 / AC-I1〜5 | この子の割当外。UI受入をAPI合格で代用しない | 全て03/親で受け入れる |

親requirementsの12AC checkboxは全結合まで未チェックを維持する。

## 起動確認（committed外部target）

committed d365d0cを所有外部worktree `/tmp/soda-native-live-external-omw5fkrr/worktree` の独立targetでrelease実行。Cargo以外のHOMEは新規private、CARGO_HOME/RUSTUP_HOMEは既存toolcacheを明示。--files/production --serverの2入口GO。恒久設定26入口のexact bytes/SHA（021d8c2d8686c265f36304dd1b24c0d4983446dd94450d97492b378cd8b93edb）をfinally復元、外部tracked clean、詳細external-env.json。新入口と既存global起動をscopedに検証し、不変更の他24入口を理由なく二重に実行しない。

```text
$ ./scripts/aidev smoke
smoke: 20261117-native-workspace-files/02-runtime
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-workspace-files に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --files

running 16 tests
................
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s


running 16 tests
................
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s


running 36 tests
....................................
test result: ok. 36 passed; 0 failed; 0 ignored; 0 measured; 256 filtered out; finished in 0.11s


running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 291 filtered out; finished in 0.04s


running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s

native files process smoke passed: actual WS project setup, session, list/search/read/save/status, once-only receipt, conflict, project loss/ABA, normal restart, no replay and joined shutdown
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --server
native process smoke: serve/ready, CLI+HTTP+WebSocket login/session/state/logout/revocation, no-proxy, private current state, normal restart, offline rotation, duplicate ownership, SIGTERM, crash/restart, invalid nonoverwrite and LAN rejection: pass
native TLS process smoke passed: HTTPS/WSS, trust/hostname, Secure, CLI, revocation, bounded files, restart, stop, non-overwrite, authenticated native workspace/PTY lifecycle
smoke: pass (exit 0, 2 本)
```

## 最終の件数と未検証の穴

このtest工程では失敗0。coding中の失敗/修正前negativeのrawは各task logへ保持した。rootのRust329（lib292+integration37）に外部Core34（01-coreでも既に受入済み）を加え、子内の重複除外Rust363 unique passed/0failed/0ignored。外部で再実行したprovider36/http1/API7は329内なので加算しない。親familyでは01-coreの34と再び足さない。実binary files lifecycle1＋production plain/TLS2の計3process scenarioは別単位として全pass、Rust case数へ混ぜない。重要negativeはlogical31（T1 5/T2 9/T3 12/T4 5）、guard共通の複数caseは一つとして数えた。

02のbackend/current APIは単独受入可能。served Vue/keyboard/dirty/focus/PTY非漏洩とUI-API-FS全結合は03/親へ未受入のまま引継ぐ。Git/新規作成・名前変更・削除/remote/operator/task.prompt/desktop/CLI-TUI/残Vue/他OS/正式資源比較は上位scopeへ残す。ACL/xattrs/full durability/外部writerとの完全CASの限界も利用文書へ記載。
