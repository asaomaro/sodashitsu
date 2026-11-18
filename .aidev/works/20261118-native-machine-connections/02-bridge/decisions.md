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
