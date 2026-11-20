# T8.14 · サーバーの予約実行の調査メモ

T10 は T8 を前提とするため、既に受け入れた予約コアを実サーバーに結線する。WebとTUIの操作導線は各既存タスクで接続する。

- 固定元176b20258b2082fa92b70abebc07e08e3023caefの packages/server/src/schedule/Scheduler.ts は開始時に中断状態を保存し、保存失敗でメモリの変更を戻す。実行は同時4件、同一ジョブを重複起動しない。schedule/executeCommand.ts は作業ディレクトリと時間上限を確認し、終了コード・出力を履歴へ返す。surface/methods/schedule.ts は認証済みのlist/save/remove/runを結線する。
- 現行形式の crates/schedules を再利用する。Document の parse, due, insert, update, remove, start, finish, recover と、StartMode、Completion が揃っている。Action::Command はworkspace UUID、Action::Agent はpane UUIDを持つ。作業先の現行runを検証してから起動する。
- 保存成功を実行開始の前提にする。通常認証と StateFiles、作業先固定、既存のプロセス所有を再利用できる箇所を特定する。保存済み入出力・開始中の再起動と結果の処理を、隔離サーバーで観測する。
- 実行者のログインCookieを永続化しない。認証済みの通常入口で登録し、実行時の対象と有界な子プロセスの所有をサーバーに持たせる。コアに無い旧形式や初回移行は追加しない。
- コマンド実行と現在の端末・runに対するエージェント指示を別leafとする。両方を受け入れた時点でT8.14を完了にする。

## コマンド実行時の根拠
- TSの `Scheduler.ts` と `executeCommand.ts` の順序は、永続化した実行IDを開始の根拠にし、終了結果を同じIDに結ぶ。出力は8KiBに制限する。TypeScript版にある端末別リマインダーはRustコアのCommand/Agentとは別の既存機能なので、親台帳に未受入として明記して追跡する。
- Rust `Workspace.project_dir` が設定されていなければ `Workspace.cwd` を使う。 `Source::workspace_version` は project_dir だけを追う。コマンド用にはcwdまで含む作業先同一性と関連する世代を明確にし、親子の選択やタブの更新では実行を取り消さない。
- `ParentDir::spawn_in_checked` は dirfdをcwdにして起動する。使用中のルート改名と差し替えを検証し、workspaceの所有境界を開始の判定まで維持する。待機や実行履歴の永続化をSourceの同期ロック内で行わない。
- `runtime/project_exec/process.rs` は出力の捕捉と子グループ回収をまとめて持つ。既存のproject_exec用CommandTextとは別に検証を済ませた予約本文を渡せる形にし、実行アルゴリズムを共有する。
- RESTは現在のBearer以外のCookieログインのみ受理するという既存の通常サーバー条件を使用し、ほかの主体を明示的に拒否。変更通知は接続上の単一revisionで集約し、RESTで現在スナップショットを取得する。既存の認証済みWSのイベント式を調べ、プロトコル規模に応じて実装タスクを切る。

## 運転の制約

- TypeScriptの `composeServer.ts::executeScheduledCommand` の呼び出しも `ws.projectDir ?? ws.cwd` を指定する。旧版の1秒ポーリングは、次回期限が変わるまで待機する方式へ置き換えられる。時刻変更の回復に、将来予約があるときだけ待ち時間に上限を置く。
- `OperationPool::with_limit` の現行上限は2件。`StateFiles` の保存枠と子実行の枠は共有せず、子所有側に4件の専用枠を確保する。既存のプロセス回収と実際に終了した結果を待つ経路を流用する。
- `Source::workspace_version` の前提は既存のファイル操作でも利用されている。予約の作業先世代を追加し、work_binding等の既存の世代変化は保持する。
- `AuthService::with_current_session_owner` で受理直前の確認ができる。`http::session` はリクエストのbridge主体も受けるため、予約管理では通常Cookieの経路とWS通知でbridge主体を明示的に除外する。
