# 拡張host controllerの点検ガイド

対象範囲はLinuxのopt-in libraryで、実サービス/パッケージ/server/Vue/TUI移植は含まない。基準は20d6374、製品タスクcommitはT1 bcdf696、T2 6415cf3、T3 f62bb3e、T4 6332792、T5 9dc22a2、T6 5292284。

```mermaid
flowchart TD
  API[管理try permit 1] --> FILES[Files / IO pool 2 / 有限read]
  FILES --> STATE[State / desiredとstatus]
  STATE --> FENCE[Registry fence / epochとscope]
  FENCE --> SPAWN[同期spawnとUUID登録 / 実子枠32]
  SPAWN --> PUMP[runごとpumpとmonitor]
  PUMP --> WORK[要求worker 2 / packet所有]
  WORK --> PORTS[trusted Ports / await後Authority検査]
  WORK --> OUT[完成reply / TaggedOutbox]
  OUT --> FINAL[最終scope検査 / try_send_line]
  STOP[stop_nowと最後user Drop] --> FENCE
  SCREEN[screen限定管理保存] --> WRITE[単一ticket / store operation]
  WRITE --> SETTLE[commitまたは取消settlementまで保持]
  SETTLE --> FILES
```

## 重要な結合点
- State→Registryだけをnestする。stopはRegistryを解放してからStateを取る。callback/await/一般IOは両lock外。同期spawnとwriteのadmissionだけfence内でtry開始する。
- stop_cutはepoch/実子completions/write ticketを同じfenceで捕捉。遅い旧stop cleanupはそのepoch以下のrunだけ除去する。
- 同じDesiredでもconfig/digest/approval/disabledをprepare前後に再読込み、最後のfenceでepoch/root/枠/write barrierを確認してspawn/registerを不可分にする。
- scope metadataはqueue entryと寿命を共にする。Fullで待っている間のscope変更もtry_send_line直前に拒否する。受け入れ後のOS書込みの途中撤回はしない。
- BadLines/NotReading失効のcleanup中にreconcileがrunを先に除いても、requested reasonとbackoffを維持する。
- APIのOk(ticket)はadmission、Finished(Ok)だけが保存成功。trackerはcaller futureと独立で、予約slotをsettlementまで持つ。stopのchildren completeとwrite completeを分ける。
- root force失敗の必要状態は全reconcile入口へ保持する。旧bindingは既存scope維持にだけ用い、次passのcacheで新規起動を復活させない。
- maintenanceはWeak、通常期限/通知待ちと独立approval poll1。stopped中はtimer無し。長時間のtask/app serviceはこのworkで未広告。

## 主要な検証
原典AST method bodyの不変抽出から100 exit/28 gate/36 scope/20 retry/1032 UTCとdisplay limits。実fileのschema/承認/disabled/変更race、実子32/準備中stop/旧stop後の新世代、実Node/native pump、最終scope再検査、単一writeの取消/timeout/孤立防止、実storeのscreen操作とprune、release Node/native controller。負対照の生出力と最終結果はtest-result.mdへ記録する。

既存のprocess/persist/JSON境界も共有APIの変更対象として全workspaceと外部configured smokeで確認する。性能削減率やOS全体のRAM削減を本workの結果から推定しない。
