# runtime検証記録（coding中）

## T2: prepared resources / owned activation
root primary server lib206 unique passed/0failed（既存201＋新5）。関連owner8は206に含み重複加算しない。all-targets clippy -D warnings、global fmt成功。raw t2/primary.log/clippy.log。

private PATH/HOME相当の明示fixture executable/隔離StateFilesだけでactual nativePTYを起動。Checked snapshotのliteral argv、program/args/cwdがopaque InitialLaunchから上書きされること、root置換後の同じcwd inode、exec後directory FD非残留、TTY/exit/reap/IOdrainを確認。別のbarrierはactual blocking closureに入ってからcallerを取消し、directory/StateFilesがactual settlementまで保持されることを観測する。prepare単独ではchild無し、spawn permitと取消した資源待ち手、actual spawn失敗の回収も確認。

負対照3はprepareのspawn枠、checked literal argv、directoryのactual spawn lifetime。各raw logとnegative.jsonにnamed FAILED/exit/SHA/byte完全復元を記録。変異中に別edit/build/review無し。current fullserver lib206は全変異終了後のexact sourceから実行し、旧201を理由なく別途再実行していない。

実extension Authority/Hub保存/current activation commit/feature告知/両SDK/UIはまだ未結合。初回の新test compile時に存在しないResult helperを使った箇所を通常のmap/unwrap_orへ修正してから実行し、compile失敗を機能検証件数に含めない。他OS/正式資源改善は未受入。

## T1: actual prepare producer
最新sourceでserver lib221 unique passed/0fail（基準201＋T2の5＋T1の15）。Core task29（lib17＋values12）もpass、両all-targets clippy -D warningsとglobal fmt成功。再実行前のsource記録はprimary-before-arc.log/clippy-before-arc.logへ残し、最新はprimary.log/clippy.log。Core追加1case以外は前のCoreケースを重複加算しない。

actual Controllerが生成したRunContext/Authorityを使い、現在main/追加view/明示project、他run/自分のbindingでもAgentStart無し、project往復・target消失・許可撤回と復元、無関係terminal追加時の維持を確認。Fixtureの/bin/sleepは承認contextを得るだけで、実モデル/credentials/ユーザー設定を使わない。ClientLease/GUI grantを捏造していない。Controller直結fixtureは実NDJSON author/browserの証拠ではない。

重複prepare/別kind競合、lost caller後のowned result、取消とowned jobの実終了後のlate result、run8/global64（実10run）、active2/queue8、TTL/status不在を入力に確認。新TaskID以外のstatus readでrecordを作り直さない。失効/取消で外すPrepared payloadはguard外で破棄する。

負対照7: 実AgentStart、ownership epoch、run8、global64、取消済みresultのcommit、prepare queue8、kind競合。t1/negative.jsonとraw logsはnamed FAILED/actual rebuild/exact source復元/SHAを保存。epoch testは単一runtime threadでB→Aの同期publication間にsweepが走らないようにして、世代検査そのものを壊して落ちることを確認した。cancel testはCore IO active数だけでなくowned jobの終了までawaitしてから結果を確認。負対照は自身のfixtureをcloseしてから失敗を報告する。

実装中の失敗: allow-reload-initial.logは新testが管理permitのBusyを誤って成功前提にしたraw失敗抜粋。実Controller::reloadの一次sourceを確認し、未受理Busyだけを期限4秒内で待って再試行するfixture制御へ修正。startやtaskの自動retryではない。binding-code-before.logは別ownerが誤ったtask_conflictへ分類された実named failure。binding/現在性の拒否はtask_not_foundへ集約し、kindの競合だけをtask_conflictにした。status-budget-before.logは受理したJSON-escaped pathを結果で再読できない実named failure。Core status reply予算を32KiBに分け、params16KiBを維持してroundtripを通した。後二者を修正前失敗による負対照2件とし、T1は合計9論理保護/回帰。compile/fixture修正や別version/再実行を合格数へ加算しない。

T1は実start/Hub保存/PTY activationの公開をまだ提供せず、5methodsのfeature告知はT4まで追加しない。actorが実所有するprepare/status/cancel/kindsの内部dispatchとライフサイクルだけを結線した。actual start/結果不明/save effect/通常Start/UIはT3/T4/03/親の穴として残る。

## T3: typed Hub / 未起動保存 / actual activation（検証中）
同じ32件Hub queueへmetadata-only TaskJobを受理し、Prepared FDはdequeueのcurrent guardを抜けるまでrecordが保持する。未起動paneの保存/publication、実Core再検査、非起動資源待ち後のcurrent activation commit、actual PTY spawnの順である。保存結果effect/cleanupと起動結果を別々に返し、生成済みpaneを失敗/取消で消さない。

9論理保護の負対照はt3/negative.jsonと各raw logに記録。cancel intent、15秒期限、unknown保存分類、cleanup表示、一時Source更新のBusy分類、不確かなspawnのnamespace lease、worker終了後のlost-token observer、commit後取消不可、資源待ち後commit順序。全てactual rebuild/named FAILED/非zero、finallyでsource byte/SHA完全復元。変異中の他edit/build/review無し。unknown namespaceの変異アンカーが既存別testにも一致するため開始前assertで止まり、実装変更はせず、対象branchの一意アンカーへ絞って残りを実行した。

実装中に通常Source publication raceをtask_not_foundへ誤分類しstatus fixtureが失敗した。Source guard競合をtask_busyへ分離し、同期barrierの再現testを追加。その旧分類への変異publication-busy.logがnamed FAILEDを保持する。最初の未記録完全logがあるとは主張しない。fixture-exec-initial.logはtoolの生出力からの失敗抜粋である。ENOEXECはOSがshell fallbackを行えるためregular+xだけで起動失敗とするtest前提を修正し、missing shebang interpreterでactual spawn失敗を検証した。compile失敗/fixture修正/再実行は成功件数へ加算しない。

実Controller Authority/private HOME・PATH/隔離StateFilesとactual Hub/native PTYを使用。Captureから直接Brokerを呼ぶ19 HubケースはNDJSON/SDK/browserの証拠ではない。lost-token testも実metadata destructor/observerの検証であり、架空Hub受理の証明には使わない。実モデル/credentials/稼働server/元repo/固定参照は不変更。他OSと正式性能は未受入。

T3 R1独立点検のshould1は、sweepの一時Busy誤失効。追加testを先に実装して修正前named FAILED（t3/sweep-before.log）を保存後、Busyを延期する最小修正。9変異＋実before-fix1＝T3の負対照は10論理保護。修正前全server243/Core29/clippy/fmtの成功はt3/primary.log/core.log/clippy.logへ保持し、最終source検証で上書きしない。

T3最終source: server lib244 unique passed/0failed/0ignored（基準221＋Hub19＋Source競合1＋lost-token1＋unknown namespace1＋sweep回帰1）。t3/primary-r2.log。Core29は変更無しの前回t3/core.logを再利用し二重加算しない。server all-targets clippy -D warnings（clippy-r2.log）、global fmt pass。T3 taskcheck R1 should1修正／R2 zero。5methodsの公開features・実NDJSONはT4へ残す。

## T4: actual ScreenPorts / NDJSON provider（検証中）
実Native Controllerが起動するprivate Python producerからext.hello/ext.features、全5task methodsをNDJSONで呼び、実Hub保存/actual native PTY（private fake CLI）まで通した。5methods固定、8events、task.prompt/operator/desktop未告知。prepare非起動、既知ID start repeat/cancel、unknown拒否、新prepare取消後start非実行、actual task kinds固定順。no Allowと未bindHubはmethodsを告知せず、unsupportedかつrecords/panes/process無変更。実Authorityと逆にcopied allowを変更しても権限は増減せず、provider.shutdown後は告知しない。

新入口のため恒久smokeに--tasksを追加し25本とした。現段階はCore/runtimeの実NDJSON/Hub/PTYまでのscoped入口で、SDK/browser入口は03でこの入口を拡充する。--serverの実binary HTTP/WS/TLS起動確認も外部committed worktreeで別途実行する。SDK/browserの証拠をPython fixtureに代替させない。

4負対照のraw log/negative.json: actual Authority→with_run、actual boundHubを省略、closedrecords検査を省略、ScreenPorts→Broker実dispatchを省略。actual rebuild/named FAILED/exit nonzero/source byte/SHA完全復元。clippy-initial.logのcollapsible_if指摘はfixture待機loopをlet-chainへ修正、検証件数へ加算しない。

T4最終source: server lib247 unique passed/0failed/0ignored（T3の244＋T4の3testcase、fixture内の複数入力を別件数へ増やさない）。t4/primary.log。server all-targets clippy -D warnings（t4/clippy.log）、global fmt、shell syntax pass。T4 taskcheck0。Core29はcurrent source不変更のt3/core.logを利用し、02のunit uniqueは合計276。繰返しversion/外部release/filteredを加算しない。
