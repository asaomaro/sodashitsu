# 構造設計 · 既存shellへの二段の起動入力

## 概要

通常WSが `agent_start` を一度受け付け、Hubが二段を通した一つの入力枠を確保する。既存PTYの所有者がCtrl+Cとコマンドを個別に追跡する。二段の書き込み結果をWSで返した後、CLIが既存の通常観測で同じ実行の準備を確認する。[仕様](design.md) [実装アンカー A1–A4](research.md)

```mermaid
sequenceDiagram
    participant C as CLI
    participant W as 通常WSとHub
    participant O as PTY所有者
    participant P as PTY書き込み
    C->>W: 固定した対象・エンジン・argv
    W->>O: 一つの予約と権限
    O->>P: 第1段 Ctrl+C
    P-->>O: 第1段の受領結果
    alt 全書込かつ段間の再検証に通る
        O->>P: 第2段 行消去・コマンド・Enter
        P-->>O: 第2段の受領結果
    end
    O-->>W: 二段の結果
    W-->>C: 対象と受領結果
    opt 第2段の全書込を確認
        C->>W: 同じ実行の通常観測
    end
```

## 責務と状態

- **通常WS** は既存の入力pending枠で要求を保持する。失効と切断を観測したときは `Pending::drop` で試行全体のgateを失効させる。受領証の集約と返信だけを行う。[入口と入力枠](../../../crates/server/src/runtime/ws/agent_keys.rs)
- **Hub** は通常callerとgrantで `BindingScope` を一度確保する。workspace世代・pane・runを固定し、活性runと既存の `active_prompt` が空いていることを照合する。`active_prompt` に試行全体のgateへの弱参照を置き、二段の間も同じ予約を使う。[ペインの入力枠](../../../crates/server/src/runtime/panes/hub.rs) [所有runへの結び付け](../../../crates/server/src/runtime/panes/work_binding.rs)
- **PTY所有者** は既存のowner制御キューから要求を受け、各段の `InputGate` と `PendingInput` を扱う。最初に取得した手入力世代・shellの像・作業ディレクトリ、エンジン解決、第一段の受領結果、期限を同じ試行に保持する。二段目の準備は有界workerに渡し、待機中も端末出力・手入力・停止を処理できるようにする。[所有者の入力処理](../../../crates/server/src/runtime/panes/owner.rs)
- **CLI** は既存の解決と自ペイン確認を使い、二段の受領証を対象に相関させる。コマンドの全書込が確定した場合だけ、同じrunで最初に観測した指定エンジンのUUIDを固定して `idle` を確認する。[通常観測](../../../crates/sodactl/src/agent_monitor.rs)

## 予約と同期

試行全体のgateには `active_prompt` と同じ `Arc<InputGate>` を使う。`InputGate` に、失効していない間だけ短い同期処理を実行する `while_current` 相当のメソッドを一つ追加する。既存の `is_current` は状態確認用に使う。同期メソッドは失効と実書き込みを順序づけるために使う。前面の確認は既存の短い同期確認に限り、重い証拠採取や待機はgateの外で行う。同期メソッドの内側で別の段のgateを取得しない。各段には別々の `InputGate` を作り、既存の出力保護と物理確認をその段にだけ結び付ける。[InputGate](../../../crates/pty/src/lib.rs) [既存の書き込み順序](../../../crates/pty/src/linux/io.rs)

1. PTY writerは既存どおりその段のgateと、必要なときは出力世代を保持して書き込みの権限callbackを呼ぶ。
2. callbackは `BindingScope::publish_run` で現在のworkspace世代・通常grant・runを照合する。その内側で試行全体のgateを保持し、物理確認の鮮度、現在の前面、期限と手入力世代のatomic値を照合して `step.perform()` を実行する。
3. 失効側は試行全体のgateを失効させる。段のgateの失効は、試行全体のgate、出力世代、`BindingScope` が使うworkspace世代・grant・runなど、callbackが取得する全保護を解放してから行う。解放後に実行できない箇所ではownerの後続処理へ渡す。WSの切断、Hubのrun終了、ownerの停止がこの順序を逆転させない。awaitをまたいでguardを保持しない。
4. 同じowner制御処理で手入力世代を照合し、その段のgateを `enqueue_manual` から見えるactive phaseとして公開して非待機enqueueする。この間にawaitを挟まない。既存の手入力mutexが必要な場合はenqueueまでの短い範囲に限る。公開前に受理した手入力は世代不一致で検出し、公開後の手入力は `enqueue_manual` が同じphase gateを失効させることで実書き込みと順序づける。PTY writerのcallbackでは世代のatomic値だけを照合する。

予約確認と取消に既存の `active_prompt` と `revoke_prompt` がそのまま使えるよう、試行全体のgateも同じ型にする。新しい同期メソッドはこの起動経路で使用する。[既存の予約失効](../../../crates/server/src/runtime/panes/hub.rs) [手入力の書き込みと失効](../../../crates/pty/src/linux/mod.rs)

## 段間と受領結果

- 最初に有界workerで所有rootだけが前面にいることを採取し、shellの像と作業ディレクトリを保持する。エンジンを解決し、引用後の上限を確認してからCtrl+Cを追跡書き込みする。各物理書き込みの直前にも同じshell・前面を確認する。[OS証拠とlauncher](research.md)
- 第一段の全書込から200ms以上空ける。所有者が中断後の出力を取り込み、静穏時の新しい出力stampを採る。同じroot像・作業ディレクトリ・前面を再採取し、launcherを再検証する。第一段前のstampは第二段に持ち越さない。第二段を実際に書く直前にも出力・実体・権限・世代を照合する。
- 第一段の受領結果を確定した後で第二段を準備する。第二段の拒否・期限・受領喪失時も、判明している第一段の結果は返信処理まで保持する。受理前に第二段を中止した場合は `interrupt=written(1)` と `command=unwritten` を区別する。段の受理後は `PendingInput` の確定したprefixを使い、確証を得られなかった段は `unknown` とする。試行終了時に予約を失効し、再送は行わない。

## WS期限を越える受領結果の所有

Startの試行とWS completionが共有する小さい段別結果状態を置く。段が受付され得る時点をenqueue前に記録し、確定結果は実write callbackのロック外で記録する。既存の外側timeoutが試行futureをdropしても、この状態をcompletionが保持する。サーバー期限時はmasterを失効後にsnapshotし、既知の第一段は保持、未受付が確実な段はunwritten、受付を否定できず受領がない段はunknownで返す。状態lockを保持してInputGateやBindingScopeへ入らない。通信自体の喪失でCLIが受領証を得られない場合は別にunknownとなる。汎用操作ledgerは新設せず、この二段の結果だけを扱う。

## tasks への申し送り

- T1で型・通常WS・Hub予約・PTY二段とCLI準備確認を結線する。限定試験で各段の取消順序、手入力、二段目の抑止と保持された第一段結果を確認し、共有入力とforkの影響箇所を点検する。独立taskcheckは予約の寿命・lock順・実書き込みと受領結果の境界を対象とする。
- T2で隔離実PTYを使う正式smokeと利用手順を揃える。crossは入口・fixture・手順を照合し、正式結合はコミット済み別worktreeで一回行う。
