# 構造設計: 複数ペイン

## アーキテクチャ概要
```mermaid
flowchart LR
  Domain[Current domain layout / zoom] --> App
  App --> Layout[Recursive geometry / keyed PaneLayout]
  Layout --> PaneView
  PaneView --> TerminalPane
  App --> Client[Visible set / active input Client]
  Client --> Models[Bounded per-pane semantic models]
  Client <--> WS[Single WS round-robin / one transaction]
  WS <--> Publisher[Native PTY publisher]
  PaneView --> Resize[2-wide latest resize scheduler]
  Resize --> Client
```

## コンポーネント / モジュール
- Rust WS: 最大64subscription、global1in-flight。`changed(subscriptions,cursor)` はinitial未送信または更新したreceiverを巡回。subのlastはACK待ち/差分base。subscribeは登録reply、初回はscheduler。unsubscribeは該当entry/期限解除。PTYはpublisherが保持する。
- Client: epoch、view revision、perPane entry、ordered receive、single control queueを所有。active切替はsynchronousに未送信inputを破棄。view変更を1reconcilerへ集約し、不要unsubscribe→entry解放→不足status/subscribeを逐次行う（status最大2許容だが初期実装は逐次でもよい）。64controlを一括queueしない。
- TerminalModel: perPane sequence/rowsとretained論理payload量。pending fresh/headerも計上。Client全entry合計64MiBをapplyごとに確認。clearでpayloadゼロ。NativeDisplay/xtermの複製量や実heapとは区別し、hidden PaneViewをunmountする。
- PaneView: status/run keyed TerminalPane。title・painted・ref所有。applyはrefがmount済みになってからawaitし、処理後も同じpane/run/componentならtrue。destroy時false。terminal初回自動focusを持たない。focus/activateをAppへemitし、Resize schedulerへpane付き最新寸法を渡す。
- PaneLayout: Layout treeを再帰的に座標へ射影し、同じ親のpane UUID keyed leaf slotとsplit UUID keyed separatorを描画する。親splitのcollapse/zoomで生存paneがremountされない。pointer/keyboard previewを1操作だけ所有。commit emits split UUID/ratio、cancelはAPI呼出なし。remote ratio/disabled/構造変更でpreview取消。ratio変更返信でfocusしない。
- App: document/current tab/visible/active・modal/accepted mutations・user selection/focus intentのみ。PaneView refs mapでrender routing。state_changedでvisible変化を先にmountしclient.viewをnextTick後に実行。remote focus-onlyは選択に無関係。remote zoomでhidden activeを可視paneへ非focus選択し通知。
- resize scheduler: jobs Map<pane,{run,generation,size}>最大64、稼働2。latest上書き、view/remove/run更新は未送信job破棄。accepted requestの実結果は通知し自動再送しない。開始前Clientのvisible/run照合も必須。

## インターフェース / データモデル
designのClient.view/status/render/explicit pane operationsを正典とする。PaneView exposes apply/focus/fit/selectAll/ready、PaneLayout emits resizeSplit。pane DOM wrapperはdata-pane-id/data-active、leaf見出しにUUID先頭・label。TerminalPane.enabledはrunningかつactive、resize用runningは別propとしinactive paneもfit可能。最小leaf180x120を満たす座標を計算し、root ResizeObserverで寸法を追随する。input eventを固定paneへrouteしClient active/run再照合する。

## 処理フロー
```mermaid
sequenceDiagram
  participant App
  participant View as PaneView
  participant C as Client
  participant WS
  App->>View: mount visible panes
  App->>C: view(ids, active)
  C->>WS: subscribe(pane, run)
  WS-->>C: subscribed
  WS-->>C: begin / rows / commit (one pane)
  C->>View: apply(snapshot)
  View-->>C: painted true (same component/run)
  C->>WS: ACK(pane, run, sequence)
  WS-->>C: next pane transaction
```

view変更時entryをdrainするので受信済み古frameを新modelへ渡さない。paint中切替はrender false/世代照合→ACKせずunsubscribeで解放。unmount後もaccepted writes/HTTPのoutcomeは観測する。socket切替はepochで全callback失効。再接続は希望visibleを新status/runで再構築し入力をreplayしない。

## 設計判断
one connection/transactionはqueue増殖と64×paint期限累積を防ぐ。1個の遅いpaneが接続を期限切れにする制約は明示し、timeoutで全入力を止める。perPane WSはconnection上限と常駐資源、全64controlenqueueはqueue上限のため不採用。state保存/認証/close集合は既存ownerが唯一の正典。

## tasksへの申し送り
T1 server配信+integration、T2 Client/model/budget/resize+unit、T3 Vue/layout/focus+unit/既存browser追随、T4 9/32/64実結線・keyboard/mouse/race/docs。T1–T3重要taskcheck。T4もzoom focus回帰修正を含むため重要taskcheckへ変更（D8）、続いてcross。全体fresh final/external committed smokeを別途必須。入力のorigin pane/run、hidden解放、render-before-ACK、focus intentをcrossで横断点検する。
