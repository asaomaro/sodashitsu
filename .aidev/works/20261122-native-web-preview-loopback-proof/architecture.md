# 構造設計 · WebプレビューヘルパーのブラウザーPC確認

```mermaid
flowchart TD
  Caller[現在の接続・機器・表示先を確認する呼出し元] -->|接続と対象と親Origin| Probe[証明と待受を所有]
  Probe -->|公開locator| Caller
  Caller -->|公開のIDとloopback URL| Parent[管理Originの親ページ]
  Parent -->|隠しiframeを開く| Frame[ループバックiframe]
  Frame -->|完全一致のHostとGET /probe| Loopback[IPv4 HTTP待受]
  Loopback -->|nonceと制限付きCSPの固定画面| Frame
  Frame -->|許可した親へpostMessage| Parent
  Parent -->|windowとOriginとIDが一致した証明| Caller
  Caller -->|現行対象とIDとsecret| Probe
  Loopback -->|物理writeの間だけ現在を確認| State[期限・証明の共有状態]
  Probe -->|消費または停止| State
  State -->|発行の終了通知| Loopback
```

矢印は試験時と、後続の管理側を結線した場合の実行時の呼出し。今回の呼出し元は試験のRustプロセスと実ブラウザー用のfixture。ブラウザーが読むlocatorからはsecretが分からず、親が受け取った証明を照合の入力にだけ使う。待受Originは乱数Hostと実ポートから作る。親Originは発行元が確認した管理画面のOriginで、サーバー応答にはCSPとpostMessage宛先として使う。

## モジュールと型

- `protocol::web_preview`。既存のEndpointが持つループバックのauthorityを共用し、新しく公開locatorと正規32バイトのProofの型を提供する。`Locator` はID・Origin・URLを出す。 `Proof` は受け取ったJSONからのみ復号し、ログやlocatorに載せない。
- `preview-helper::probe`。操作接続UUID、機器経路、表示先UUID、親Originを一時待受に保持する。生成したIDとsecretを別の対象で使えないよう、一回の消費を共有状態で確定する。乱数と親Originの確認には既存Gatewayの部品を使う。明示停止で所有権を返すまで、試験と呼出し元から待受を扱える。
- HTTP待受タスク。IPv4の一時ポートを所有し、16個の接続枠、入力8KiBと5秒の読み取り、固定のGETを扱う。正しい要求でも、閉鎖を決めるのと同じ状態ロックを一回の `poll_write` の間だけ保持し、保持中に期限を読み、同じ区間で物理書込みを一回pollする。タスクが停止を受けたら最初に権限を閉じ、待受と全接続を終えて完了する。アプリへの転送は既存Gatewayの経路で扱う。
- 試験用プロセスとChromium。公開locatorだけを出力するRust入口はテストに含める。許可した親はiframeのsource、Origin、IDを照合する。別Originと誤Hostには別々の試験を使い、親画面や試験の出力にsecretの文字列を残さない。

## 状態の推移

発行時はLiveで、現在の接続・機器経路・表示先・親Origin・ID・secretを期限内にすべて照合して消費した場合か、停止・期限のいずれかでClosedに移る。16個の接続はLiveの間にだけ新規を受ける。誤った入力や接続枠超過で証明は消費されない。Closedに移った後、無効な証明の入力によってLiveへ戻る処理は無い。物理待受と接続をすべて回収した時点で待受のタスクが終了する。公開上の失効とこの物理終了を別の時点として観測する。

## タスクへつなぐ検証

- AC1。型を単独で検証し、ループバックHost・固定パス・要求境界を実ソケットで確認する。実Chromiumで許可親は正しいメッセージを一件取得し、別親は0件。観測用の試験プロセスを別worktreeで実行し、既存配布のゲートウェイも確認する。
- AC2。接続・機器経路・表示先・親Origin・ID・secretを別々に変えて消費を拒否する。正しい組での並行消費、30秒の等号、物理接続の17件目、8192と8193バイト、接続から5秒の等号を区別する。
- AC3。停止・所有の破棄・期限到達で、保持していたブラウザー役の接続を閉じて元ポートへの再接続を拒む。明示停止はその入口が待受と接続をjoinして戻る。所有をDropする試行では、試験管理役がその前に同じ待受タスクのJoinHandleを試験内で保持し、所有の破棄後に実接続の切断とタスク終了を確認する。期限到達も同じJoinHandleで観測する。
