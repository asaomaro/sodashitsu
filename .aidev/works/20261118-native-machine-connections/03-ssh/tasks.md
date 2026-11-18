# タスク: A側catalogと実SSH接続所有

## 実装方針
親design/architectureと親T3で凍結したscopeの詳細分解。01-coreのstrict DTO/Book/Flow、02-bridgeの実endpoint/realm/muxを消費し、Aの通常保存・実SSH child/current link・realm/接続世代・設定変更ownerを実装する。HTTP proxy/公開API/CLI/summary購読公開は04-proxy、Vueは05-ui、private二server/SSH/served UIの共同受入は親T6へ残す。Rootが実装と一次依存照合、独立contextは点検だけ。再分割しない。

## 作業順序と依存関係
下の依存に従い直列。storage→SSH child→A control/link→realm binding→profile manager→operation job→実startup/drain→恒久smoke。中間producerに実consumer前のdeadcode抑制が必要なら狭いmoduleに期限を記録し、T7で必ず削除する。runtime_idは既存B serviceの実boot UUIDと同一にし、独立に生成しない。

## リスク / 留意点
- real CallerGrant/Clients/Authを毎回照合する。owner32byteはBookの鍵であり権限の代用ではない。Auth/Clients/Source/manager guardを持ってIO/失効通知を実行しない。
- 配列argv＋固定remote command、state directoryはConnect stdinのみ。system OpenSSHの通常設定/hostkey信頼を保ち、対話認証/agent forwarding/TTY/forward/共有master/LocalCommandを無断で起動しない。private fixture以外へ試験接続しない。
- actualSSH/Hello後だけonline。cancel/timeoutはaccepted child/read/write/stderr/reaperの回収と別で、slotを実joinまで返さない。remote PTY停止を送らない。
- receipt64/owner8/15minはCore正典、queue8/connect2/active4/profile32、pending32/5s、stderr8KiB、finite backoff1..60/healthy60reset。idle tableにpollを置かない。
- known Replacedはcaller失効/取消後もsystem currentへ反映する。unknown/unsafe namespaceではadmissionを閉じる。新しいpeerへ旧scopeを黙って付け替えず、old IO/操作/入力を再送しない。
- original/frozen/live state/key/configは不変更。全task local commit、途中push無し。

## テスト方針
重要T1..T7は個別taskcheck、T8 test/docのみはcrossへ。全体cross/fresh final、修正再点検。各重要guardは一個別変異→compile→指定FAILED→bytes/SHA復元。private actual OpenSSHと実Rust bridgeは担当sliceの契約/OS所有として検証し、公開proxy/served UI/CLI共同受入を偽らない。committed外部worktree/独立target恒久smokeをtest工程で一度行い、既存全体の無理由な二重実行を避ける。

## タスク
- [x] T1: native machine catalogの実保存とpublic effectを所有する
  対象: research A1/A2、machines::{Catalog,Profile}、runtime/storage.rs::StateFiles、runtime/displays/settings.rsのchecked IO pattern、runtime/machines/{mod,catalog}.rs（新）
  依存: なし
  AC: AC1, AC6, AC7, AC9
  点検: taskcheck必須（保存/identity/effect/取消/実settlement）。
  検証: missing新規初期化/current strict64KiB/32profiles、private0600/no symlink/owner/nlink/identity、single writer/期待diskとrevision、none/replaced/unknown/cleanup、caller取消後実IO保持、unsafe namespace閉鎖。旧format reader/修復無し。
- [x] T2: fixed OpenSSH childとbinary handshakeの実終了を所有する
  対象: research F11/F12/A5、explorations/ssh_probe.py、runtime/bridge/{io,stdio}.rs、runtime/machines/ssh.rs（新）、installed Tokio process API（Root一次確認）
  依存: T1
  AC: AC2, AC3, AC6, AC7, AC9
  点検: taskcheck必須（argv/child/pipe/reaper/secret）。
  検証: strictTarget/fixed soda bridge/state stdin、10s接続＋5sHello/nonce/version/capabilities/peer UUID、EOF/不正/stderr上限、取消後actual child/read/write/reap、slot返却前実join、private HOME/config/key/known_hostsのactual OpenSSH、未知hostkey拒否。
- [x] T3: A側有限control requestと実mux channelを結線する
  対象: research A1/A4、bridge/mux.rs::Handle::{opened,rejected}/Owner、bridge/io.rs、machines::{control,flow}、runtime/machines/link.rs（新）
  依存: T2
  AC: AC2, AC4, AC6, AC7, AC8, AC9
  点検: taskcheck必須（actual ack/credit/相関/取消/所有）。
  検証: 実Hello後のsequence継続、pending32/5s/current channel/request/role相関、Open/Opened/Error/Close、取消caller後の遅いreply実cleanup、reader barrier前のactual adoption、悪いpeer隔離/finitebuffer/fairwrite/EOF/ping silence、未確認IOの自動再送無し。
- [x] T4: actual ownerと同peer realmの現在性を保持する
  対象: research A3/A4、CallerGrant/Clients::revocations/AuthService、machines::token、bridge/realm契約、runtime/machines/scope.rs（新）
  依存: T3
  AC: AC3, AC4, AC6, AC7, AC8, AC9
  点検: taskcheck必須（owner/realm/resume/失効/immutable pin）。
  検証: same actual caller/epoch/peer/realm、summary role分離、logout/reset/TTL/manager stop、samepeer detached resumeでのみbinding更新/旧IO不復活、newpeer/変更epoch旧scope拒否、秘密をwire DTO/log/fileへ出さずfinite memory/実CloseRealm所有。04の公開scope APIを代替しない。
- [x] T5: profileごとの実link/接続予算/backoffをmanagerへ集約する
  対象: research A4、architecture PhysicalLink/ProfileEpoch、runtime/machines/{manager,mod}.rs（新）、T2 SSH/T3link/T4scope
  依存: T3, T4
  AC: AC1, AC2, AC4, AC6, AC7, AC8, AC9
  点検: taskcheck必須（generation/実child/予算/再接続/停止）。
  検証: profile32/active4/connect2/queue8/同profile child1、no profiles/disabled時poll無し、有限backoffとhealthy reset、label-only不変、disable/remove/replace実retire、古いconnect結果の採用拒否、samepeer resume/newboot失効、childjoinまでslot保持、remote PTYへstopを送らない。
- [x] T6: actual caller付きcatalog操作/取消/既知receiptを実装する
  対象: research A1–A4、machines::operations::{ChangeRequest,Book}、runtime/caller.rs、T1 catalog/T5manager、runtime/machines/operations.rs（新）
  依存: T1, T5
  AC: AC1, AC2, AC3, AC4, AC6, AC7, AC8, AC9
  点検: taskcheck必須（single writer/不可逆effect/owner/current/receipt）。
  検証: queue8と実owned jobs、oldboot/expectedrevision/owner再照合、add/replace/enable actualprobe-before-save、rename no reconnect、known Replaced取消後system publish、none旧catalog/unknown閉鎖、disable/remove実join後成功、record64/owner8/15min非延長/取消/失効、HTTP入口無しのactual grant経路。公開APIは04。
- [x] T7: actual boot UUID/startup/shutdownへmanagerを結線する
  対象: research A4、runtime/mod.rs::Shared/Server::start、bridge/service.rs::Ownerの実boot UUID、runtime/transport.rs::run、runtime/machines/{mod,manager}.rs
  依存: T6
  AC: AC1, AC2, AC3, AC4, AC6, AC7, AC8, AC9
  点検: taskcheck必須（startup/boot/current/save/二段階終了）。
  検証: actual同boot instance、missing/disabledでSSH起動無し、通常再開catalog保持/新boot旧receipt拒否、全manager/accepted saves/scopes/SSH実終了→StateFiles/Auth cleanup、失敗startupの部分資源回収、normal serverの回帰、module全体の仮抑制除去（04公開入口待ちの限定expectは期限を明記）。
- [ ] T8: 恒久slice smoke/文書/外部targetの検証を整える
  対象: research A7、scripts/smoke/.aidev/config.yml、private SSH fixture、runtime/machines/README.md（新）、子test-result/review
  依存: T1, T2, T3, T4, T5, T6, T7
  AC: AC1, AC2, AC3, AC4, AC6, AC7, AC8, AC9
  点検: test/doc-onlyは個別taskcheck無し、cross/fresh finalへ。
  検証: caller/現物/current/保存/実SSH/actualjoinの担当slice、陰性生log/復元、関連回帰/committed独立target/strict。外部正式実行はtest工程で消化し、coding承認時のT8未チェックを許容する。二server公開proxy/Vue/CLI共同受入/他OS/正式性能は親/後続の未検証の穴へ残す。
