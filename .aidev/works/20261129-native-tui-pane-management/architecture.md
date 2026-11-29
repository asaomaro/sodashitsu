# 構造設計 — 通常TUIのペイン改名・終了

## アーキテクチャ概要

[design.md](design.md) の契約を、既存のローカルTUI接続、pane actor、投影と入力の経路に載せる。actorが変更前の状態と計画済みの変更後状態を証明し、TUIが実表示との照合と入力再開を所有する。保存・公開・PTY回収は既存domain Editの適用経路で完結する。

## コンポーネント / モジュール

| 担当 | 責務と依存 |
|---|---|
| `protocol/local_tui.rs` | private HTTPの要求・応答、証明と明示nullable値の型を定義する。サーバーとTUIが同じ型を使う。 |
| `runtime/http.rs` と `http/pane_management.rs` | private Linuxルーターで本文上限、Origin/Host/session、接続grantを適用し、型付き要求をactorへ渡す。HTTP状態と失敗codeの対応を保つ。 |
| `runtime/panes/{mod,hub,pane_management}.rs` | `validate_management_focus` とslot/保存構成を突き合わせ、context・証明・結果を作る。更新時の再照合と `verify` の現在状態照合も同じactorが行う。 |
| `runtime/panes/topology.rs` とdomain | `plan_edit` が `RenamePane` / `ClosePane` の差分とapp/viewの保護を扱い、 `apply_change_report` が停止・回収・保存・公開を行う。 |
| `tui/connection/{pane_management,tab}.rs` | 上限内の応答を分類し、最新 `state_read` と候補接続を取得する。 `TabConnection` はpaneの明示名を表示用メタデータとして保持する。 |
| `tui/{input,interactive,view}.rs` と `view/tab{.rs,/pane_management.rs}` | read境界、管理画面、確認、候補表示、最終照合後の入力解放を扱う。遠隔・固定scopeはnoticeを描画し、同じreadの通常入力を処理する。 |

## インターフェース / データモデル

- **TUI → HTTP → actor**。表示から採った `TabFocus` に選択pane、layout、可視runを載せる。選択paneと保存global focusは別に追跡する。closeの `OriginHints` は現在の子scopeに対応するtab/workspaceの両欄を持つ。 `none` は対応するReturnなし、 `blocked` は既存Returnの証明不足、 `proof` は元scope/layout/選択/可視runの証明。actorは計画済みの親削除に対応する欄を選び、 `blocked` または古い `proof` で別候補に進まない。
- **actor → HTTP → TUI**。inspectの `before` は元表示、 `ClosePlan.after` は計画した構成と変更前から存続するrunの組。両者でsourceと予定の行き先を並べた固定の観測scope集合 `observed_scope_ids` を共有する。これは消失後もsourceのIDを残す。別に各時点の実在workspace ID集合をhashへ含め、こちらは削除によって変化する。指定した各workspaceの全構成または不在、global focus、workspace ID集合と、非可視を含むslot/run/activeを決定的にhash化する。ID集合はUUIDの16byte順、slotとrun集合はpane IDの16byte順。停止時の可視run集合は空。
- **ラベルと更新digest**。witnessのhash入力では対象の明示名をnullに置く。旧明示名、対象、操作種別、closeの両hintと予定を更新用digestに束縛する。TUIも新入力のサイズ・制御文字を検査してtrim後の空をnullとし、更新送信前に正規化済み要求名を操作中の値として保持する。actorは独立に生入力のサイズ・NUL・制御文字をtrim前に検査し、同じtrim/null規則を適用する。結果不明時のLabelCheckには保持した要求名を使い、成功時も応答名との一致を確認する。 `LabelCheck.equals` は既存値をそのまま比較できる。表示では明示名の変更だけでlayoutやrunの証明を変えない。
- **TUI → actorの読み取り照合**。 `verify` はinspect由来のwitnessと `LabelCheck` を現在状態に照合する。renameの成功・不明では同じ構成と正規化後の要求名、取消・確実な拒否では同じ構成と未加工の旧名、closeの成功・不明では計画済みafterと対象消失を使う。候補接続のrunを証明へ書き戻す経路は設けない。

## 処理フロー / シーケンス

```mermaid
sequenceDiagram
    participant T as TUI
    participant H as private HTTP
    participant A as pane actor
    participant P as 既存の投影と入力
    T->>T: 元表示を記録し管理入力へ切替
    T->>H: inspect
    H->>A: 要求と接続grant
    A-->>H: context、before、closeの予定
    H-->>T: 型付き応答
    opt 確定した場合
        T->>H: renameまたはcloseを一回送信
        H->>A: 再照合し適用
        A-->>H: 更新結果
        H-->>T: 応答が届けば分類
    end
    T->>T: 最新stateと接続を期待状態と照合
    T->>H: 接続grantで期待状態をverify
    opt 証明済みの表示候補がある場合
        T->>P: 候補の再描画・投影ACK
        T->>H: 最終verify
        T->>P: 照合成功後にfresh入力を解放
    end
```

図はcontextを取得した経路。確定後に応答が届かなければ、結果不明として予定済みの状態を照合する。候補がなくても、Targetを要求しない `Endpoint::read_tab_state` の認証済みWSを開いたまま、その接続IDで `verify` する。最後のworkspaceなら `workspace_count=0` と、計画済みafterと照合時の最新stateの実在workspace ID集合が空であることを確認して自然終了する（beforeには削除前のworkspaceが存在する）。固定の `observed_scope_ids` 自体を空にはしない。appだけが残る場合などは対象消失と計画済みの非空状態を確認して安全終了する。状態を証明できない場合は現在IDまたは取得不能を案内し、外側TTYを復元する。

## 設計判断と所有範囲

- actorが受付済みjobを所有し、HTTPの待機終了とは独立に処理を完結する。grantは受付と適用前に確認し、適用開始後の効果を否定できない場合は結果不明とする。TUIは更新を再送しない。witnessは操作中の値として受け渡し、サーバー側の照会台帳や永続化、バックグラウンドの追跡処理を必要としない。
- `Viewer` が `pane_management_pending` を保持し、 `resume_input` は管理中の既存描画経路からも入力を開かない。投影・ACK、接続世代、最終verifyを確認してから解除し、それ以前の保留byteと貼り付けの続きは捨てる。D7のcontext前例外は更新送信ゼロに限る。旧 `TabRestore`、最新stateと候補接続、開始global focus、元Targetの投影とACKが揃ったときに元表示へ復帰する。
- ReturnはViewerの子tab/子workspaceに紐付けたまま同scopeの操作で保持し、親削除で使った証明を消費する。別scopeへの切替では既存の規則で破棄する。計画上のglobal focusは別に照合するので、復帰のための追加focus保存は発行しない。
- F17 / D6のHTTP境界は小さな上限指定付き読取りhelperを共有し、通常statusの8 KiBとprivate workspace/paneの128 KiBを呼出側で選ぶ。本文待ちと受付後のhandler待ちが同じ504になり得るため、pane/tab/workspaceの更新は504を結果不明へ揃える。

## tasks への申し送り

1. **契約・actor**。private bridgeとdomain fixtureで必須nullable、更新前の競合、親削除と保護、非可視run、受付後切断と結果分類を観測する。独立taskcheckを掛ける。
2. **TUI・復帰**。actorの期待値と候補接続、ACK前後の入力、Return、固定scopeの同read、長い正当なworkspace応答と上限超過、既存2分類器の504を検証する。D7の無送信時だけの例外、appのみ残る場合の安全終了、UUID整列を実装点検へ引き継ぐ。独立taskcheckを掛ける。
3. **実TTY・利用手順**。両通常入口、実SSHと固定scope、実PTY/PIDと完成VT、再起動後の保存状態、応答喪失とrun交代を隔離fixtureで観測する。既存の関連回帰と、コミット済み候補の別worktree smoke、cross、fresh finalで境界をまたぐ挙動を確認する。
