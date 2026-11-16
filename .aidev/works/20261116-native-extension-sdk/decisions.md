# 自律判断

## D1: T7の次sliceを作者向けSDKへ限定する
- 背景: 利用者の全task自律継続・aidev/local task commit・最後の履歴維持push方針。登録editorは870b042でlocal deliver、current hostに実Rust/Node fixtureはあるが公開SDK/作者例は未整備。
- 決定: full/autonomousのnative-extension-sdkを起こし、Rust/Nodeの現在transport/相関/所有と実例を整える。package配布や業務providerを同時に増やさない。protocol/状態/公開APIを変えるためlightではなくfull。
- 理由・代替案: packageや後続serviceを作る時に手書きfixtureを複製せず、現在契約に沿う小さいSDKを使えるようにする。新JS runtimeや旧wire adapterは不要。
- 影響: 基点870b042、dependsOn native-extension-editor。rootが一次source/実装、独立contextはdoc/task/cross/fresh review。途中push/PRなし、local deliver後もnative親残taskへ進む。

## D2: research時点でRust SDKとNode SDKを別workへ分ける
- 背景: Req R1は両言語を想定して独立点検0件だった。一次code/現行Tokioの調査で、上限の異なるhost出力、取消不能stdin、caller取消後のID/部分write/期限/eventの所有、Nodeの数値/codecも独立実装が必要と判明。両言語では約28–34product filesを見込む。
- 決定: 数十filesへ増やさず、独立で検証/deliver可能な言語境界で別workとする（高結合のsubtask分割は使わない）。本workはRust SDK・現在wire境界・実Rust例。Node SDKは後続native-node-extension-sdkで整え、native親T7の未完了から消さない。requirements承認をCLIで取り消し、R2内部点検を経て再承認する。
- 理由・代替案: 公開API/IO/相関の重要な差分を一つの大きいreviewへ詰めない。初回移行/旧format adapterではなく、現在wireの二つの通常clientを順に提供する。新JS engineは導入しない。
- 影響: 既存Node runtimeは維持し、Rust workの回帰で実Nodeも継続確認する。Node APIの予備調査はresearchの後続向け材料へ残す。Rust→Node→package/servicesの順で、各local deliver後も停止しない。

## D3: 要件scope改訂のstart記録順を訂正する
- 背景: D2でrequirementsをunapproveした後、改訂とR2 doccheck startを先に行い、工程再開のevent requirements startが遅れた。
- 決定: 気付いた時点でCLIへstartを記録し、過去の時刻に戻さない。scope改訂の作業時間はこの再開時刻から正しく算出できないため無効として扱う。
- 理由・代替案: メトリクスを辻褄合わせで手修正しない。
- 影響: 文書点検のR1/R2上限・指摘数は維持、要件の改訂内容/独立再点検/承認を通常通り続ける。

## D4: sharedJSONの最大許可と通常defaultを分離する
- 背景: research F5/F6。host出力は8MiB−1までだが、shared parserの明示入力上限は4MiB。現在の入力側defaultを増やさず逆方向のconsumerが必要。
- 決定: protocol::jsonへDEFAULT_INPUT_BYTES=4MiBを明示し、最大のMAX_INPUT_BYTESを8MiBへ対応。Limits::default.input_bytesは4MiBのまま。SDKだけ明示8MiB−1を使う。host inbound/HTTP/config等は従来のdefault/より小さい明示上限を維持。
- 理由・代替案: SDKへ別JSON parserを複製せず、同じnative重複/Unicode/finite/depth/node検証を使う。既存の最大定数にdefaultの意味まで持たせ続けない。旧formatやaliasの救済ではない。
- 影響: default4MiB exact/overと明示>4〜8MiBのproducer→SDK境界を実試験、全consumerの静的整合を確認する。hostのlineBytes広告は4MiBのまま。

## D5: 固定ownerと相関/部分write/後着replyを保持する
- 背景: caller取消やtimeoutがwriteと同時に起こり得る。readとwriteを同じawaitで塞ぐと逆方向replyや期限が進まない。
- 決定: coordinator/read/writeの固定3task。8pending、送信8MiB、受信/未消費reply8MiB、event32件/8MiB。queued→writingのatomic gateで取消前なら未送信、writing後は不明。期限後のsent ID/slotをlate replyまたはsession終了まで保持し、再利用・再送しない。read-only ext.panes状態通知はqueue内の古い同種を置換し、他required eventが溢れたら明示faultで閉じる。
- 理由・代替案: 1callごとの独立reader/threadやtimeout後のID解放は混線/無制限蓄積を生む。request slotは未消費responseをoneshotへ渡す場合もenvelopeへ移し、callerの受取/dropまで保持する。idle周期pollは不要。
- 影響: partial write/取消/期限/遅いreply/queue逆圧/EOF/shutdownを実AsyncRead/Writeで確認。SDK上限は論理encoded bytesでありheap/PSS保証ではない。

## D6: Rust stdioは取消可能なLinux pipeとして扱う
- 背景: research F8/F10とTokio stdinの取消不能なblocking read。
- 決定: SDKのgeneric所有AsyncRead/Writeに加え、GNU Linux stdio helperをsafe OwnedFd clone+nix nonblocking+AsyncFdで実装する。process内でstdio SDKは単独owner。ctor失敗/cleanupでflagsを戻し、SDKのowned clone/reader/writer/timer実終了を待つ。process globalな元stdin/stdout自体の寿命と、SDKが所有するcloneを区別する。
- 理由・代替案: runtime停止を偽るblocking stdin adapterを作らない。unsafeなraw FD ownership移譲を避ける。非Linux helperは明示unsupportedとし、他OS実装/実機受入をnative親T11へ残す。
- 影響: actual pipe/nonblocking/backpressure/flags/FD/停止を検証する。明示closeはSDK transport終了の結果でありserver仕事の取消成功ではない。

## D7: SDKの取消観測・event終了・slot ownerを確定する
- 背景: design独立点検R1 should3をreportしてから修正。Future dropに返す公開取消エラーの不整合、next_event終了型、writerとPendingのslot解放が曖昧だった。
- 決定: 公開CancelledBeforeSendを削除し、dropは内部Queued取消。next_eventはResult<Option<Event>>で、queue排出後に正常Noneまたはfault1回→Noneとする。slotはCommand→Pending→必要ならresponse envelopeで一貫所有、writer jobはbytes/byte permit/gate/IDだけを持つ。CAS取消勝者のcoordinatorがslotを解放し、writerはbyteだけを回収する。
- 理由・代替案: 明示取消APIを不必要に足さず、呼出し側が受け取れる結果と内部Dropを分離する。単一ownerで二重解放/漏れを避ける。
- 影響: public API/イベント待機解除/partial-writeとQueued取消/未poll結果をunit/実pipeで検証する。R2は修正と前指摘だけを再点検する。

## D8: transport終了と保持dataの所有を区別する
- 背景: design R2 should1をreport。EOF後のevent排出とClosed前回収の記述が衝突していた。design点検は2round上限に到達。
- 決定: Closed reportはread/write実join/IO内部channel解放後のtransport終了。event queueはSessionへ残しnext_eventで排出、Session drop/消費closeだけが破棄。未poll responseはcaller Futureのenvelopeがslot/byte permitをpoll/dropまで保持する。新規callは閉じているため、所有外dataが残っても新callへbudgetを流用しない。
- 理由・代替案: IO終了を全heap/data消滅と混同しない。有限なdataを消してしまうとEvent APIの契約を壊す。
- 影響: 修正はしたがdesign第3点検を偽造せず、未再点検を記録してarchitecture/最終reviewでこの境界を確認する。上限/resetなしで通常次工程へ進む。

## D9: 構造設計で未送信判定とdata/IO ownerを一本化する
- 背景: design D5/D7/D8を実装単位へ落とす。gateのloadだけで未送信と判断すると、その直後にwriterが開始するraceが残る。
- 決定: known-before-sendの判定はQueued→CancelledのCASに勝った時だけ。caller Future dropはCAS+Notify、slotの解放は常にCommand/Pending owner。writerはslotを持たずbyte/部分writeだけを所有する。runtime/codec/stdioを分け、eventとcaller responseをIO cleanupから分離する。
- 理由・代替案: 独立writer/read/deadlineと一意のpermit ownerを保ち、同期snapshotや一律取消成功を使わない。panic cleanupは固定ownerから独立drainへhandleを移して実join後だけClosed。
- 影響: architecture点検でdesign R2後のdata/IO境界も構造として確認する。designの第3roundを作る趣旨ではなく、新規構造設計の通常点検。型とmoduleの順序をtasksへ渡す。

## D10: 構造のCAS取消成立とslot回収を仕様の表現へ合わせる
- 背景: architectureではcaller dropがgateをCASしcoordinatorがslotを回収すると具体化。designの「coordinatorがCASに勝った場合だけ」という表現はcallerのCAS成立も観測することを明記していなかった。
- 決定: designを「CASが成立した状態（caller dropのCASを含む）」へ最小訂正。slot ownerはCommand/Pendingで変えず、public取消APIは追加しない。構造点検R1は0件。
- 理由・代替案: gateのCAS実行者とpermitのownerを混同しない。上流scope/ACを変えず具体化へ整合させる。
- 影響: design点検の上限はresetせず、最終reviewで仕様・構造・実装の同じ状態遷移を照合する。

## D11: Tokio登録のunsafe境界をOwnedFdの安定した私有ownerで閉じる
- 背景: T3でinstalled Tokio1.54.1 AsyncFdの定義とDropを直読し、newはdeprecated、register_with_interestはstable FD lifetimeを要求するunsafe APIだと確認。
- 決定: safe try_clone_to_ownedから得たOwnedFdをprivate Arc<Restore>だけが所有し、FDを交換/closeする入口を出さず、一箇所のunsafe registerにSAFETY根拠を記す。raw FDからownershipを作るunsafe変換は一切行わない。
- 理由・代替案: deprecated newへのlint抑制やblocking stdinを採用しない。登録→deregister→所有FD dropの順を守る。nix read/write/fcntlもinstalled定義を直読。
- 影響: T3の重要点検はこの境界も含む。scope/ACやraw ownership移譲禁止は変更しない。

## D12: flags復元は両IO ownerが終了してから一度行う
- 背景: T3 initial実装の個別Drop復元では、入力/出力が同じopen file descriptionを参照するとreader終了時にlive writerがblockingへ戻る。追加実テストのactual buildで失敗。
- 決定: private Arc<Restore>が2個のOwnedFdと変更前flags/claimを保持、両AsyncFdのderegister後にflagsを戻してFDをcloseし、その後claimを解放。両flagsのsnapshotも変更前に取得する。
- 理由・代替案: alias判定の不確かな推測や追加FD複製を使わず、通常pipe/aliasの両方で常に同じ終了順にする。
- 影響: T3 pipe tests/重要taskcheckと単一早期復元変異のnegative→exact復元→positiveで確認。成功stdioの永久claim、失敗時実IO終了までclaim保持は維持。

## D13: 異常cleanupの未解決件数を不明と既知へ分ける
- 背景: 最終review R1 should1。Cleanup::dropの固定0は既知のfinish件数も失い、不明を未解決無しと誤表示する。rootも同じ経路を読み既存private testへ件数assertを足すとactual buildで0!=1を再現。
- 決定: CloseReport.unresolvedをOption<usize>とし、通常はSome(pending.len)、取得前異常はNone。Cleanupへ取得済み件数を移し、finishを通常fn→async blockにしてFutureの作成時点で同期captureする。未poll/途中dropの両方で保持する。
- 理由・代替案: 推測の0やguard内の再計数では証明できない。現在Rust APIの表現を訂正し、旧型adapterを足さない。scope/ACは同じ観測結果の正確性。
- 影響: T2を再開して残りのtaskcheck R2を使い、reset/架空taskは作らない。crossは初回の全横断点検を保持、最終review R2で修正差分を再点検する。共有protocol/host/Node/Vueは未変更なので既存外部18smoke/ブラウザ57の証拠は再利用し、SDK26+actualstdio+serverSDK2だけを新commit外部worktreeで再確認する。

## D14: Rust SDKをローカル着地しNode SDKへ継続
- 背景: 8AC/重要taskcheck/crossと修正再点検、126unique試験、外部19入口、fresh final R2指摘0でこの独立sliceの受入を満たした。remote未設定、tracker:none。
- 決定: 利用者の明示指示どおり各taskの履歴を保ちlocal branchへdeliverし、途中push/PRしない。次のnative-node-extension-sdkを直ちに開始、親T7/全体は未完了。
- 理由・代替案: leaf完了で停止せず、Rust-only scopeと残Node SDK/package/servicesを混同しない。backlog出自無し、完了済みbacklogの追加消込は無い。
- 影響: native親T7とdocs/migration/progressを同commitで同期。人間レビュー/最終remote指定とpushは親T12へ残す。正式性能/OS実機もこのleafで受入済みにしない。
