# 構造設計 · 通常 TUI の接続先選択

## アーキテクチャ概要

一覧・復帰・切断中の操作を、通常 workspace tab の既存 Viewer と同じ TTY の入力ループに置く。TUI の接続層は選択・描画から独立して A の資格と遠隔経路を検査する。遠隔の WS と HTTP status に同じ binding を使うため、同じ pane/run UUID を持つ A/B でも問い合わせと入力が混線しない。候補失敗と稼働中の B の切断の遷移は [設計判断 D3](decisions.md#d3--候補の失敗と表示中の接続の失敗を分ける) に従う。

```mermaid
flowchart LR
  T["既存 Terminal / TTY"] --> V["通常 tab の選択状態"]
  V --> X["既存 Viewer / 投影・ACK"]
  V --> C["TUI connection / machine"]
  X --> C
  C --> L["management-client / 型付き upgrade"]
  C --> A["A private Unix / catalog・open・scoped status"]
  L --> A
  A --> B["既存 SSH 中継 → B"]
```

## モジュールと編集範囲

| タスク | 所有ファイルと責務 |
| --- | --- |
| T1 接続契約 | `crates/management-client/src/loopback.rs` の upgrade と同モジュール内テスト。 `crates/tui/src/connection.rs`、`connection/machine.rs`（追加）、`connection/tab.rs` で認証済み機器 API、binding、選択と再接続の証明、WS と status、同モジュール内テストを提供する。現行 capability 定義を参照する直接依存が必要なら `crates/tui/Cargo.toml` と lockfile の該当項目を T1 が扱う。 |
| T2 操作と表示 | `crates/tui/src/view.rs`、`view/tab.rs`、`view/tab/machine.rs`（追加）、`screen.rs`、`input.rs`、`interactive.rs` とそのモジュール内テスト。通常 workspace tab への入口から一覧、復帰、切断、入力解禁と補助操作の拒否を結線する。 |
| T3 結合検証 | `scripts/smoke_terminal_machine_selection.py`（追加）とこの work の結合証跡、`docs/tui.md`。通常起動する隔離 A/B と実 OpenSSH・外側 TTY・ペイン PTY のセットアップ、観測、回収を所有する。 |

## T1 から T2 への契約

以下の型と操作を実装着手前に合わせる。記載の型は Rust の内部型で、JSON schema を追加するものではない。

```rust
// management-client::loopback
#[derive(Clone, Copy)]
struct MachineRoute { scope_id: Uuid, physical_connection_id: Uuid }
fn MachineRoute::new(scope_id: Uuid, physical_connection_id: Uuid) -> Result<Self, Error>;
async fn Loopback::open_machine_via<S>(self, session: &str, route: MachineRoute,
    connecting: impl Future<Output = Result<S, Error>>) -> Result<WebSocket, MachineUpgradeError>;
enum MachineUpgradeError { Connection(Error), Changed, Unavailable }

// tui::connection::machine
#[derive(Clone, Copy)]
struct MachineRealm {
    runtime_id: Uuid, machine_id: Uuid, profile_generation: Uuid,
    peer_instance_id: Uuid, scope_id: Uuid,
}
#[derive(Clone, Copy)]
struct RemoteCapabilities { workspace: bool, terminal: bool }
#[derive(Clone, Copy)]
struct RemoteBinding { realm: MachineRealm, route: MachineRoute, capabilities: RemoteCapabilities }
struct MachineCatalog { runtime_id: Uuid, revision: Uuid, rows: Vec<MachineRow> }
struct MachineRow { machine_id: Uuid, label: String, enabled: bool, status: MachineStatus,
    profile_generation: Uuid, link: Option<MachineLink> }
struct MachineLink { peer_instance_id: Uuid, physical_connection_id: Uuid }
struct OnlineMachine { runtime_id: Uuid, machine_id: Uuid, profile_generation: Uuid, link: MachineLink }
fn MachineCatalog::online(&self, machine_id: Uuid) -> Option<OnlineMachine>;

async fn Endpoint::machine_catalog(&self, session: &str) -> Result<MachineCatalog, Error>;
async fn Endpoint::open_machine(&self, session: &str, expected: OnlineMachine)
    -> Result<RemoteBinding, Error>;
fn Endpoint::scoped(self, binding: RemoteBinding) -> Result<Endpoint, Error>;

// tui::connection::tab
struct PaneChoices { selection: TabSelection, rows: Vec<PaneChoice> }
struct PaneChoice { pane_id: Uuid, target: Option<Target> }
struct TabRestore { selection: TabSelection, targets: Vec<Target>, active: Option<Target> }

async fn Endpoint::read_selection_state(&self, session: &str) -> Result<SessionDocument, Error>;
async fn Endpoint::pane_choices(&self, session: &str, state: &SessionDocument, tab: TabScope)
    -> Result<PaneChoices, Error>;
async fn Endpoint::connect_selected_tab(&self, session: &str, expected: &TabSelection,
    target: Target) -> Result<TabConnection, Error>;
async fn Endpoint::connect_restored_tab(&self, session: &str, expected: &TabRestore)
    -> Result<TabConnection, Error>;
fn TabConnection::restore_proof(&self, active: Option<Target>) -> TabRestore;
fn TabConnection::verify_restore(&self, expected: &TabRestore) -> Result<(), Error>;
```

- `open_machine` の入力は catalog で enabled/online と判定できた行からだけ作る。scope 応答を runtime/機器/世代/peer/物理接続に照合する。T2 は新規確定時に候補を得た binding、復旧時に元の realm を最新 catalog と open で照合する。後者だけ物理 ID 更新を許容する。B が WS welcome で発行する ID は `TabConnection` が所有し、`Target` の pane/run、request ID、購読と projection sequence はその WS の内側で照合する。候補・入力の遅延結果には別途 Viewer 内の選択世代を結ぶ。
- `scoped` は通常の private Unix Endpoint から、同じ A の socket を使う遠隔 Endpoint を作る。遠隔 Endpoint は private helper に渡す local の枠から分離する。通常 HTTP 送信経路を遠隔 Endpoint から呼ぶ場合は送信前に拒否する。機器 API は A の Endpoint だけ、B の WS/status は組になった binding だけで開く。A の cookie は A まで届ける。WS upgrade と新規 HTTP の driver は呼出し future が所有し、待機の取消・期限で socket/未読 body を drop する。
- `TabSelection`、`Target`、state/status parser と既存の購読生成・照合を再利用する。`pane_choices` は選択タブの terminal を最大 64 件とし、停止中の pane は `target: None`、binding や通信の失敗は操作エラーにする。`connect_selected_tab` は最新 state で selection と稼働 target を再照合し、選択 pane を初期 focus にする。 `TabRestore` は接続を持たず、既存の `verify_reconnected` と同じ選択構造・全購読を照合する。 `active` がある場合はその target も必須とする。既存の正規 UUID・JSON デコードと capability 一覧を使う。CLI バイナリ専用の catalog/scope DTO は現行 wire 形の参照先とし、TUI の DTO には必要な項目だけ保持する。
- 待機ごとの 10 秒、初回描画の 20 秒、復旧全体の 12 秒と payload・queue・画像予算は [設計の上限](design.md#エラー処理と上限) の通り。通信・失効・候補変更など、結果の分類を Viewer に渡す。ログと見出しは分類と表示用 label を使う。

## T2 の所有と遷移

### T1 のエラー分類と値の所有

既存 `connection::Error` に `MachineChanged`（catalog/open/binding の照合不一致・中継409）、`MachineUnavailable`（既知の中継503など一時的利用不能）、`RemoteUnsupported`（必要な capability 不足・遠隔からの private helper 呼出し）を足す。401/403は既存 `Unauthorized`、不正shapeや上限は `Protocol`、I/O・通信期限は `Transport`、pane/run・tabの不一致は既存 `PaneUnavailable` / `TabUnavailable`、送った入力の結果不明は `InputUnknown`。T1 は機器API・scoped status・選択/復帰の照合でこの区別を維持する。

T2 が自動復旧を開始できるのは、表示中 B の I/O が落ち着いた `Transport` 切断だけ。開始済みの復旧内だけ `Transport` / `MachineUnavailable` を12秒の残り枠で再試行できる。他の分類、および一覧開始前から Disconnected だった状態には自動復旧しない。候補取得の失敗は分類にかかわらず候補を棄却して保存した元状態へ戻す。再選択を利用者が確定した場合は新しい候補として扱う。

`MachineRoute` / `MachineRealm` / `RemoteBinding` は検証済み UUID と capability の真偽値だけを持つ Copy 値とし、既存 `Endpoint` の Copy を維持する。capability のワイヤ配列を検証した後、必要な workspace/terminal の結果だけ保持し、他の補助機能を有効にする根拠にしない。ソケットや資格の寿命はこれらの値が所有しない。

通常起動の `view::run_workspace_tab` から private A の場合に選択を有効にする。上位の `view.rs` が現在の Terminal の enter/restore を一度だけ所有し、`view/tab/machine.rs` が一覧・取付け・切断を管理する。既存 Viewer は有効な `TabConnection` がある区間の描画と入出力を持つ。切断表示に古い socket を必要としない。選択画面と Viewer の両方が同じ外側 Terminal の入力を読む期間を作らない。A Endpoint と session は起動時の値を用い、資格 lease の寿命は `launch.rs::open` の呼出し側にある。

- **保持する情報。** `MachineDestination` は `Local` または `Remote { label, binding }`。元の画面を復帰する際は宛先と `TabRestore` を保持する。last local はタブと、表示上の focus/run があればその `Target`、選択可能な稼働 run が無ければ空タブの印を持つ。稼働 run があって未選択の場合は復帰時に明示選択を求める。リスト段にはカーソル、選択中の一つの state と候補だけを持つ。
- **一覧から候補。** `Ctrl+B m` で Viewer のキー・paste を即時停止し、一覧に入力所有を渡す。一覧は一段につき問い合わせ一つ。Esc と `Ctrl+B q` は初回描画待ちを含めて処理する。一覧開始時の状態を Live（TabRestore と投影の存否）または Disconnected（元の理由と宛先証明）として保存する。Esc、期限、失効または照合失敗では候補のみを drop する。元が Disconnected ならその同じ切断表示へ戻し、取消を理由に再接続しない。元が Live なら同じ宛先・run の復帰を検査する。旧 WS または旧投影・ACK が利用できなければ、その WS が開いていても旧接続を閉じて再検証・再購読し、新しい投影の全描画・ACK 後に復帰する。これにも失敗した場合にだけ元の名の切断を示す。
- **候補から表示。** 初回描画まで候補と元の情報を別に持つ。投影を交換する前に旧入力 queue/request・decoder modes・外側 backlog、clipboard job・遅延結果、画像、投影・ACK、focus/質問/待機など補助状態を解除する。サーバーが既に受けた処理の結果を取消済みと推定しない。旧投影を解除した時点で Live の投影存否を false にし、候補の初回書き込み・ACK が失敗または取り消された場合も上記の再取付けを必須とする。旧画像や旧 ACK の証明だけで入力を戻さない。新規購読の完全な TTY 書き込みと ACK を確認して入力所有を移す。遠隔のタブ内 focus は描画済み pane 間の表示操作。remote action gate を helper 前に置き、private focus 保存や画像貼付けを含む補助操作はここで終了する。
- **遠隔切断から復帰。** 稼働 B が失効すれば画面の表示名と宛先証明を残して socket と画像を解放する。落ち着いた transport 切断だけ、同一 realm/選択構造/全 pane/run の新購読を 12 秒以内に試す。不一致や失敗は B 名付き切断のまま一覧と退出を受ける。明示的な「手元」は A の保存 run が有効ならそれを再購読し、以前から今も空なら同じタブを入力不可で出す。run 交代、空タブへの新 run、タブ消滅では A の作業先を明示的に選び直す。

## tasks への申し送り

実GUIで追加した退出の補正（D8）は、T2の通常入口にある `crates/server/src/bin/soda.rs::report_terminal_exit` で行う。Terminalの画面・termiosを復元した後、対話TTYの通常Quit/Signalに汎用成功メッセージを重ねず、エラー・非TTY診断・他の退出理由は維持する。保存や接続経路の変更はない。

- `connect_restored_tab` は、候補取消後の再取付けと明示的な「手元」の両方に使う。現行 `connect_tab` の Exact 取得（require_run=false）と `verify_restore` を再利用し、保存した全ターゲット・構成を照合する。手元で `active=None` かつ保存時と現在とも稼働ターゲットがゼロなら、同じ空タブを入力不可で返せる。新しい run を選んだり作ったりしない。それ以外の active 不在・不一致は明示選択へ戻す。
- 一覧中に元の B の `Unauthorized` / `MachineChanged` / `Protocol` / `InputUnknown`、run/構成不一致や復旧枠の失敗を観測した場合は、保存元状態をその理由の `Disconnected` へ更新する。この観測は一覧開始時の Live 記録より優先し、候補取消や候補による旧投影の解除を理由に B を再接続しない。旧元が依然有効で、候補を描くためだけに旧投影を解体した場合の再取付けとは区別する。利用者が接続先と run を明示的に確定した新候補だけが、この切断状態から新しい作業を開始できる。

1. T1 と T2 は上記契約で準備し、ファイルの所有を分ける。契約を変える場合は主担当が両方に反映してから結線する。T1 は scope と transport 所有、T2 は TTY・pane/run・描画・補助状態の所有について独立 taskcheck を掛ける。
2. T3 は T1/T2 の完了前に fixture を準備できる。実 OpenSSH と各 PTY の入力・出力を捕捉し、同じ UUID でも A/B の nonce と run 記録を区別する。通常起動と AC の各観測は、全ソース固定後に主担当が既存 target で一度作る `--release --locked` の候補を使う。候補が確定するまで各実装担当は Cargo を実行しない。
3. 固定候補でタスクに対応する検証と独立点検を行い、合格した編集範囲をタスク順にローカルコミットする。コミット済み別 worktree で通常起動を確認し、独立 cross と新しいコンテキストの最終レビューを行う。修正差分は再レビューする。
