# 親計画: native拡張タスクfamily

## 実装方針 / 分割判定
architectureの3境界を高結合な単層subtaskへ分割する。pure current値／FSと背景plan→実Authority／Hub保存・起動→両SDK／作者UIのproducer/consumer順。root実装・一次source照合、重要taskcheck、cross、fresh final、修正再review、task local commit。子はreviewで完了しdeliverしない。親で全結合受入・local deliverを行い、上位の残機能へ継続する。

- 01-core: crates/tasksのstrict DTO/kinds/status/limits/argv/pinned snapshot/finite IO、artifactsのproject identity値API、domainの非Deserialize背景pane plan、workspace依存。actual Authority/Sourceやserver Hub/公開featuresをまだ担当しない。
- 02-runtime: 同じinstance epochのprivate一般化、Task Broker/journal/実run AgentStart/現在main・view/project、typed Hub queue、未起動save/publish、current activation commit、owner準備とdirectory lease、process結果とshutdown、ScreenPorts/featuresを所有。完成作者／served全結合は担当しない。
- 03-sdk-browser: current Rust/Node SDK、static task作者例、入力→準備→確認→開始／取消／状態表示、keyboard/focus/late結果、実Rust/Node→native server/PTY→served Vueの親結合入口、恒久smoke/docsを所有。actual認可や実PTYの代わりにSDK fixture成功だけを根拠にしない。

## 作業順序とリスク
下の依存に従う。元repo／固定参照／実state／credentials／real model呼出しは禁止。5kindはprivate PATH/HOMEの明示fixtureだけ。通常shell/terminal追加のlaunch-before-saveやfocus変更をtaskに流用しない。prepareとstartは別、期限後の未知IDから再作成しない。private renameはartifactの既存契約と認可を維持する。TaskStatusをLLM完了と表示しない。

## テスト方針
01ではstrict parser/5kind argv/FS race/FIFO/64KiB/UTF8/NUL/pinned cwdとowned IO/背景focus不変。02はactual ControllerのrunとAgentStart、project/target往復、prepare/start重複/lost reply、save effect、未commit取消、actual native PTY、spawn失敗とshutdownをbarrierで点検。03はcurrent SDKと実DOMを確認し、親testで実authors→GUI→保存→native PTYの結合穴を閉じる。

重要な状態/安全/所有/protocol taskにtaskcheck、doc/test追加のみはcross。各子と親cross/fresh finalを省かない。各保護の一箇所変異→実build→指定named failure→exact復元を記録し、変異中の別edit/build/reviewを重ねない。unique数だけを記録し、skip/filter/再実行/Node別versionを加算しない。committed外部worktree/独立targetで恒久smoke、変更無関係な全suite再実行は省く。

## タスク
- [x] T1: current core／pinned指示／背景plan producerを子reviewまで実装する
  対象: research A1,A2、architecture Core、crates/tasks、artifacts::SelectedFile、domain::SessionDocument、Cargo.toml/lock、01-core
  依存: なし
  AC: AC2, AC3, AC4, AC5, AC7, AC-I4
  検証: strict DTOとbounded values、direct argv、64KiB/UTF8/NUL/symlink/FIFO/identity/race、actual pinned cwd probe、queue/caller cancellation/actual join、背景追加focus不変。server認可と保存結合は親へ残す。
- [ ] T2: actual task runtime／保存／Hub／activation producerを子reviewまで実装する
  対象: research A3,A4,A5、architecture Broker/Hub/owner、runtime/tasks、panes、Source instance epoch、ScreenPorts/startup/stop、02-runtime
  依存: T1
  AC: AC1, AC2, AC3, AC4, AC5, AC7, AC-I2, AC-I4
  検証: actual run/main/view/AgentStart/projectと世代、duplicate ID/unknown/no replay、bounded records、失効/取消/保存effect/未起動slot/actualprocess/StateFiles lease/shutdown。SDK/UIの全結合は親へ残す。
- [ ] T3: SDK／作者form／browser consumerと親結合入口を子reviewまで実装する
  対象: research A6、architecture SDK/UI、crates/extension-sdk、packages/extension-sdk、examples、web/tests、scripts/smoke、docs、03-sdk-browser
  依存: T2
  AC: AC1, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: 両SDKのstrict reply/入力、明示確認/取消/status/no retry、実DOM/nativecontrols/focus/PTY漏れ、実Rust/NodeとnativePTYの隔離結合入口、恒久smoke/docs。
- [ ] T4: 親全結合／最終独立review／local deliver後に残機能を継続する
  対象: 親12AC、全子test-resultの未結合、実authors/同session GUI/nativePTY/保存/外部smoke、docs/migration/progress.md
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: 親coding無し、test/review/deliverで消化。全結合と既存artifact/PTY/app回帰、必要な負対照、committed外部target smoke、cross/fresh final/strict verify。上位T7全体や他OS/正式性能を完了扱いにしない。
