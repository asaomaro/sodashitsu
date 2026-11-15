# 決定記録

## D1: full/autonomousでbackend境界から進める
- 背景: 利用者はaidevで全残taskを確認不要の間自律継続し、各task local commit/最後だけpushするよう明示。直前のcontrolsは27ece2cでdeliver済み。
- 決定: 親T7の設定編集を、保存/controller/HTTP→Vue編集フォームのleafへ分割し、今回は前者をfullで扱う。ユーザー判断を要する事案は現時点でない。
- 理由・代替案: actual保存・承認・失効の重要境界をUIと同時に大きくしない。既存current APIを保持しながら有界なproducerを先に完成させる。
- 影響: 事実/IO/所有/認証/既存UIへの影響はresearchで確認し、20filesを超えそうならcoding前にさらに分割する。実装はroot、独立contextは点検のみ。旧形式互換や本体converterは作らない。

## D2: 保存coreとcontroller/HTTPの2subtaskに分割する
- 背景: research F4–F14で、pinned child初期化/安定read/commit直前の条件、current編集plan/store、target確定/write所有、HTTP request上限/結果journalを同時に扱うと26–32files程度を見込む。直前leafの規模超過を繰り返さない。
- 決定: 親design/architectureで契約を固定し、tasks時点で01-store（persist/current model/store）、02-api（controller/Host/HTTP/実peer）のsubtaskへ分ける。Vue editorは別leafのまま。各子はtasks→coding→test→reviewでlocal task commit、親で結合test/fresh final/deliverを行う。
- 理由・代替案: 保存のproducerとAPIのconsumerは高結合だが点検/試験の境界が明確。実装を別agentへ委譲せずrootが直列で行い、独立contextは点検に限定する。
- 影響: parent/childの実装完了と全体受入を区別し、子単体で未検証の結合は親testに明記。no-compat/no-pushの利用者方針は継続する。

## D3: 受理後・ticket前の拒否もHostが確定する
- 背景: architecture doccheck R1 should1。予約したjournalからcore ticketへ移る前の既知拒否の所有が構造文書で明示されていなかった。
- 決定: grant/target/単一write等の既知拒否はHostが同recordをrejected/effect noneへ確定し、Starting異常はunknown、queued停止はclosedとして既存の保持/guard規則を使う。
- 影響: architectureへ最小追記。既存のcontrols所有方式と同じであり、新observerや取消による仕事の破棄は追加しない。

## D4: 親T3は統合test/review/deliverで消化する
- 背景: subtask分割した親はcodingを持たず、子review後に統合testへ戻る。
- 決定: 親T1/T2は各子review完了でrootがチェックし、親T3は親test/review/deliver工程で消化する。子の終了smokeはscope限定・config厳密復元とし、全18本/既存Vue40は親で一度実行する。
- 影響: 子のscopeを拡張せず、各test-resultの未結合を親で閉じる。子01の新保存は恒久--config、子02のHTTPは--extensionsへ結線し新表面の確認漏れを防ぐ。

## D5: Editの大きいEntry payloadをBoxで所有する
- 背景: T1の公開Rust値の具体化。RemoveにもEntry variantの最大固定サイズを負わせる必要はない。
- 決定: Add/ReplaceはBox<Entry>を所有し、add/replace constructorは検証済みEntryをそのまま受ける。public kind/id/entry getterを持ち、Debugはkindだけ。ID/scopeはplanで再検査する。
- 影響: parent designの表現を具体化。機能/scope/JSON wireは不変更。future consumerはconstructorを使い、private Entryの検証を迂回しない。

## D6: child作成のFDを保持してno-replaceで公開する
- 背景: 子01 T2 taskcheck R1 must1。公開nameをmkdir後にopenするとその間の差替えを作成者と誤認した。
- 決定: 非公開nonce名でprivate dirを作りFD/identityを保持、no-replaceで公開し、公開名を開き直して作成者扱いしない。既存/競合creatorはcreated=false。private stagingはexact cleanupし、失敗を落とさない。Linux GNU以外の新規公開はUnsupportedとして無条件renameへfallbackしない。
- 理由・代替案: 作成成功と返すidentityを結び、公開後の差替えと競合empty dirを守る。read stable/既存openは維持する。
- 影響: 実FSの差替え/競合2回帰、修正2点だけを外す負対照2件失敗・source SHA厳密復元・再build正対照成功。初回型推論compile失敗は原ログへ保存。T2で必要になったpublication/原始helperの再探索1件を記録。T3にはContextの単調effect更新を踏まえたEEXIST分類を引き継ぐ。

## D7: no-replaceの確実な衝突だけeffect noneへ精緻化する
- 背景: research F16。Context.set_effectはfetch_maxで、rename前のUnknownを通常setterでNoneへ戻せない。
- 決定: commitでのUnknown記録が元々Noneからだったことを保持し、CreateOnlyのOS EEXIST確定時だけ専用private経路でNoneへ精緻化する。以前のUnknownやReplacedは保持する。新条件失敗Kindはfixed ConditionChanged。
- 影響: T3の対象にContextを明記。一般の単調set_effectや旧commitの保守的失敗分類を弱めず、新しい公開checkはIO workerのcommit所有内で実行する。

## D8: sourceの診断とcommit失敗の効果情報を分ける
- 背景: T4のConfigEditStoreと現在journal consumerを具体化。O_DIRECTORY|O_NOFOLLOWはリンクにENOTDIRを返す場合があり、単なる読込不能と分類していた試験が失敗した。
- 決定: ENOTDIRもunsafeに分類する。commit前のsource相違はdomain ConfigurationChanged、所有commit内の最終条件不一致はPersistence(ConditionChanged)で保持し、journalはconfiguration_changedを返しながらeffect/cleanupを保つ。inspectで新規dir/lockを作らない。
- 影響: 実file11形態とfix-only負対照で分類修正を確認。private final-check gateでprepare後manual変更とcommit-in-progressを実IO検証。ancestorは既存readと同じowner/world-write/sticky条件で、実際に編集するroot/child/fileはmode022を拒否。parentのlen/mtime/ctimeはown lock/tempで変わるためversionから除く。

## D9: current読取は認証Host、変更は実screen能力を入口で確認する
- 背景: 02-api T1/T2のproducer→consumerを具体化。readは親HTTP契約で通常Cookie認証の明示読取、editだけ実connection headerが必須。
- 決定: Controllerのtrusted readは捕捉bindingをIO後にも再確認し、publish/reloadしない。editはscreenとoperation permit、same-fence target再検査から既存write trackerへ渡す。Replace/Removeは受理後の現在desiredを対象predicateでisolateし、同値のdesiredは止めない。Addはisolateしない。
- 影響: 実file/実processで別rootと無関係runの保持、new digest未承認、失敗したfile保存でも対象runが再起動し得ること、受理後workspace移動でも元rootへ保存することを確認。Coreの登録screen adapter fixtureはHTTP認証の証明とせず、実WS/同sessionは後段で結合検証する。初回compileの引数置換漏れと不要multi-thread test指定を修正し、生出力を残した。

## D10: full Entryはqueueだけに所有し、journalは有界metadataにする
- 背景: 02-api T3で現在のControl journalへ登録保存を接続。旧応答を変えず、Entryや認証grantを32件保持する必要はない。
- 決定: IntentはControl(Change)とRegistration(kind/target/id)に分け、後者のmay_stop_runはReplace/Removeでtrueとする。keyはserver生成、digestにはsource versionを置く。domain別getは同sessionでも別domainを404にし、容量/期限/未知状態/実ticketは共有する。editのshape/ID/scopeは現在modelのempty Document planで検証し、Replace/RemoveのEntryMissingだけは正常なpreflightとして扱う。実sourceの存在はstoreが判断する。
- 影響: Actor readはpublishを除外し、writeは実same-session grantをdequeue/effect ownerで再検査する。read中のsource変更は409、root未解決やIO未確定はunavailableとし、invalid/unreadable/unsafeの固定診断と区別する。既存controlsのfieldを足さず、NDJSON管理権限を追加しない。
- 検証上の判断: 現在のUUID生成関数とlease dropへ試験を合わせ、readの一時Busyを再確認した。projectがcwdだけのdomainではrootを推測せずgitの現在metadataを必要とするため、fixtureに隔離.git/HEADを置いた。このdefault root検出/lease APIの再確認をunplanned lookup1件として記録する。HTTPと実WSネットワーク結合はT4へ。

## D11: 大入力の例外を明示POST editだけに限定する
- 背景: T4の認証HTTPを公開する。EntryをValueとしてtyped wrapperに渡す前にraw lexical検査が必要で、現在の既定8KiBだけでは有効なEntryを扱えない。
- 決定: Host/Origin/queryの共通検査後、明示POST editだけ通常認証と現在の実same-session connectionを本文受信前に検査し128KiBとする。受信後・dequeue/effect ownerでも再検査する。read/operationと旧control等は8KiB/5秒/handler10秒を維持。raw JSONはnative parser経由でnested duplicate/depth/node等を拒否し、current Entry型へ渡す。read応答だけ128KiB、record16KiB。
- 影響: サーバに既存protocol(json)の直接依存を宣言した（新しい外部packageは追加しない）。旧controlsの実WS helperをbody不変で共通化し、既存13件+新7件が通過。header-only未送信大bodyで早期拒否、64KiB canonical文書のenvelope>64KiB、実Rust/Nodeの保存とrestart、2rootの承認/新digest/削除を確認。workspace作成応答の現在shapeをhub一次codeで再確認しfixtureを直した探索を1件記録する。UI editorは引き続き後続leaf。

## D12: workspace UUIDをHTTPで正規化せず、現在の完全表記で検証する
- 背景: T5の結合点検で、serverのTargetを標準Uuidへ先にdeserializeすると短縮形/URN/大文字が正規化され、T1のcanonical selector境界より広い表記を通していた。実HTTPで400を期待する新試験が404になり検出した。
- 決定: deserialize時に元文字列が小文字の完全なnonnil UUIDと一致することを確認する。Rust内部のUuid値/selector/既存record shapeは変えない。T5を重要taskcheckへ追加し、producer01-storeや公開scopeを変更しない。
- 影響: 実HTTPの短縮形/URN/大文字回帰、field guard1点だけを戻す負対照で404/400不一致→source bytes/SHA厳密復元→再build正対照成功。公開APIの既存UUID規則へ揃え、別表記の互換処理を作らない。保留IOの応答未読/実WS閉鎖後の完了、期限/foreign lock保持、stop/lease再利用/no replayの実試験3件もT5へ追加した。

## D13: 子APIの単独検証と親全体の受入を区別する
- 背景: 02-api T5/cross通過。docs/extensions-runtime.mdという予定アンカーは存在せず、現在のdocs/server-runtime.md・extensions-host.md・extensions-registration.mdへ合わせた。
- 決定: 子の終了smokeはcommitted外部独立targetの--extensionsだけ。全18smoke/既存Vue40/親8ACは親統合で一度実行し、子scopeだけでT7全体を完了にしない。test-resultにはOS/正式性能とread不可実OS条件、非中断syscallの結合確認範囲を明記する。
- 影響: ドキュメントアンカーの再探索1件を記録し、02-apiのunplanned lookupsは合計3件（T3実registry/root検出1、T4workspace作成応答1、T5文書1）。本文/結果保持の有界性は予算であり実PSS上限と扱わない。

## D14: clientの登録消失と実TCP資源の返却を区別して待つ
- 背景: 正式test R1の外部release smokeがShutdownIncompleteで失敗。失敗をtest-resultに生記録してcodingへ差し戻した。排他診断でclient registryがdrainedでもTCP枠63/64が残っていたことを確認。診断sourceはbytes/SHA復元し外部worktree clean。
- 決定: transport cleanupはTCP/TLS全permit返却をacquire_manyで待つ。pane/extension/authのcleanup結果を収集した後、そのerror伝播前にも資源待ちを行い、Shared/state leaseを実解放まで保持する。既存10秒manager deadlineと独立cleanupの所有は維持する。
- 影響: 実TCP SocketIoとhandshake permitを保持する回帰を追加。旧瞬間counterチェックだけへ戻す実build負対照は指定assert失敗、source bytes/SHA厳密復元、再build正対照成功。共通transport変更でserver全120件/clippy/fmtを確認。T5/crossの修正R2指摘0。根本原因と修正は同じowner/終了scopeに含め、回数上限はresetしない。
- 探索: transport/WS/client guardの実Drop順と終了経路の一次codeを追加確認したためunplanned lookupを1件加算し、02-api合計4件とする。

## D15: 親の統合検証で実EACCESと全入口を閉じる
- 背景: 01-store/02-apiの単独reviewは完了したが、子のread不可実OS条件と既存Vue/全入口の結合確認が残る。現在の実行ユーザーはuid1000。
- 決定: product変更を加えず、隔離stateのcurrent文書をmode000にして認証HTTP readのunreadable診断・mode/bytes非修復・mode復元後readyを検証する。committed外部独立targetの全18smokeで既存Vue40を一度確認し、親のfresh reviewは子境界/申し送り/8ACと結線を点検する。
- 理由・代替案: root権限の見かけ上のpermission試験やmockでEACCESを代弁しない。子で通った全suiteを意味なく再実行せず、追加の結合確認へ絞る。
- 影響: unreadable-probe.pyは工程専用の実OS受入scriptで、一般CIのroot環境には流用しない。正式性能/他OS/未実装Vue editorなどはnative親に残す。途中push/PRなし、local deliver後は次leafへ進む。
