# 調査 — 固定先のメモを保存する

## 調査の問い

- 同じペインで読み戻せるメモの識別、現在の会話と固定先の検証をどこで行うか。
- ファイルの上限と版をどの部品で守り、書込みと回収を現行のサーバーにどう接続できるか。

## 判明した事実

- 元の製品では、プロジェクトにある `.soda/agent-memory/<pane UUID>/` がメモの単位。名前は128文字以内、本文は256KiB、200ファイルまで。本文のSHA-256で更新を照合する。同じペイン・同じPJで会話を変える場合も保存したメモを使える。CLIの呼出元ペインと接続先MCPの保存ペインは別に扱う。Node版の `packages/server/src/work/WorkContext.ts::memory` と `docs/remote-work.md` の「作業先のメモ」を確認した。
- Rustの現在の作業先固定はsource workspaceとpaneに対し、通常資格、実run、現在の親会話、sourceの設定世代をHubで確認する。保存済みrecordには親会話・設定パスとファイルハンドルを含む実体・固定revisionがある。対象PJの現在の設定世代とディレクトリを別に照合できる。根拠は `runtime/work_binding/{mod,transaction,document}.rs`、`runtime/panes/work_binding.rs`。
- FDを使った子ディレクトリのopen・作成、entryメタデータ、件数を制限した列挙が既にある。通常ファイルの一貫した読取り、リンク数・所有者・権限検証に使えるメタデータ、同じFDからの安定したファイルハンドルがある。根拠は `crates/persist/src/file.rs::BoundedFile::open_at` および `ParentDir::{open_child,create_child_private,entry_metadata,stable_handle,names,verify_current}`。最上位PJに対する既存方針は `crates/workspace-files/src/fs.rs::open_project`。
- 原子的な作成は `PreparedWrite::commit_with_check` のCreateOnlyで、競合する既存ファイルを置換しない。既存ファイルの更新はチェック後にReplaceする。Sodashitsu自身の書込みは一つの所有者で直列にできる。同じOS利用者の外部プログラムがチェックとrenameの間に直接書く場合は、OSのこのAPIは版ベースのCASを提供しない。根拠は `crates/persist/src/atomic.rs::PreparedWrite::commit_with_check` と `runtime/work_binding/storage.rs::write`。
- 本文のダイジェスト表現は `crates/workspace-files/src/values.rs::Version` にある。既存の作業先固定HTTPは本文上限1KiBで、メモのサイズには足りない。制御文字をJSONの6バイトエスケープで送る場合、256KiBの本文に対して最大1,572,864バイトと固定項目分を見込む。根拠は `runtime/http/work.rs`、`sodashitsu_protocol::work_binding::REQUEST_BYTES`、`crates/protocol/src/json.rs`。

## 影響範囲と実装アンカー

- `runtime/work_binding/mod.rs::Broker::execute` の実Callerと実runの採用、所有者とshutdown。現行の作業先固定と同じ排他を使い、固定の変更と本文内容の確定を順序付ける。
- `runtime/work_binding/transaction.rs::{Job::live,Job::project,Job::check_project}` のsource/target現在性と物理PJの検査。作業先照会の公開応答だけでは認可結果の再利用に必要な実体や世代を保持しない。
- `runtime/work_binding/storage.rs::{parent,read,write}` と `crates/persist/src/{file.rs,atomic.rs}` の保管。メモのscan、read/writeは固定先で実施し、状態ディレクトリ内にはメモ本文を置かない。
- `runtime/http/work.rs::preflight` と `runtime/http.rs::admit`。通常ログインとブリッジの切り分け、先に本文の上限確認、通信切断と期限。
- `scripts/smoke_pane_invocation.py` の作業先設定、親会話の実報告と配布用の固定操作。実PTY・通常HTTP・再起動が既にある。

## 設計への申し送り

メモのリテラル名と権限、固定revisionと本文version、結果が不明な場合の再読取りを区別する。初回に必要なディレクトリの作成と本文の公開は別の効果で、read/listは何も作らない。所有する書込み同士のCASと、同じOS利用者による直接編集の境界を明示する。既存のNodeデータを変換する入口は含めない。
