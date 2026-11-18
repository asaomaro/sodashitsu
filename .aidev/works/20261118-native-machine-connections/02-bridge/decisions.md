# 決定記録

## D1: OS producerから既存serviceの実actorへ結線する
- 背景: 親T2はpure Coreだけでは証明できないOS/認証と実B serviceを担当し、Coreは3038db7で子review完了した。
- 決定: endpoint/proof→Bridge auth→共通mux→realm/private router→server/CLI→恒久検証の6taskでroot直列実装。T6の外部正式実行はtest工程で消化するためcoding承認時だけ未チェックを許容する。
- 理由・代替案: saved一般session発行や架空Cookie、別serviceのmock serverを権限の代用にしない。共通muxはruntime内に置き、Aは同producerへ接続する。coreへOS/auth依存を足さない。
- 影響: 重要T1–T5は各taskcheck/local commit。child cross/fresh finalで責務/修正を再点検。A SSH/catalog/proxy/Webと全15AC共同受入は後続子/親へ残す。途中push/PR無し。

## D2: pinned endpoint cleanupの狭いIO拡張
- 背景: Rootが現ParentDir/BoundedFile/StateFiles/Context/PreparedWriteを再読。ParentDirはpinned FDを公開せず、外部moduleへidentity限定unlink APIが無い。Context commit/effectはpersist crate内だけ。
- 決定: 必要な場合persist内部にcontext/parent/current identity/regular fileを検査する狭いcleanup APIを追加し、StateFiles実leaseとaccepted IO groupで使う。raw FDやunsafeをruntimeへ公開しない。
- 理由・代替案: 絶対pathだけのunlink、invalid空endpoint書換え、他fileの削除をcleanupの代用にしない。known effect/unknown/cleanup不完全を正確に保持する。
- 影響: T1の保存/namespace点検とactual guard/取消/lease試験へ含める。same OS UIDをsandbox境界と見做さず、actual第二UID試験の有無も別途記録する。runtimeの一般権限/永続schemaは変えない。

## D3: T1 endpoint/proofの実所有
- 背景: actual StateFiles lease/private namespaceとsafe Tokio abstract socketを使うproducerを実装した。
- 決定: bridge.jsonはstrict derived address/native boot UUIDだけ、既存native staleはheld server lockの下で置換する。一般旧形式reader/初回引継ぎではない。peer proofはkernel UID/checked root/Attach instanceからだけ発行し、physical Lifetime guardのclose/dropで失効する。factoryはproof.currentとactual current runtimeを照合する。
- 理由・代替案: wire UID/DTOや架空proofを受けず、長いpathname socket/unsafe/raw FDを追加しない。private cleanupはpinned directoryとexact identity/instance/regular/nlink/modeの確認下で行い、same UID内のatomic compare-unlinkとは主張しない。cleanupは永続target置換でないためTargetEffectへReplacedを捏造せず、失敗はcleanup_incompleteと実Resultで保持する。
- 影響: endpoint9/cleanup3のactual tests成功（kernel owner mismatchは実第二UID processと区別）。T1 helperはまだserver startup/CLIへ未結線なので中間dead_code許可を明示し、T5で属性を削除してactual入口へ結線する。auth/SSH/provider完成を先取りしない。

## D4: Bridge verifierと失効通知のlock順序
- 背景: Rootがactual Clients::ConnectionGrant::check/ClientLease::authorizedを直読し、Clients guard内でAuthService.verify_sessionを呼ぶと確認した。
- 決定: verify_bridge/session_owner_currentはcallback無しのcurrent観測に留め、realm ownerのdeadline/close/reset/guard shutdownがAuth map除去とactual RevocationSink通知をguard外で実行する。
- 理由・代替案: verify内で同期Sinkを呼ぶとClients再lockでdeadlockになる。unowned spawn/通知の落下や正常sessionの保存枠流用を避け、bounded runtime-only map64と専用domain Secretを使う。
- 影響: T4はowned期限timerからexpire_bridgesを必ず呼ぶ。normal text/parse/SHA256/保存schemaは不変、Bridgeだけprefix domain、一般Cookie/build/Login/Logout拒否。root内bridge moduleをpub(crate)にし、authは非Deserialize actual peer proof型だけを受ける。

## D5: 認証のboot固定と有限枠の検証
- 背景: Bridge domainだけではactual AuthServiceのboot固定が文書上明示されず、同raw値が既存normal bearerへ衝突するentropy異常も排除する必要がある。
- 決定: actual B startupがbind_bridge_runtimeを一度だけ呼び、factory/proof/entry currentが同boot/generationへ一致する。Bridge/raw Normal変換のhashと既存normal token/session衝突を拒否する。normal current形式を変換/救済しない。
- 理由・代替案: wireのinstanceやCookie文字列だけを権限へ昇格しない。一般session4096とephemeral64は独立で、どちらも他方をevictしない。大きなnormal枠の試験は検証済み現在AuthDataを一度ロードして確認する。
- 影響: normal15 tests成功。最初の容量fixtureは4096回の逐次serializeで不要に時間を使ったため、所有するtest processだけ中断し、O(n)の通常保存入力fixtureへ修正（生出力t2-initial-capacity-interrupted.log）。製品不具合/negative合格とは数えない。中間factory methodsのdead_code warningはT4/T5の実consumer結線で解消し、未結線を完成としない。

## D6: T2 R1逆順衝突の修正
- 背景: 独立点検で一般IssueSessionが後からlive Bridgeと同じraw文字列を発行できるentropy異常を検出した。
- 決定: BridgeMemoへnormal_verifierを保持し、一般session/tokenの採用guard内でもlive Bridge rawと衝突するhashを拒否する。両発行順で同じAuth state lockが排他する。
- 理由・代替案: 発行前の別時点だけの確認では同時発行を防げず、現在形式のCookieやnormal SHAを変える必要もない。
- 影響: 逆順のnamed regressionはこの採用guardだけへ戻したactual compile/FAILED/bytes SHA復元で確認。追加13guardも同様に確認（T2計14）。別actual peer instanceをAuthへ取り違える拒否も追加しnormal17。保存されたcurrent auth Values/Lifecycleもscoped回帰へ追加した。

## D7: 既存normal認証回帰の具体化
- 背景: T2のauth testsアンカーには既存integrationの具体pathが無かった。
- 決定: Rootがauth_values/auth_lifecycleを追加探索し、private HOME/TMPDIR/PATH＋明示tool cacheで実行した。
- 理由・代替案: 新Bridgeのunitだけで一般認証/現在保存形式の回帰を受入しない。default auth-only compileも確認した。
- 影響: 既存integration23とdefault auth unit23を別群として46件で記録する。追加アンカー探索1をcoding metricsへ計上し、同群は後続で理由無しに二重実行しない。
