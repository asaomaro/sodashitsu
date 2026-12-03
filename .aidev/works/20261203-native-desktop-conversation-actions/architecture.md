# 構造設計: ネイティブ会話からの専用エージェント操作

## アーキテクチャ概要

GTKの専用会話は通常管理WSを使う。サーバーは端末別の操作受付と結果照会を持ち、対象の確定は既存のトポロジー所有者、起動・書き込み・停止は既存の実行所有者に委ねる。保存済みの対応、実行中のactor、操作結果は寿命が異なるため、それぞれの所有者で管理する。 [操作仕様](design.md)

## コンポーネントと責務

| 場所 | 責務 |
| --- | --- |
| `protocol/src/desktop_conversation.rs` | 専用のget/change/receiptと、正規UUID・本文・サイズを検証する型を共有する。永続化形式、認証状態、PTYハンドルはここに置かない。 |
| `server/src/runtime/desktop_conversation.rs` とWSの専用分岐 | WS入口で実ソケットのloopback、通常の管理セッションと接続を照合する。runtime側が起動世代、未使用操作票、受理した要求の指紋と結果、枠を所有し、問い合わせに答える。 |
| `server/src/runtime/panes/desktop_conversation.rs` | `Source` の保存済み対応とHubの現在runを照合する。元runの生存・回収状況、起動直後のプロセス証拠と固定actorを扱い、既存の観測・入力・停止へ接続する。 |
| `domain/src/lib.rs::SessionDocument` と `runtime/storage.rs::StateFiles` | private bindingの保存と復元。保存比較にも含め、公開 `Snapshot` と公開serdeの形を維持する。 |
| `pty/src/linux` の専用native起動 | fork前のELF FDと、supervisorへ子を渡す前のroot birth/imageを保持する。既存ProcessImageの純比較を提供し、通常PTYはopt-inしない。 |
| `operator_requests.rs::OperatorLaunch::Desktop` | 起動種別・専用作業ディレクトリ・受付の現在性を既存 `operator_jobs.rs::execute` へ供給する。起動結果は共通の取り付けまたは回収が終わった時点でruntime側へ返す。 |
| `desktop-assistant/src/conversation.rs` とGTK会話窓 | 専用モードはTokio側が状態取得、受理結果の追跡、表示世代を管理し、GTK側が編集版・明示操作・フォーカスを持つ。固定runモードは従来の `follow` で閲覧し、両モードで既存の会話取得と `Transcript` を使う。 |

## インターフェースとデータの所在

- 保存済み対応は端末UUID、revision、engine、予約時の `Location` を持つ。通常編集と専用予約は `panes/hub.rs::State::publish_domain` に合流させ、通常編集では期待文書の対応を継承し、専用予約では対象行を更新する。保存後に同じ文書を `Source` へ公開する。移動・削除時も元の座標を保持するため、元runの生存確認と送信・停止可能な配置の判定を分けられる。
- 起動の作業ディレクトリは固定のサーバー管理下サブディレクトリと端末UUIDから選ぶ。`operator_requests/machine.rs::WorkingDirectory` と同じ `StateFiles::checked_parent` と `ParentDir` の方式で私用ディレクトリを開き、所有者・権限・物理同一性を起動前に確かめる。リモート担当のMCP、設定編集、音声はこの経路に持ち込まない。
- 受理後の処理はruntimeの操作票を保持し、起動・入力・停止の既存完了を同じ票へ書き戻す。WSは受付を返した後に票の状態を読み取る。保存済み対応と異なり、プロセス証拠、固定actor、操作票はそのサーバー起動中にだけ存在する。

## 操作と回収の流れ

```mermaid
sequenceDiagram
    participant GTK as GTK会話ワーカー
    participant WS as 専用WS受付・結果
    participant Hub as ペインHub
    participant Owner as 起動／PTY所有者
    GTK->>WS: 対象の取得と明示変更
    WS->>Hub: 現在の対象と操作票
    Hub->>Owner: 起動・送信・停止の既存処理
    WS-->>GTK: 受付
    Owner-->>WS: 確定結果または結果不明
    GTK->>WS: 操作票を照会
    WS-->>GTK: 現在の結果
```

- 開始の予約はHub内で現行revisionと旧runの回収状態を検査し、専用トポロジーと対応を一度に保存する。起動取り付け後の実プロセス証拠と初回の前面観測でactorを固定し、変更要求ごとに配置・run・actorと現在の接続を検査する。送信は専用のprotected text権限へ渡し、停止は既存の停止回収へ渡す。
- 接続の消失やログアウトで受付前の権限と未実行の入力を失効させる。開始の確定境界を越えた子の取り付けまたは回収、停止を始めた子の終了、実施済み入力の結果は、WSの待機が消えても所有者が決着させる。サーバー終了時は新規受付を閉じ、既存のruntime停止に決着待ちを組み込む。
- GTKは再接続時に対象と操作票を照会し、再取得した対象と一致する表示だけを適用する。起動世代が変わると旧票の結果は不明になり得る。保存済み対応の読込みは新たな起動の契機にしない。

## 設計判断とtasksへの申し送り

- 予約と対応の保存経路を一つにすることで、公開トポロジーと保存上の起動先が別々に確定する状況を避ける。操作票の所有をWSから外すことで、応答消失とPTYの実行結果を別々に扱える。
- サーバー契約・所有、GTKと会話クライアント、実サーバー・GTK・PTYの結合検証の順で分ける。サーバー側の保存・資格失効・確定後の結果回収を独立点検し、結合では既存固定run閲覧と通常PTYも観測する。 [受け入れ基準](design.md#受け入れ基準との対応)
