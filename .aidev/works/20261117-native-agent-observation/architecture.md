# 構造設計: owned担当観測

## アーキテクチャ概要
designのcurrent API/数値予算を維持する。PTYがOS所有を、観測coreが有限schema/画面推定/担当遷移を、pane ownerが実端末とworker終結を、Hub/HTTPがactual current認証を、Vueが表示とpublicationを担当する。

```mermaid
flowchart LR
 UI[Vue dialog / AgentClient] --> HTTP[current HTTP / CallerGrant]
 HTTP --> HUB[Hub admission / Source / run]
 HUB --> OWNER[pane owner / bounded Control]
 OWNER --> SCREEN[borrowed active screen / Core]
 OWNER --> JOB[owned blocking observation]
 JOB --> PTY[owned master / pinned proc / finite IO]
 JOB --> CORE[kind / state evidence / Tracker]
 JOB --> OWNER
 OWNER --> CHECK[current revision / foreground / grant]
 CHECK --> UI
```

矢印は観測request/有界値の流れであり、UIにPID/FD/生画面/制御権限を公開するものではない。Hubはworkerの長いawaitを持たない。

## コンポーネント / モジュール
- `crates/pty/src/{model,lib,unsupported}.rs`と`linux/observation{.rs,/proc.rs,/tests.rs}`: OS層。`Pty::observation_probe()`で任意PID constructorの無い`ObservationProbe`を作る。safe master handleとroot proc directoryを所有し、`foreground()`、blocking `sample(deadline)`を提供。stop済み/閉鎖は固定error。raw master FDを上位へ返さない。
- `ObservationSample`: 32以下の候補/前面stampを保持。candidateのproc directory FD、starttime/exe identity/argv0等は非Serialize、raw材料をDebug/logへ出さない。candidateのlabel材料はkind推定用の狭いborrow getter、`same_process`はpinと実存を検査。pin FDはsample消費時に選択した1件だけTrackerへ移動し、残りを解放する。active workerのFD/IO予算もdesign値に含める。
- `crates/agent-observation/src/{lib,model,screen,detect,tracker,limits}.rs`: 新core。strict request/reply encode/parse、有限Screen::capture(terminal View)、Claude/Codexの限定rules、generic native kind選択とTracker。sodashitsu-terminal/pty、serde/uuidに依存。OS moduleを重複実装せずPTY typed sampleを消費する。coreにHTTP/session/storage/拡張入力を依存させない。
- `Tracker`: runと現在選択candidate pin/UUIDを保持。same_process、foreground、kindが連続一致する正の観測だけUUIDを継続。Unknown/Stale/Changed/NotRunning/Unsupportedや停止でclear。プロセスkind確定かつ画面だけ不明の場合はagent/state unknownであり、プロセスidentityは継続できる。coreのsnapshot schemaにFDやproc keyを含めない。
- `runtime/panes/owner.rs`と`owner/observation.rs`: run ownerがowned probeを受け取り、初回のHub/current run検証済み観測要求でTrackerを遅延初期化し、ControlにObserveAgentを追加。既存render/inputを保ち、screen revisionとworker lifecycleを所有。正のworker resultのTracker採用は最終current照合に成功した場合だけ。失効/不明/取消/故障/停止では採用を待たずTrackerをclearする。
- `runtime/panes/{mod,hub}.rs`と`runtime/agents.rs`: Observation専用Hub Job、有限入場/global semaphore2、actual CallerGrant/Source/runのbinding。既存JobのJSON replyを汎用PID実行入口に拡張しない。blocking IO中にHub MutexやSource guardを持たない。
- `runtime/http/agents.rs`、http/router/Shared/start/transport cleanup: strict namespace/body/media/固定error/実session、Sharedのmandatory観測handle。owner fault/stop時は新入場を閉じる。機能無しplaceholder routeや架空capabilityを公開しない。
- `web/src/{agent-observation,agent-client}.ts`、client.ts、components/AgentObservation.vue、App.vue: strict bounded reply/enum/correlation検査、one actual promise/latest intent、generation/phase/run/selection/TTL、native dialog。existing TerminalPane/modelを書換えない。
- docs/tests/scripts: core/PTY実fixture、runtime race/http/owner、served DOM/関連端末、permanent smoke、台帳。private fixture以外のCLIを起動しない。

## インターフェース / データモデル
- public HTTP形はdesignに集約。rust core DTOはdeny_unknown_fields/duplicate検知、typed UUIDとversion/相関/期限/state-evidence整合を検証する。small request2KiB/reply4KiB。
- `ObserveAdmission`はactual CallerGrant＋Source current binding＋pane/run＋deadline＋replyから作る非Deserialize内部型。Hubが受付時に現在の所属/runを照合し、current observerへ渡す。bindingにcallerからのowner/PID/pathを取り込まない。
- `ObservationBinding::check()`はactual session/runtime/status/current workspace/pane/runを再検査する。Source guardを保持したままawaitしない。Sourceだけではactive runを証明できないためrun活性はowner本人とstop状態が最後に照合する。
- owner `PendingObservation`はreply、binding、capture revision、foreground stamp、captured時刻/deadline、worker JoinHandleを持つ。1/pane、global permitはworker closureへ移して実settlementまで保持。accepted IO用StateFiles強参照もclosureへ移す。reply/dropはworker完了の証拠ではない。
- `Screen`は最大24行/256列/8192cell/32KiB、raw文字列は非公開・非Debug、判定終了で解放。切詰めやsync未確定は明示unknownで、部分Screenを正常と扱わない。

## 処理フロー / シーケンス
```mermaid
sequenceDiagram
 participant C as HTTP caller
 participant H as Hub
 participant O as Pane owner
 participant W as owned worker
 C->>H: actual grant / current workspace,pane,run
 H->>H: current membership / run / finite admission
 H->>O: typed Control / reply / binding
 O->>O: grant+stop / foreground / finite screen / revisions
 O->>W: pinned probe / deadline / actual lease+permit
 Note over O: worker中もoutput,input,resize,stopを処理
 W->>W: bounded proc / before-after checks / kind evidence
 W-->>O: sample or fixed unknown
 O->>O: revision+foreground+binding+deadline再検査
 O-->>C: strict snapshot or fixed failure
 Note over O,W: caller消失時も実join/lease終結まで所有
```

workerはprocess evidenceを返すだけでTrackerを直接更新しない。ownerでcurrent照合に成功した正のsampleだけcore分類/Tracker採用へ進め、照合失敗/失効はTrackerをclearする。deadline以前に実終了してもowner採用が遅れればstale。output/input/resizeはscreen revisionを進め、過去画面と新プロセスを結び付けない。複数制御requestが先行した場合も送信時のrevisionを比較する。

stop時はcontrolsをcloseし、PTY.stopを既存独立経路で送る。pending observerにcancelledを返し、workerはcooperative deadlineで終わるまでownerがjoinする。PTYのreapと観測IO joinの両方が完了して初めてHandle.finishが完了する。owner panicでもleaseがworkerを失わないよう、spawnした実IOを管理するjoin/drain所有者を設ける。既存StateFiles/PTY leaseと二重にchildをreapしない。

## 設計判断
- OS procはPTY内に閉じ、coreへ非Serializeの有界材料だけ渡す。serverに任意PID/path探索を作る案はowned境界を壊すため採らない。
- whole render snapshot/全historyの再利用は過大。borrowed activeから必要部分だけを抽出する。screen inferenceはhookと別でありstateをinput authorizationへ変換しない。
- 前面group leaderが不在、children候補の不完全/曖昧はunknown。全/proc探索による補完や「見つからないのでidle」は採らない。
- HTTP/owner/pure判定/UIで責務を分け、runtimeのcurrent照合は他層に委譲しない。常時watch/cacheを追加せず、consumer不在時のIOをゼロにする。過去のUUIDは通常保存しない。

## tasksへの申し送り
単層3 child: 01 core/owned OS、02 actual runtime/API、03 Vue/統合。各childは親requirements/design/architectureを継承し、自身はtasksから開始する。親のtasksがsplit/責務/AC分担を確定し、child deliverを直列に繋ぐ。

01はprocess owned/finiteIOと画面/schema/Trackerで重要taskcheckを分ける。02はowner lifecycle、Hub/auth/current、HTTP/start-stopで分け、各taskcheck。03はclient current publication/dialog境界をtaskcheck、見た目/docs/E2E-onlyはcross。各task後local commit、child/family crossとfresh finalを省かない。途中push/PR無し、全体未完了台帳を更新しleafで停止しない。

どのchildも独自にstate/evidence/APIを拡げない。実装で規則表/ownershipに未解決の変更が必要なら親design/decisionsへ根拠を追記し再点検する。mutationは実build/named failure/exact復元、formal外部worktree smokeは各childの対象まで増やし最終familyで実結線を確認する。
