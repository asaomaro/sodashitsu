# 構造設計 · 通常 TUI のワークスペース管理

## コンポーネントと責務

- private HTTP は `manage-workspace` の要求・応答の検証と、既存の session・Origin・接続 grant の受け渡しを担う。actor の受付後は actor が操作を所有し、HTTP 応答の受け手が切断しても処理を継続する。
- pane actor は表示証明と grant を照合し、全配下の保存構成と runtime slot が揃う場所で確認情報を生成する。確定時は同じ actor メッセージ内で再計算、比較、編集計画、適用開始までを扱う。
- domain は `AddWorkspace`・`RenameWorkspace`・`CloseWorkspace` の保存構成と added/removed を純粋に計画する。topology は保護、spawn、停止と回収、保存・公開、slot 更新、rollback を担う。
- TUI は確認内容を表示し、利用者の確定と入力所有を管理する。結果と最新の管理 snapshot、実際に開いた表示接続を照合して、描画と ACK が済んだ接続へ入力を戻す。[設計](design.md) [調査 F4〜F11](research.md#事実)

## producer と consumer の契約

- digest は actor の内部型を固定フィールド順の `serde_json` で符号化し、ワークスペース管理専用タグに続けて既存 `sha2` の SHA-256 に渡す。型は対象 workspace の全保存内容を保存順のまま持ち、写像に順序がなければキー順で符号化する。各 pane の slot 不在または run UUID と稼働状態の列は pane UUID 順とする。グローバルフォーカスの None と全 workspace 数を含め、出力と時刻は含めない。digest は一時的な比較値で、各要求の grant と `TabFocus` は個別に照合する。
- `inspect` は正当な `TabFocus` と grant がある場合に読み取りだけを行い、`context` に digest、label、配下数、最後の一件か、保存 cwd/shell を返す。cwd と shell は両キー必須で、正当な対象に起動設定がない場合は両方 null。終了結果の focus も必須 nullable とする。空 variant を含む shape、HTTP status、期待する操作を厳密に照合する。[設計の wire 契約](design.md#インターフェースとデータ構造)
- TUI は確認に表示した digest を接続世代と操作に結び付け、確定操作を一回送る。送信後は submitted とし、自身の state_changed が先着しても結果分類を続ける。接続先が変わった後の応答では表示を変更せず、結果不明とする。読み取りは再取得できる。更新の自動再送は行わない。
- 適用前は型付き拒否、適用進入後は原則結果不明とする。作成時の `SpawnFailed` は rollback 完了が確定した場合に限り起動拒否になる。境界を共有する既存の表示証明 validator と適用前・適用後のエラー分類をタブ管理から最小限再利用する。既存タブ wire は維持する。

- 通常表示の workspace label は domain の保存内容。T1 の topology が保存/公開し、既存の管理 WS の初期 state_read と state_changed に載る。T2 の TabConnection はその workspace.label を保持し、label 単独更新も MetadataChanged として見出しを再描画する。inspect の label は開いた確認内容専用で、通常表示の購読メタデータを置き換える経路ではない。label は layout/run proof から除外し、管理 context digest には含める。

## 確認から入力再開まで

```mermaid
sequenceDiagram
    participant T as 通常 TUI
    participant H as private HTTP
    participant A as pane actor
    participant D as domain
    participant P as topology
    T->>T: 保留入力を破棄し、inspect前に端末入力を停止
    T->>H: inspect と TabFocus
    H->>A: grant と表示証明
    A->>A: proof 照合・構成と全 slot の読取り
    A-->>T: context と digest を HTTP 経由で返す
    Note over T: 確認画面（入力所有を継続）
    T->>H: 確定操作を一回送信
    H->>A: grant・TabFocus・表示済み digest
    A->>A: 現在の proof と digest を再照合
    A->>D: 編集計画
    D-->>A: Change
    A->>P: 適用・保存・公開
    P-->>A: 適用報告
    A-->>T: 分類済み結果を HTTP 経由で返す
    T->>T: 最新 snapshot と表示接続の focus・run・layout を照合
    alt 最新対象の証明が成立
        T->>T: 描画・ACK 完了後に通常入力を再開
    else 証明不成立・安全な表示接続を確立できない
        T->>T: 現在のUUIDを案内し端末を復元して退出
    end
```

- 子 workspace を開いた時点で元の `TabRestore` を子 workspace に結び付ける。同じ workspace 内のタブ移動と改名では保持し、手動で別 workspace・機器・固定対象へ表示を移したときに破棄する。閉じた子の所有と `was_focused`、応答と最新 snapshot の focus、元の run と layout が揃って復帰する。照合不能時は設計の安全終了へ進み、追加の focus 保存と最後の終了後の自動生成は行わない。
- 背景 run を含む確認の権威を actor に置くことで、保存 domain と runtime の間で別々の時点を扱う競合を避ける。TUI 側の共通化は既存の draft・描画・入力所有の部品に絞り、タブ用とワークスペース用の操作フローで同じ処理を重ねない。[設計の復帰条件](design.md#完了後の描画と復帰)

## タスク境界

| タスク | ファイル所有と結合点 | 検証責任 |
| --- | --- | --- |
| T1 · 確認と更新 | domain、private HTTP・actor・topology、共有 `crates/protocol/src/local_tui.rs`。T2 はこの wire 型を使用し、定義の追加は T1 が所有する。 | domain 差分、厳密な wire、全配下の競合・保護・grant・適用報告を検証。独立 taskcheck。 |
| T2 · 確認から作業復帰 | `crates/tui` の接続、画面、入力。共有のタブ表示・操作部品の変更も T2 が所有する。 | submitted と接続世代、メタデータ再描画、復帰候補、バッチ境界、ACK 前の入力遮断を検証。独立 taskcheck。 |
| T3 · 通常入口の受入 | 実 PTY fixture と `docs/tui.md`。T1/T2 が揃った候補を既存の通常入口から動かす。 | 両通常入口、全子 PID 回収・元 run の入力、再起動、切断と応答喪失、最後の終了、固定・遠隔の実動作を観測。cross と独立最終レビュー。 |
