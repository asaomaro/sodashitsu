# 構造設計：既存 Vue と現行 Rust API の接続

## アーキテクチャ概要

既存 Vue の画面・操作を固定 TS `176b20258b2082fa92b70abebc07e08e3023caef` から採用する。ブラウザ起動点が現行 Web の `Client` を既存の接続・store・端末の境界に接続する。Rust サーバーは認証・ドメイン・保存・PTY とビルド済み Vue の配布を担う。採用元と切替の仕様は [design.md](design.md) を参照する。

```mermaid
flowchart LR
    Vue[既存 Vue・画面操作] -->|型付き操作| Port[操作ごとの現行 API 接続]
    Port --> Client[現行 Client]
    Client <-->|/api/v1| Server[Rust サーバー・PTY]
    Client -->|state・phase・通知| Store[StoreAdapter と画面用 store]
    Store --> Vue
    Client -->|render・inlineImages| Render[現行端末 renderer]
    Render --> Host[既存端末 host]
    Host -->|入力・リサイズ| Client
```

## コンポーネントと依存方向

|境界|責務と依存|
|---|---|
|既存 Vue の `App`、`ActionDispatcher`、機能別 controller|既存の画面、確認、操作後の選択、購読の可視条件を担う。ブラウザ起動点から注入した `ConnectionPort` と画面用 store を使う。|
|`ConnectionPort` を実装する現行 API 接続|`login/logout/connect`、`request<M>`、`sendInput` を現行 `Client` へ結ぶ。要求・結果の型変換は利用操作ごとに持つ。補助接続は必要な機能で接続先と許可の契約を定める。|
|現行 `web/src/client.ts::Client` と `protocol.ts`|`/api/v1` の認証・セッション、接続世代、wire の要求 ID と応答、通知を扱う。機能固有の受理・結果照会は現行クライアント側の該当処理を再利用する。|
|`StorePort`／`StoreAdapter` と既存 store|`Client` に渡す `Hooks` の `state(Document)` を `applySnapshot` 向けに投影し、`phase`・`status`・機能別 hook を接続表示・pane 状態・購読へ反映する。対応する差分は同じ store の `applyEvent` 側へ流す。|
|`TerminalRegistry`／`useTerminalSurface` と `web/src/terminal.ts`|既存端末 host が表示先、フォーカス、キー・IME・ポインターを扱う。現行 renderer が `render(snapshot, current)` と `inlineImages` を使い、有効な確定フレームを表示する。旧 `TerminalSinkPort` の OUTPUT/SNAPSHOT wire に変換する段は設けない。|

## インターフェースと状態の所有

- ドメインの UUID・順序・所属・保存済み設定・結果は Rust が所有する。`Client.state` と `statuses` および hooks がブラウザへの入力となり、既存 store は表示用の投影を保持する。選択・フォーカス・ドラッグ・設定の draft は Vue が所有する。
- 型付き操作は対象 UUID、必要な版・許可・run を現行 API に渡し、現行の要求 ID と結果を対応させる。送信前失敗・拒否・受理・確定・不明を必要な経路で区別する。結果追跡は画面寿命から独立し、応答を失った操作の自動再送を避ける。
- 接続世代と機器の識別は現行クライアントに揃える。画面への反映は現在の機器・接続・対象・必要な run に限定する。画面が外れた後も受理済み操作の結果記録を更新できるよう、結果追跡と UI 反映は別の寿命で扱う。

## 初回縦切りで確認する入出力

1. 既存ログイン画面から現行 `Client` で認証する。接続確立後に `state(Document)` を投影し、shell で workspace/tab/pane を選択できるようにする。
2. `terminal_begin`／`rows`／`commit` から確定した表示を現行 renderer で描く。非同期描画の完了まで `current` を引き継ぎ、表示先の再割当や接続失効後の描画を防ぐ。
3. 入力とリサイズを既存 host から現在の pane へ渡し、現行の接続・run・入力所有の制御を通す。フォーカス復帰は有効な表示先と描画の確定を確認する。非表示画面は寸法を保ち `inert` にする。
4. 切断・機器切替で旧購読と旧入力先を解除する。再接続時は最新 snapshot とフレームから復帰し、実 PTY の応答をブラウザで確認する。

## 設計判断と配布

- UI と表示制御の依存先を起動点で差し替えることで、既存 Vue の操作制御と現行 Rust の認証・所有・保存を共用できる。source build と配布物の出所は固定し、Node はフロントのビルド時に使う。旧 TS Web サーバー、旧 API fallback、旧 state・共有 tab の初回移行は製品経路から除く。
- 統合候補は経路ごとに実接続・保護・対象試験・画素比較を確認する。通常配布の切替は必要経路を揃えてから行う。切替済みの経路は現行 API の呼び出し先を保ち、不要になった旧 UI、試験と静的資産を整理する。
- WorkInspection と RegistrationEditor の採否は利用者判断待ち。既存画面の接続と切替は先行できる。

## Tasks への申し送り

- T1 は監査・採否・比較基準と参照ビルドの証拠を確定する。T2 は採用ソースのビルドを接続し、認証 → shell → 実端末 → 再接続を成立させる。
- T3 は編成・設定・モバイル・端末周辺、T4 はエージェントと作業管理、T5 は質問・通知・拡張・ファイル等、T6 は遠隔 Web/desktop を利用経路として扱う。各経路の作業時に要求・通知・状態・異常系の契約を具体化する。
- T7 は配布切替・片付け・対象 E2E と同条件画素比較の証跡を揃える。正式な結合確認と独立最終レビューは work を通して実施する。接続・所有・保存の変更は該当タスクの独立点検対象とする。
