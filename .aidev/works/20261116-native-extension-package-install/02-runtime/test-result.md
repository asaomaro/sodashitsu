# テスト結果: パッケージ管理と実起動検証consumer

## 正式test R1
product commit `8da9f1a`で114 unique passed / 0 failed / 0 skipped。生command/outputは`t4-formal.txt`。package全59、Sodactl全34、host registration14/PackageRef4の18、実server resolver単独3件。package/CLI/server all-target/all-feature clippy、server auth-only minimal check、fmtも通過。workspace全体testは実行していない。

## 受け入れ基準ごとの判定（子02の凍結scope）
- AC3: pass（管理consumer範囲）— 実IO/CLIのenable/disable/remove/更新disabled/破損停止/code-data保持を確認。project画面承認の実結合は親へ残す。
- AC4: pass（管理consumer範囲）— 同Context CAS、手動binding競合、期限/取消/実commit/cleanupとJSON effectを実worker/CLIで確認。
- AC5: pass（resolver単独範囲）— 実state/Desired.scope-root由来verify_in、改変/欠落/別state/矛盾scopeの拒否と通常Entryを確認。実起動/再起動/承認/失効の結合受入は親で行う。
- AC6: pass（子scoped範囲）— current通常登録/既存CLIを保持し、旧reader/初回handoff/compat adapterを追加しない。server全結合とserved Vueは親へ残す。
- AC7: pass（子scoped範囲）— 重要taskcheck3件とcross、8負対照、scoped static/IO/CLI/unitを記録。外部smoke/fresh finalは後記。
- AC1/AC2はproducer、AC8と全ACの結合受入は親の責任とする。

## 失敗の証跡
正式test R1では失敗は発生していない。開発中の型/期待値訂正と負対照は下記節とraw txtへ保存し、正式合否件数に含めない。

## 起動確認（smoke）
committed外部worktree `8da9f1a`の独立targetで`--package-format`を実行する。子はpackage経路だけ、実server/全Vue/全21smokeは親の統合検証へ残す。raw `t4-external-smoke.txt`と環境記録`t4-external-smoke-env.json`。

結果GO。外部前後clean、main config exact bytes復元済み、SHA256 `169880a85d393020b5ee6a7139f006a8c6b7481fdb670e2092952d891cc4d71c`、恒久21項目変更なし。aidevはsmoke記録を親へ集約した。

```text
native: actual SDK files, independent hashes, disabled install/update, explicit enable/disable/remove with retained data in both scopes passed
javascript: actual SDK files, independent hashes, disabled install/update, explicit enable/disable/remove with retained data in both scopes passed
smoke: pass (exit 0)
```

## 未検証の穴（skip / 環境不足）
- 親用`extension_packages`の実Rust/Node SDK→CLI→実server/current WS grant→project承認/更新再承認/失効とuser再起動/改変拒否2件はcompileのみ。この子で実行していない。
- served Vue全58件、恒久全21smokeと家族全体受入は親統合testで実施する。
- 他OS実機と正式PSS/RSS/CPU/latencyは未検証。署名/OS sandbox/同一UIDの検査後改変封鎖は本work対象外。
- service routing/残るnative移行全体は未完了。子review完了後も親統合と次のtaskへ継続する。

## T1 開発中の検証
typed ManagedIdは現在registrationの共通identifier規則を使い、無効idをIO前に拒否する。enableはbinding/対象/root/file inventory/hashを全検証し、変更保存のcommit内と既にenabledのno-opでも再確認する。disableはbinding不一致やpayload破損でもenabledだけをfalseへ更新でき、removeは現在bindingが対応する登録だけを外してcode/dataを保持する。

新integration5件でidentifier境界、Rust/Node×user/project管理、no-op bytes/mode保持、破損停止/削除とdata保持、manual編集/通常未管理/欠落の保護を確認。private unit4件で変更/no-op有効化の再検査、caller drop、commit中取消/期限/lease/effect、独立Store間競合を確認した。

4負対照は他build/点検を停止し、一箇所ずつ変更→実cargo再buildで指定test FAILED→finallyでbytes exact復元を確認した。raw `t1-negative-*.txt`、store.rs復元SHA256 `f61705b3f99fc280a730c64bde15280c6a499882fb59377bd98f360623a7cf5a`。

|保護|対象test|
|---|---|
|remove時の現在binding|manually_changed_managed_registration_can_be_disabled_but_not_enabled_or_removed|
|disableのpayload非依存|broken_payload_does_not_prevent_explicit_disable_or_registration_removal|
|no-op enableの再検査|management_enable_rechecks_payload_for_changed_and_noop_current_documents|
|commit enableの再検査|同上|

CLI管理操作・実server adapter・実grant結合/全体smokeはまだ未受入。

復元後、package全59件＋host registration14/PackageRef4の77 uniqueが通過。all-target/all-features clippyとfmtも通過。T1 taskcheck R1は指摘0。新規core APIから承認台帳へ書く経路はなく、project有効化は現在の画面承認を代行しない。

## T2 開発中の検証
CLI enable/disable/removeを明示id/scopeへ接続。typed ManagedIdのparseは受付前、OS signal setupはStore.change前、以後の取消/期限/実commit待ちは既存observe_withを利用する。stdout損失でもphysical登録effectを保つ。Docsと既存package smokeのPython driverにも管理操作を追加した。

Sodactl全34 unique（既存29+新規管理CLI5）が通過。新規はRust/Node×user/project操作、no-op/effect、破損停止/削除とdata保持、無効id/scope/通常登録保護、stdout切断、実LockLeaseを別workerで保持した状態の1ms deadlineと実SIGINT/SIGTERMを確認した。signal判定にはchild自身の/proc SigCgtを使い、leaseにより公開完了との競争を避けている。clippy/fmtも通過。

2負対照（action dispatch入替/新管理分岐のOS signal setup除去）は実cargo rebuildで指定testのFAILEDを確認した。raw `t2-negative-*.txt`、source exact復元SHA256 `90111af407acfacf662eea92959e5df9b3fea504b573172142239327a59cf3c4`、復元後全34件を再buildして通過。負対照helper初版は同形signal blockが3つあることを検出し、2件目の変更前に停止した。その後Command::Change内の位置に限定して再実施し、誤った分岐の変更や件数加算はしていない。

release CLIと実Rust SDK observer/完全Node SDK filesを使う独立Python検査も両scopeで通過。codeを起動せず、disabled install/update・enable/noop・header欠落後のdisable/remove・data保持を確認した。

```text
native: actual SDK files, independent hashes, disabled install/update, explicit enable/disable/remove with retained data in both scopes passed
javascript: actual SDK files, independent hashes, disabled install/update, explicit enable/disable/remove with retained data in both scopes passed
```

## T3 開発中の検証
製品Host.startのOptionsへ実Checked resolverを設定した。userは実state directory、projectはControllerのDesired.rootから検証先を作り、同じowned Contextでverify_in後にRegisteredの実行選択へ進む。現在の実ScreenPorts、前後のrecheck/承認/epoch/admitは変更していない。host crateの既定managed拒否も残る。

単独resolver契約3件で正常user/project（projectとstateは別path）、改変/metadata欠落/別state、矛盾scope/root、通常未管理Entryを確認。2負対照は実検証呼出の除去とproject rootをstateへ誤選択する変更で、指定test FAILEDを実rebuildで確認した。raw `t3-negative-*.txt`、package.rs exact復元SHA256 `1be83040da2fa002f56f1fe4b4b0f4140cc3a74c7204759b3e54714a79e6370a`。

実CLI/Rust/完全Node SDK/real server/current WS grantの親結合試験2件を追加し、--no-runでcompileした。この子では実行しておらず合格件数に含めない。初回compileのUuid→connection文字列の型不一致をto_stringへ訂正した。実際のstatus/操作追跡は既存HTTP実装・extension_controlsをrootが照合し、偽connectionは401、古いdigestはHTTP200の受理後journalでrejectedになる現仕様に合わせた。実結合受入は親へ残す。

同テストは恒久`--extensions`へ接続し、実SDK observer/CLI buildと明示binary/root envを渡す。子のsmokeはpackage経路だけに限定し、親が全21（新server結合2件と全Vue58含む）を実行する。server auth-only minimal check、all-target/all-feature clippy、fmtも通過。
