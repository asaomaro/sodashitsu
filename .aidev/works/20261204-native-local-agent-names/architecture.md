# 構造設計 · 担当名の所有と起動予約

## 概要

観測Contextが一意性を管理する小さな名前表を持ち、PTYのownerが実担当との対応を確定する。名前付き起動の元WSが一件の起動記録を保持する。通常観測・グラフ表示・CLIの対象解決は同じ名前表を使う。[仕様](design.md) [一次照合 P7–P11](primary-notes.md)

```mermaid
stateDiagram-v2
    [*] --> Reserved: 起動入力前に確保
    Reserved --> AwaitingObservation: コマンド全書込確認
    Reserved --> Released: 未確定で失敗・切断・期限
    AwaitingObservation --> Bound: 最初の有効観測が同runの指定kind
    AwaitingObservation --> Released: 別kind・交代・失効・期限
    Bound --> [*]: 元WSの記録終了
    Released --> [*]
```

`Bound` は起動記録の確定結果を指す。同時に作るライブ名は物理担当の寿命を持ち、その後の改名・解除や元WSの終了は起動記録の確定UUIDを書き換えない。

## 責務と型の境界

- **観測Context** は全workspaceで共通の名前表を持つ。ライブ行は名前、割当てUUID、現在のworkspace/pane/run/agent UUID、kind、前面、像と鮮度を保持する。未確定予約は起動UUID、名前、対象3UUID、指定kind、元WSの通常grant、期限と全書込の確定時刻を保持する。一意性、同名再指定の無変更、予約と起動結果の確定は同じ短いmutexで処理する。ライブ行に設定者の接続を保持しない。
- **HubとPTY owner** は既存の `Slot`・`BindingScope` と `Observation` を使う。Hubは現在のrunに要求を振り分け、停止・閉鎖・run交代で該当runの名前と予約を除去する。ownerは観測確定点で物理像と名前行を照合し、既存のCaller返信へ名前を付けて返す。`State::agent_job` は転送を続け、HTTPは `Hub::observe_agent` が受け取った返信を符号化する。[転送](../../../crates/server/src/runtime/panes/agent_jobs.rs) [観測確定](../../../crates/server/src/runtime/panes/owner/observation.rs)
- **元の通常WS** は起動UUIDと名前表にある期限付き記録のハンドルを一件持つ。状態の変更と読み取りは名前表のmutexを使い、元WSに結果用の別mutexを置かない。通常の入力 `Pending` とそのgateは二段の入力だけを所有する。入力RPC終了後も起動記録は残り、状況照会は同じ名前表から起動UUIDの結果を複製する。起動結果は現在のライブ名の参照から組み立てない。[通常の入力pending](../../../crates/server/src/runtime/ws/agent_keys.rs)
- **読み手** は任意の名前を扱う現在の型を使う。`AgentName` は共通の有界値、物理観測UUIDと認証は既存の型を使う。名前の解決後、CLIは開始時の4UUIDを固定し、起動の準備確認では確定結果のUUIDを固定する。

## 採取と確定の順序

1. `agent_name_set` は未命名でも普通Callerの `bind_held` で現在の像を採取する。普通のCaller・Graph観測は該当runの名前または予約の有無だけを短く読み、既存の有界workerで `probe.sample` と `needs_image` を使い、必要なサンプルに `pin_images` する。Sourceと名前表は重い採取・像確認の間に保持しない。専用のfork・completion・graph inputの採取は名前確定に使わない。[既存のworker P10](primary-notes.md) [有界採取](../../../crates/server/src/runtime/agents/resources.rs)
2. 命名変更と初期予約の受付は、外から `BindingScope::publish_run` を使う。Sourceの現在性、通常 `ConnectionGrant::publish` の接続と認証、`BindingRun::lock_current`、名前表の順。先に得た観測と割当てUUIDを照合して更新する。競合する名前を再観測する場合は、候補を複製して名前表を解放してから行う。[権限とrunの順序](../../../crates/server/src/runtime/panes/work_binding.rs)
3. ownerの `Observation::finish` は既に採取した像と候補を使う。対象は通常CallerとGraphに限る。通常Callerの `Target::with_current` は `check_authority` が結果を返して認証のguardを解放した後、Sourceを保持してoperationを呼ぶ。Graphでも `Source::observe_workspace` 内の `check_authority` が結果を返してからoperationを呼ぶ。したがって元WSのgrantを使う時点ではSourceだけが保持され、観測側のAuth/clients guardは残らない。fork・completion・graph inputなど別の保護を保持する枝は対象外とし、Sourceの処理や `BindingScope::publish_run` をoperation内から再入させない。元WSの初期名を確定するときは、事前に名前表から予約の識別子と元grantを複製し、名前表を解放する。Sourceの現在性が保持された箇所で元の通常 `ConnectionGrant::publish`（clients→Auth）を一度だけ使い、既存の `BindingRun::lock_current`、名前表の順に進む。元grantのcallback内からCallerの認証チェックや別grantの `publish` を呼ばない。最後に同じ予約UUIDが未確定であること、期限、全書込後の観測、所有runと候補を再照合する。同じ名前表の短い保持区間でライブ行の挿入、予約の消費、起動結果 `Bound` の記録をすべて確定する。[観測の現在性 P11](primary-notes.md) [接続と認証の保持](../../../crates/server/src/runtime/lifecycle.rs)
4. 名前表の内側でSource・認証・runを取り直さず、worker開始、PTYへのI/O、await、返信を行わない。解除・置換した像や予約の破棄と通知はSourceを含む全guardの解放後に行う。元WSのdropはSource・Auth/clients・runなど他のguardを保持しない状態で名前表を取得し、同じ起動UUIDの記録を閉じる。dropや期限処理が先なら未確定予約を削除し、その後の確定を拒否する。確定が先なら起動結果の記録だけを閉じ、ライブ名を保持する。勝敗は同じ名前表のmutexによる順序で決まる。

## 観測の寿命と表示

観測UUIDの失効は既存trackerに委ねる。期限や一時不明で現在性を示せない間は名前を公開・解決せず、ライブ名の占有は保持する。後の新しい操作では、同じ所有run・像・前面・kindの有効な採取によってのみ、同じ名前を現在の観測UUIDへ対応づけられる。確認済みの別担当、非agent、停止、閉鎖、run交代では解放する。名前解決は再観測を挟んでも同じ割当てUUIDだけを採用し、途中で名前を解放・再割当てされた場合に新しい保持者へ移らない。[物理UUIDの寿命 P9](primary-notes.md)

通常観測の名前はownerが確定したCaller返信で示す。グラフでは同じ有効な4UUIDとkindの名前だけを独立した `named_agent` に載せ、報告kindやpane labelに名前を結合しない。既存のグラフ要求の期限内で必要な名前付き候補のみ再確認し、時間内に現在性を確かめられない行の名前を省略する。HubをOS採取待ちに巻き込まず、常時全paneのOS走査を加えない。サーバーは既存の `Instant` 期限から切り捨てた残余 `fresh_for_ms`（1〜5000）を返し、0の行は省略する。Web/TUIは要求開始時の自分の単調時計に残余を足した表示期限を使い、応答到着が期限以降なら表示しない。壁時計の `expires_at` は表示期限の計算に使わない。[既存グラフ投影](../../../crates/server/src/runtime/panes/graph.rs)

## 選択理由とtasksへの申し送り

Contextの短い表で一意性を管理し、ownerで名前を結合することで、通常の直接返信とグラフの物理観測に同じ現在性を使える。起動の確定結果を元WSに分けることで、書込終了と準備待機で異なる寿命を既存の入力処理のまま扱える。

1. T1は共通型・名前表・owner返送・現在名の設定/解決・既存Web/TUI表示。初回の像採取、一意性、失効と復元、表示同一性を独立点検する。
2. T2は起動前予約・元WSの記録・確定UUID・CLIの明示名参照。grantとロック順、入力前競合、受領喪失と予約解除を独立点検する。
3. T3は既存の私有fixtureと利用手順。入口・fixture・手順をcrossし、コミット済み別worktreeの正式smokeと新しいコンテキストの最終レビューをwork単位で行う。
