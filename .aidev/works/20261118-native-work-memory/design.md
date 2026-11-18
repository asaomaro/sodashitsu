# 設計 — 固定先の作業メモ

## 利用契約

- 通常ログインは `POST /api/v1/work/memory` に厳密なJSONを渡す。全操作で `workspace_id`、`pane_id`、`run_id`、`binding_revision` の完全小文字UUIDを指定する。UUIDは実ペインと現在の固定から取得する。 `action` は `list`、`read`、`write`。read/write は `name` 必須。writeは `text` と `expected_version` 必須。 `expected_version: null` は作成、64桁小文字16進は同じ版からの更新。actionsごとの余分な欄・重複鍵を拒否する。送る本文と返すJSONは各2MiB、復号する平文は256KiB。許可される名前はASCIIの英数字で始まり、その後に英数字・点・下線・ハイフンが使える128バイト以内とする。末尾の点とWindows予約名を拒否する。（AC1、AC2、AC4）
- listは名前順のファイル一覧、readは名前・平文・SHA-256、writeは公開された名前・SHA-256を返す。SHA-256の応答欄を `content_version` とする。すべての成功応答には操作とversion 1、適用した固定revisionを含める。固定先の絶対パスと親会話IDは返さない。ブラウザによる再利用を避けるため `Cache-Control: no-store`。未作成の一覧は空、未作成のreadは404。固定の失効、本文版の不一致、非対応の実体、上限、確定結果不明は定形エラーを区別する。現行状態が変わると利用者が作業先を再確認するまで旧要求では再試行できない。（AC1、AC2、AC3、AC4）

## 現在性と物理ファイル

- 既存のwork binding所有者にメモ操作を明示したコマンドとして加える。read/list/writeすべてで既存の実Caller・runと親報告の証明を取り、公開前にも保つ。固定記録を同じ状態ディレクトリから読み、要求したrevision、source workspace、現行の親の種類と会話、target workspaceの設定世代と実体を比較する。保存単位は、現在の固定先Rootにある `.soda/agent-memory/<source-pane-uuid>/`。会話が変われば旧revisionでアクセスできず、同じペインとPJへ現行会話で明示的に固定して取得する。通常再起動では既存の作業先固定の再認識手順を使う。外向けの作業先照会を呼んで権限を組み直さない。（AC1、AC2、AC3）
- 既存と同じ物理識別を照合したRootのFDから、リテラルの `.soda`、`agent-memory`、ペインUUIDを一段ずつ開く。 `.soda` は現在の実行ユーザー所有でグループ・その他が書けない通常ディレクトリ。メモを保持する2段と通常ファイルは実行ユーザー所有の私用モード。メモは所有者から読み取れる通常ファイル・単一リンクとする。名前付きの非対応ファイル、ディレクトリを置き換えた場合、リンクは拒否する。列挙は201個を上限とし、200件を超えたり専用領域に対象外のエントリがある場合は失敗する。未作成状態は読取りで作らない。writeだけ不足した領域を0700で作る。中止時に空ディレクトリが残ることはある。（AC2、AC3、AC4）
- メモの全操作は同じownerの固定set/clearと同じ直列処理を使う。list/readは稼働中の一時領域を走査しない。作成の確定前は、その書込みが所有する一時ディレクトリのリテラル名だけを列挙から除き、実ファイル200件の上限を再検査する。writeで期待revisionと本文版を検査し、実体の親FDを保持して内容を同じ親の下に準備する。確定の直前に、固定記録、親ディレクトリの実体・権限、名前・上限、本文の現在版、run・現在親・資格・期限を再確認する。作成はCreateOnly、更新は既存の原子的な置換。内容が食い違うSodashitsu内の同時保存では片方だけを採用する。同一内容の更新は版を変えず、再書込みを行わない。同じOSユーザーが別プログラムでこの領域を同時に変更すると、変更を検出できても版比較とrenameを原子的に結ぶことはできない。（AC2、AC4）
- 同じ既存の5秒期限・4件の所有枠、切断とshutdownを使う。独立したHTTP本文の受付は認証後に最大4件とし、受信前からハンドラーまで枠を保つ。作成と更新について、確定後に資格やPJが変わった場合や保存結果が不明な場合は、本文を返さず既存の結果不明の契約を用いる。確定中の実I/Oが回収されるまで枠と状態leaseを保つ。他のPTYはHubから操作を続けられる。通常ログイン専用とし、ブリッジはHTTPと所有者で拒否する。（AC2、AC4、AC5）

## 依拠する既存の事実

実Callerとrun/親会話の証明は `runtime/work_binding/mod.rs::Broker::execute` と `runtime/panes/work_binding.rs`。現在の物理PJは `runtime/work_binding/transaction.rs::{Job::live,Job::project}` と `crates/workspace-files/src/fs.rs::project_instance`。書込みの回収と効果は `runtime/work_binding/mod.rs::run` と `crates/persist/src/atomic.rs::PreparedWrite::commit_with_check`。保存単位・既存の本文・件数制限は [調査](research.md) に記録した。

## 受け入れの確認

- AC1は実HTTPと設定済みの別workspaceへ、現行runから名前付き本文を作って参照し、同じ版で更新する。
- AC2は別のpane、run、会話、revision、認証、実ブリッジ、リンク、非通常ファイル、権限、対象の差し替え、不正JSONから拒否と情報非公開を観測する。
- AC3は空の初回のread/list、再起動後の親再報告、次の会話による明示的な再固定と、別物理PJに旧要求が流れないことを観測する。
- AC4は200/201、256KiB、最大エスケープ、実CAS競合、確定中の切断・期限・停止、別PTYの入出力、保存結果の再確認と境界の負対照を使う。
- AC5は隔離した配布用バイナリ、実PTY・HTTP・永続領域、利用手順と独立最終レビューを用いる。
