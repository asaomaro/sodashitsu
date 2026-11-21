# 構造 · 開発Webアプリの表示先

## コンポーネント

| 場所 | 責務 |
| --- | --- |
| `crates/protocol/src/web_preview.rs` | 現在runと表示先の型、登録・解除のWS、ペインソケットの一覧を有限に解釈する |
| `crates/server/src/runtime/panes/preview.rs` と `panes/hub.rs` | Hubで、候補と別の32件の表示許可を所有する。期限・接続・現在runで回収する |
| `crates/server/src/runtime/ws/preview.rs` と `ws/publication.rs` | 現在の認証資格を所有者へ渡し、同じ接続とrunの応答を物理送信まで照合する |
| `crates/server/src/runtime/pane_invocation/preview.rs` と `crates/sodactl/src` | 実行資格が示すpane/runの表示先IDだけを一覧にする |
| `web/src/components/WorkspaceSession.vue` と `web/src/client.ts` | 選択済みペインの許可パネル、現在WSに限った処理順・更新、ライフサイクルと表示 |

## 所有と寿命

`view_id` はVueが画面を開く単位で発番して元接続に結び付ける。Hubは `(connection_id,view_id)` と現在の対象から一つの許可を選び、利用者向け `viewer_id` を返す。UIの仮の状態とサーバーの許可を同じ値で扱わない。別WSで同じ画面識別子を選ぶことは元の資格を渡さない。指定した `expected_viewer` は自分の現在の許可にしか効かない。

Hub内の単一所有者で、32件の前回状態を確認してから更新または枠を採る。接続の取消watch・選択機器actor・現在runを照合する操作と、今回の登録・更新・解除の確定に使う認証ガードの取得を分ける。既存許可の生存確認は一覧・枠の回収用で、確定側の認証ロックを保持せず先に行う。新しい要求の確定は、元WSの接続資格と機器actor、対象runを `BindingScope::publish_run` で再照合し、保留中に閉じた要求を除いてから単一Hubの状態に取り込む。このガード内でも元接続の画面ID、期待する表示先IDとその期限を確認する。保護された `preview_watch` の返信には現在のrun、元接続と機器actorを使い、Bは既存muxの物理書込みへ同じ証明を持ち越す。

一覧はその時点の権限で現在ペインの表示先IDだけを返す。返したIDは候補の表示や解除を承認する資格を含まない。期限には単調時刻を使い、期限切れの状態は次の操作か一覧の前に回収する。待機している表示先がないときは追加の周期タイマーを動かさない。管理Origin確認は現在の通常WS入口が扱う。今回の表示許可にはOriginまたは行き先URLを入れない。

## シーケンス

```mermaid
sequenceDiagram
    participant U as 現在のVue端末
    participant A as 操作元Aの通常WSと機器中継
    participant HA as Aのpane Hub
    participant B as 選択機器Bの通常WS
    participant HB as Bのpane Hub
    participant P as Bの実ペインのCLI
    alt Aのペイン
        U->>A: 現在対象と画面IDで許可
        A->>HA: Aの接続とrunを照合して確定
        HA-->>A: Aの表示先ID
        A-->>U: Aのrunと元WSの資格で公開
    else 現在選択したBのペイン
        U->>A: Aの元WSと選択機器のscopeで要求
        A->>B: 現在のTerminalClientで中継
        B->>HB: Bの接続とrunを照合して確定
        HB-->>B: Bの表示先ID
        B-->>A: Bの元接続とrunを物理送信まで照合
        A-->>U: Aの元WSと選択scopeを再照合して公開
        P->>HB: Bのペイン内ソケットの資格で一覧
        HB-->>P: Bの同じrunの表示先ID
    end
```

登録・更新・解除を同じ復路に送る。画面終了では元の登録を送る順番を守り、失効した元WSの許可は一覧前に回収する。

## 試験の境界

候補の操作と表示許可の上限は別々に満杯にする。該当runの実CLI、同じホームの別pane、同じ画面UUIDを使う別WSと古い期待IDの拒否を確認する。90秒の容量試験はHubに渡す単調時刻を制御する。登録を実Chromiumで保留してからパネルを閉じ、解除が登録の後に届いて実CLI一覧から消えることを観察する。開いている画面は30秒で同じIDを使って更新し、閉じた画面と失効した画面は以後の自動登録がない。実SSH切断後は旧BのIDがBのCLI一覧から消え、旧scopeを拒否し、再接続・許可操作でBの別IDを返す。Aの表示先IDは同じ値を保つ。 [実装とfixture](research.md#実装アンカー)
