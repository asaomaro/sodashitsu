# 親タスク: 現在の拡張表示サービス

## split判定 / 実装方針
architectureで詳細化した約50〜60fileは共有状態/公開API/所有/HTML隔離/UIをまたぐ。modelとserver、固定frameとVueは一緒になって初めて実機能として使えるため、高結合の単層subtaskで漸進的に実装/点検する。3子候補の最後をframe producerとUI consumerへ分け、4子にする。placeholder frameをserverへ埋めてcompileする手法は取らない。rootが実装/一次照合を担当し、重要taskcheck/cross/fresh finalを独立contextへ依頼する。各task local commit・途中push/PR無し。

## 凍結する子の境界 / 順序
- 01-core producer: 新pure display crateのstrict ID/DTO/limits/Model/rate/TTL/ownerとhostのlimits共有/Weak ControllerLink/期待binding guard/Target付きOwnedEvent・同期action delivery closure。NoServicesは既定拒否を保持。serverへの実publication/broker/設定IO/HTTP/WS/asset/Vueは提供しない。見込16〜20files。
- 02-runtime consumer: actual Hub publication/Host非同期source撤去、実ScreenPorts/Broker・Model/Authority接続、preferences通常保存/復元とowned IO/journal、actual grantのHTTP/content body/WS view/frame registration/ACK・scope/policy/回収と終了。fixed frame HTML/JS/CSPの公開pathはまだ追加せず、存在しないassetをincludeしない。standalone broker/契約fixtureで検証する。見込18〜24files。
- 03-renderer producer: fixed static/script空page、CSP/headerとserverの実asset whitelist、frame wire/MessageChannel、Markdown/DOMPurify依存・build/固定dist/license、frameの無害化/動作・focus/escapeの単独契約。Vueのpane配置/設定dialog/実API clientは提供しない。見込12〜18files。
- 04-ui consumer: renderer path/port契約を使う現在client/DTO・metadata/本文/prepared/ACK、PaneViewの基本面/Disclosure/実script engage/focus、headerの設定dialog/accepted ID read、再接続/狭幅・キー所有、作者SDK例と手順/恒久display smoke接続。実server/SDK/browserを横断する試験は用意してcompile/発見性を確かめ、結合の実行・受入は親へ残す。見込14〜20files。

producer→runtime→renderer→UIの順に直列で進める。親は子review後に全契約の結合・全ACとlocal deliverを受け持ち、coding工程を作らない。子tasksはこのscopeを変えず分解だけを行う。子自身のtasks/doccheck/重要taskcheck/cross/test/fresh finalを省かない。

## リスク / 留意点
sync sourceを残ったwatchが巻き戻さず、Registry→document read→modelのlock順を崩さない。Controller→Ports→Broker→ControllerはWeakだけで、owned IO/HTTP body/ACK permitとleaseは実終端まで保持する。policy/version変更はqueued action/sendに反映し、transport受付済みbytesの遡及消去と混同しない。owner/WS寿命でrateを保持し、close/set/subscribeでresetしない。

capable subscriptionとprepared frameを区別し、id/version/subscriptionを失ったlate ready/closed/ACK/portは新しい面へ作用させない。frameはopaqueな固定pageで、本文をpublic HTMLへechoせず、main CSPを作者script向けに緩めない。ライブラリの現在公開版/出力/licenseをrootが照合する。旧reader/初回引継ぎ/compat/未知format fallback/固定trueの製品providerは作らない。

## テスト方針
子01はpure境界・非破壊更新/予算/TTL/owner lifeと実host source/link/mailboxの単独契約、子02はcurrent IO/actual grant・server serviceの単独契約まで。子03はfixed rendererのpure/隔離DOM契約、子04はpure client/部品の単独契約。mockは契約境界のテストと明記し、実render成功や実画面grantの代用にしない。

親は実Rust/Node SDK→実serverのset/現在grant/content/prepared/port/action/send、project/別owner/失効/通常再起動・設定保存、実served assets/偽frame/旧版/たたみ/ナビゲーション/焦点/狭幅/キーボードと既存全smoke/全browserを実行する。新display入口を恒久smokeへ含め、committed外部独立targetで確認する。必要修正は一つの保護を外す実負対照/再build/FAILED/raw/exact復元を記録し、その間に他edit/build/reviewをしない。

## メタタスク
- [x] T1: coreとhost producerを子reviewまで完了する
  対象: research A1、architecture「producer」、01-core
  依存: なし
  AC: AC1, AC2, AC5, AC6, AC7
  検証: 子のpure/単独host契約・重要taskcheck/cross/fresh final。実server/画面は未結合として渡す。
- [x] T2: 実runtime/保存/transport consumerを子reviewまで完了する
  対象: research A2〜A5、architecture「server ownership」、02-runtime
  依存: T1
  AC: AC1, AC2, AC3, AC5, AC6, AC7
  検証: actual source/grant/Broker・IO/journal/lease・view/ACK/回収の単独契約。実frame/全browserは親へ残す。
- [ ] T3: 固定renderer producerを子reviewまで完了する
  対象: research A6、architecture「Vue/frame」の固定page/renderer、03-renderer
  依存: T2
  AC: AC3, AC4, AC6, AC7, AC-I3, AC-I4, AC-I5
  検証: 固定asset/CSP/port/無害化/escape/focusのpure/隔離DOM契約、依存/ビルド/license。actual APIからの本文配信との結合は親へ残す。
- [ ] T4: 現在Vue/SDK例/手順consumerを子reviewまで完了する
  対象: research A7〜A9、architecture「Vue/frame」、04-ui
  依存: T3
  AC: AC3, AC4, AC5, AC6, AC7, AC8, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: client/pane/frame/設定dialog・known ID/no replay・focus/keyboardの単独契約、実結合試験/smokeを親が実行できる状態へ用意する。
- [ ] T5: 親の実結合/全AC/独立review/local deliverと次サービス継続を完了する
  対象: requirements全13AC、各子test-result未結合、scripts/smoke、親test-result/review/docs/進捗
  依存: T1, T2, T3, T4
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: test/review/deliverで消化し親codingは作らない。実SDK/server/current screen/served Vue/固定frame・committed外部smoke、fresh final/修正再review、strict verifyとlocal commit後も残T7以降へ継続する。
