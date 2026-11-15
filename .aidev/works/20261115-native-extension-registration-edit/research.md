# 調査: 現在登録文書の明示編集

## 調査の問い
- Q1: 現在の登録読み込み/保存先/権限・missingと不正値の扱いは何か。
- Q2: file競合/dir identity/既存のatomic/poolをどこまで再利用できるか。
- Q3: controllerの画面/target/write/失効とHTTP/journalにどう結線するか。
- Q4: 安全な実装単位をどう分割するか。

## 判明した事実（27ece2c時点、変更前）
- F1: `store/config.rs::ConfigStore`はload_user/load_projectだけ。ConfigLoadはentries/problem/warningで、raw bytesやfile fingerprintは保持しない。missing userは空、projectの.soda/file missingも空。Entryのparseは実行権限を作らない。保存成功後にcontrollerが現在設定を読み直すことと、parse/readの副作用なしは別である（同module、`controller/actions.rs::start_write_checked`末尾）。
- F2: userはReadPolicy::private（現在uid、forbidden_mode=022）。projectは.soda lstatでsymlink/非dir拒否、fileをnofollow openした後root/dir/fileのuid/other-writeと祖先を確認し、group-writeはwarning属性。projectではgroup-writableを読めるが、書込用ParentDirはmode022を拒否する（config.rs::load_user/load_project、persist/file.rs::ReadPolicy::private/ParentDir::open）。
- F3: 現在登録はDocument::parseでschema1、16Entry、64KiB、depth8/nodes4096、重複key/ID/unknown、Entry全fieldとscopeを検証し、defaultを含むcanonical出力にも上限。Documentに現在entriesからplan追加/更新/削除する公開APIはない。read-only entries getterとto_value/to_jsonがある（registration/mod.rs::Entry::finish/Document）。
- F4: persistのBoundedFileは同descriptorで型/uid/mode/lenを検査し、open_atはparent dirFDとO_NOFOLLOWを使う。Metadataにはdev/inode/uid/mode/len/mtime/ctimeがあるが、readはselfをconsumeし、読み終わりのmetadataを返さない（persist/file.rs::BoundedFile）。
- F5: ParentDirはopenしたdirFD/canonical/logical/identityを保持し、verify_currentでcanonicalとidentity/権限を再確認する。create_privateは通常pathのrecursive mkdir後にopenであり、既知dirFD直下に.sodaをnofollowで作成/取得するAPIではない（persist/file.rs::ParentDir、::open_relative）。path()/identity() getterはある。
- F6: PreparedWriteはprivate tempdir/fileを同parentに作り、dataを0600として、prepare→commit時にparent/temp identityと任意LockLeaseを確認してrename。既存targetの内容/versionを比較する条件はない。private commit_checkedのclosureはContext.commit内で呼ばれ、公開commitはleaseの確認だけ。fsync durabilityは提供しない（persist/atomic.rs::Temporary/PreparedWrite）。
- F7: Context.commitはPREPARING→COMMITTINGをclaimしてworkを呼ぶ。commit中のcancelはCommitInProgressで、実完了までoperation/pending/settlementを所有する。ensure_liveはcommit中を許す。cooperative LockLeaseは自分のmark/identity/親targetを確認する。外部の非協調writerのrenameを条件付きCASとして封じる機構ではない（persist/operation.rs::Context、lock.rs::LockLease）。
- F8: StoreErrorは固定分類＋Persistence(effect/cleanup)。WriteOperationとWriteTicketが既存の単一write/trackerを保持し、実settlement後のcompleted_atをjournalが読む。StateStoreはsession専有、ApprovalStoreはcooperative LockLease付き。両方とも登録文書を更新しない（store/mod.rs/state.rs/approval.rs、controller/actions.rs）。
- F9: controller FilesはConfigStore・ApprovalStore・StateStore・user_path・単一write予約を所有する。RootBindingはworkspace id→folder/root、snapshotとrootの整合をRegistryのlock下で更新する。既知workspaceでroot未解決の場合もあり、任意body rootの代用にcwdを推測できない。現状snapshot()/roots()は別lock getterなのでjoinした結果の原子性はない（controller/reconcile.rs::Files/roots、model.rs::Registry::publish_checked/publish_roots）。
- F10: admit_writeは同epoch/Running/valid snapshot/単一writeを確認し、start()を呼んでticket/cancellationをregistryへ登録する。screen action入口はscreen→operation permit→候補→start_writeの順。既存disable/revokeは受理後に対象をisolateし、trackerの完了後に実保存をreconcileする。受理済みIOはcaller取消と分離される（actions.rs::set_enabled/revoke/start_write_checked、model.rs::Registry::admit_write）。
- F11: project approvalのfingerprintはscope/root/Entryのcanonical JSON。異なるdigestを保存しても新しい内容を自動承認しない。過去に同一内容へ与えた判断は現在の保存済み判断として扱われる。prune_candidatesは未使用root自体が消えた場合のapproved-only候補で、同rootのEntry削除を理由に承認記録を全て消す処理ではない（trust/mod.rs::fingerprint/Document::lookup、reconcile.rs::prune_candidates）。
- F12: runtimeのHostは実WS Clientsに基づくScreenPorts、queue8、caller-known UUIDのjournal32/確定後5分、実ticketのresult readを持つ。Operation::ChangeのChangeはCopy enumの4形。journal Recordもこの型を保存する。新しい登録保存をそのまま渡せるgeneric descriptorではない（runtime/extensions.rs/control.rs/journal.rs）。既存のstrict Vue typed応答へfield追加すると現在UIは拒否する（web/src/extensions.ts::object/current validator）。
- F13: http middleware admitは全request bodyを8192bytes/5秒、handler10秒で読む。新しいEntryは64KiBまでなので、全体上限を変えず新しい明示経路に限ったrequest上限と認証前大入力の扱いが必要。EntryをValueとしてserde wrapperへ入れるだけではnested重複keyが潰れうるため、既存native JSONのraw境界も照合対象（runtime/http.rs::admit/extension_json、protocol/src/json、registration/mod.rs）。
- F14: server/tests/extension_commonに隔離Temp/client/login/list/ready/operation helper、extension_controlsに実grant/保存/IO lock/異常shapeのfixtureがある。scripts/smoke --extensionsは実Rust/Nodeの2test、--webは40browser。新保存の入口は現時点でsmokeへ入っていない（同files）。新Entryのpure model/storeとHTTPを一度に実装すると、persist2–3/API、domain/store/controller、runtime/HTTP、実fixture/文書を跨ぎ、26–32files程度になる見込み（見積もり、実装済みの事実ではない）。

## 影響範囲
保存coreはpersist/file/atomic、registration/Document、storeの新編集機能と既存StoreError。consumerはcontrollerのtarget確定/write所有、Host queue/journalと新HTTP。Vue編集フォームは次leafであり、本workは既存Vueのwire変更を行わない。

## 実現性 / リスク
- 現在のbounded pool/WriteOperation/WriteTicketとprivate atomicは再利用できる。登録文書の競合token、commit直前の再検査、.sodaの安全なchild初期作成は追加が必要。
- root/dir identityとfile内容を結び付け、初回missingと既存不正の拒否を区別する必要がある。directory初期化とfile保存のeffect範囲を曖昧にしない。
- cooperative writer間はlockとversion確認で直列化できる。非協調な同OSユーザーの変更をOSの条件付きrename CASとして完全封鎖できるという保証はしない。検査時点と保証範囲をAPI文書へ明示する。
- 受理後のscreen closeでIOを破棄しないことと、受理前の認証/target再検査を混同しない。targetは確定したrootを保持し、後のworkspace変更で別rootへretargetしない。
- 編集可能なpermissionは、読み込み可能なprojectのgroup-write警告より厳しくなる場合がある。元のファイルやdirectoryを黙って修復しない条件をdesignで確定する。

## 実装アンカー
- A1: `persist/file.rs::BoundedFile/Metadata/ParentDir::{open,create_private,verify_current}`。pinned child/安定readの検討、`tests/files.rs`。
- A2: `persist/atomic.rs::PreparedWrite::{prepare,commit,commit_checked}`と`operation.rs::Context`、`tests/atomic.rs`。条件確認とeffect/cleanup、既存cancelの退行防止。
- A3: `extension-host/registration/mod.rs::Document`、`trust/mod.rs::Digest`、`store/config.rs`/`store/mod.rs`。新しいcurrent編集plan/読取/version/IO。新規store/edit.rs等はdesignで決定。
- A4: `controller/actions.rs::{start_write_checked,screen}`、`runtime.rs::{Shared,Controller}`、`reconcile.rs::Files`、`model.rs::{Registry,RootBinding}`。known workspace targetと一つのwrite owner。
- A5: `server/runtime/extensions.rs::{Host,Operation,run}`、`extensions/journal.rs::Journal`、`control.rs::ScreenPorts`、`http.rs::{admit,extension_operation}`。旧4changeの応答はそのまま新保存へ接続する際の境界。
- A6: `extension-host/tests/{registration,config_files,controller_runtime}.rs`、`persist/tests/{files,atomic,locks}.rs`、`server/tests/extension_common`、`extension_controls.rs`、`scripts/smoke`。actual fixture/負対照/外部smoke。

## 実装時の注意
- parentやtargetの検査に通常pathを別々にopenして同一だと推測しない。.sodaのsymlinkを辿ってから拒否する間に新しい書込をしない。
- ReadPolicy/privateやPreparedWriteの0600・no fsync・operation context/lease identityの前提を保つ。ファイル名やraw argvをfixed error/Debugへ混入しない。
- NativeのDocument/Entry検証をHTTP用の別schemaや旧別名で再実装しない。Unicode scalar数/bytes、nested重複keyとcanonical合計も検証する。
- 正式性能/全OSを受入扱いにしない。元repo/固定参照/live server/state/credentialsは不変更。cargo fmt --allは使わない。

## designへの申し送り
- 保存coreとcontroller/HTTPの2subtaskへ分ける案が妥当。高結合なproducer→consumerの契約を先に固定し、core単体試験→HTTP実結合→親統合/最終reviewとする。Vue editorは引き続き別leaf。
- 読取scopeはuserまたはworkspace UUIDからの現在project rootとし、任意path bodyを受けない。登録変更はEntry単位、他Entryを保持する。
- 新しいconfiguration read/edit/resultの応答は既存candidate/operationのstrict shapeを壊さず、bounded結果観測を使う。journalのdescriptor拡張か分離はdesignで決める（Valueへの無制限化はしない）。
- 競合tokenはcurrent raw file/identity/permission/target bindingを区別し、temp/lock作成で自ら変わるparent mtime/ctimeを安易に含めない。既存不正値の強制置換はしない。
- 初期.soda directoryの作成、既存directoryのgroup-write拒否/診断、成功後0600、失敗時に残る正常な初期directoryとtemporary cleanupを区別する具体契約を定める。

F15補足: 利用中のnix0.31.3のローカル一次source `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/nix-0.31.3/src/fcntl.rs:452–475`にRenameFlags::RENAME_NOREPLACEとrenameat2があり、persistのCargo.tomlはfs featureを有効化済み。実backendがこのflagを使えることは01-storeの実OS試験で検証し、現時点では未実装。

F16補足（T2点検後）: 利用中nixのrenameat2/RenameFlagsは`target_os=linux,target_env=gnu`のcfg。別targetを検証済みとはしない。persist/operation.rs::Context::set_effectはfetch_maxによる単調更新で、Unknownを通常のset_effect(None)で取り消すことはできない。T3のCreateOnly/EEXIST分類ではこの前提を保って確実に効果なしと分かる専用経路が必要。
