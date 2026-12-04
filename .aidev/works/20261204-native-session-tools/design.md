# 仕様 — セッションのメモとエージェントの ToDo

## 概要

通常のペイン操作から会話メモと ToDo を開く。メモは Rust サーバーの状態ディレクトリーに保存し、ToDo は現行の会話記録の選択を再利用して必要時に読む。同じ応答型を管理 WebSocket と自ペインの読み取りに使う。管理 WebSocket の書き込みだけがメモを変更できる。

## 設計方針

- 永続キーは報告種別と厳密な `SessionId` の組。閲覧・変更の権限は現在のワークスペース、ペイン、run、報告版、認証から毎回確認する。保存済みの会話を再開したときは同じ文書を読む。
- メモの読み書きは `StateFiles` の保護された名前空間と既存の原子的置換を利用する。メモ専用の有界な直列化で CAS と実際の置換を一続きにし、既存の report publication で置換を守る。書き込みを受理した後は認証セッションと対象の有効性を使い、元のソケットは応答の公開に使う。
- ToDo は会話記録にある完全なスナップショットか、その会話に対応する標準の Claude タスクを採用する。集約は読み取りの間だけ行い、保存やエージェント操作を発生させない。
- Web は二つのペイン操作から個別のネイティブ modal dialog を開く。メモを編集する間に背後の端末を操作する必要がないため、既存の非 modal 要約窓のフォーカス処理だけを参考にし、入力の分離には `<dialog>.showModal()` を使う。端末版は既存のオーバーレイと複数行エディターを使用し、両通常起動経路（引数なし／明示state-dir）で操作の状態を共有する。

## 対象範囲

- `crates/protocol/src/session_tools.rs` の現行 DTO、`pane_invocation.rs` の自ペイン読取種別、`crates/agent-usage/src/source/todos.rs` の記録判読。
- `crates/server/src/runtime/{session_tools,storage,agent_usage,ws,pane_invocation,panes}` の状態、記録と通常管理・自ペイン入口への結線。既存の server-lease、worker と lifecycle を利用。
- `crates/management-client/src/lib.rs` の対象メソッド、`crates/sodactl/src` の通常サブコマンド、`crates/tui/src/{connection,view/tab,input}` の通常画面、`web/src/{client.ts,components/WorkspaceSession.vue,components/SessionTools.vue}` の通常画面。
- 変更点に対応する Rust・Web 試験、既存試験作法を用いた実 CLI／TTY／served Web の一回の正式検証、利用手順と親の受入記録。

## 依拠する既存の事実

- `agents/binding.rs::{Context::caller,Context::bind}` と `panes/hub.rs::report_read` は通常認証から Source の workspace epoch と実行中の run・報告版を確認する。`panes/work_binding.rs::BindingScope::{publish_report,publish_report_for_session}` は Source → 接続または認証セッション → run／報告の順に実際の効果を守る。
- `storage.rs::StateFiles::{load_summary_record_with_check,save_summary_record}` は型付きファイル名、checked state root、5秒の IO と `TargetEffect` を扱う。今回の rename には `crates/persist/src/atomic.rs::PreparedWrite::commit_with_publication` を使う。`runtime/work_binding/memory.rs::write` に publication callback の使用例がある。
- `agent_usage.rs::Broker::{read_record,start_record_read,run}` は同時2枠・4秒の読取と report の現在性を保持する。`agent-usage/src/source/conversation.rs::{Sources::with_conversation_record,Record::still_named}` と `source/copilot.rs::matching_header` に現行の認可済み記録選択と同一性確認がある。`source.rs::Search` の探索上限はディレクトリ512、名前5000、window合計4MiB。
- `ws/conversation.rs::{Query,Prepared,SourceSubscriptions}` と `ws/publication.rs::Subject::AgentReport` は読み取りと公開、報告終了通知を管理する。既存の要約向け source watch は Core のみを応答に含める。`ws.rs` の通常入力枠は16KiB、一般フレームは1MiB。拡張された要求枠の判定はメソッド別に行われる。
- `runtime/pane_invocation.rs` は自ペイン socket の OS peer UID を照合し、`panes/hub.rs::invocation_slot` は現在 run と capability を照合する。`pane_invocation/project_read.rs` は bounded `try_write` ごとの現在性証明、`sodactl/src/pane_invocation.rs` は OS peer・応答の対応・期限の検査例。通常ペイン socket 要求の `LINE_BYTES` は1KiB。
- Web は `WorkspaceSession.vue::{summaryOwner,currentSummary}` と `ConversationSummary.vue::subscribe`、端末版は `view/tab/local_work{.rs,/state.rs}` の owner 付き下書き、`connection/fork.rs::Endpoint::connect_fork` の通常ローカル管理 WS を参照する。`management-client/src/lib.rs::Socket` は通常の RPC と `state_changed` を厳密に扱うため、新しい通知はこの用途を選択したソケットで型付きに読む。
- 移行元の実装と現在の外部記録形式、画面操作規範のアンカーは [調査記録](research.md) と [一次照合](primary-notes.md) にある。

## インターフェース / データ構造

現行 wire は snake_case。UUID は正規形・非 nil、`kind` は `ReportedEngine`、`session_id` はその種別の現行パーサを使う。未知フィールド、不正列挙値、必須値欠落、余分な null を拒否する。

| 型 | 内容 |
| --- | --- |
| `Location` | `workspace_id`, `pane_id`, `run_id` |
| `ReportRef` | `kind`, `session_id`, `report_revision`（Hub が持つ報告版 UUID） |
| `NoteFields` | `title`, `body`, `tags`, `group`。title/tag/group は trim、タグを入力順で重複排除、空 group 可、body は原文を保持 |
| `Note` | `id`（server 生成 UUID）, `revision`（1 から増える安全整数、上限 `2^53-1`）, `created_at_ms`, `updated_at_ms`（Unix epoch ミリ秒の非負安全整数）, `NoteFields` |
| `Notes` | `source: ReportRef`, `notes: Note[]` |
| `Todos` | `source: ReportRef`, `state: available / unavailable`, `partial: bool`, `items`。取得不可時は `reason: no_record / unsupported / unreadable / limited` のいずれかと空 items。available は最新の `items: {id, text, status, description?}[]`、status は `pending / in_progress / completed` |

| 管理メソッド | params → result |
| --- | --- |
| `agent_session_tools_watch` | `Location` + `subscription_id` → 同 ID と `source: ReportRef \| null`。既存の `agent_conversation_source_changed` と解除メソッドを共有。管理接続あたりツール購読一つ。同一ツール購読 ID の再登録は置換し、別 ID が枠を超える場合は spawn 前に `capacity`。既存要約用の購読 ID と衝突した要求は `invalid_request`。原ソースの種別別応答と要約用の通常購読は従来どおり |
| `agent_session_notes` / `agent_session_todos` | `Location` と任意 `source: ReportRef` → `Notes` / `Todos`。UI は watch で受けた `source` を必ず送る。CLI で省略すると受付で実報告を一度だけ固定 |
| `agent_session_note_save` | `Location`, `source`, `fields`, 任意 `previous: {id, revision}` → `Notes` と `saved_id`。`previous` が無い場合は新規作成 |
| `agent_session_note_delete` | `Location`, `source`, `previous: {id, revision}` → 削除後の `Notes` |

管理メソッドは同じ Linux サーバーの通常セッションに限定する。`agent_session_tools_watch` の null は未報告を示す。自ペイン wire は `AgentSessionNotes` / `AgentSessionTodos` の読取2種だけで、pane/run と capability の既存封筒から対象を決める。結果封筒は pane/run を含む1行の厳密な JSON とし、クライアントは操作に合う DTO と pane/run の一致を確認してから出力する。

CLI の書式は `sodactl agent notes [PANE --url URL [--ca-file ABS]]` と `sodactl agent todos [PANE --url URL [--ca-file ABS]]`。対象省略は環境の現在ペインと run への限定 socket 呼び出しを使う。明示対象は、完全なペイン UUID または4文字以上の一意な先頭部分を、URL で指定した同じサーバーの通常ログインで解決する。どちらの経路も相互にフォールバックしない。成功時は `Notes` / `Todos` の DTO 本体だけを UTF-8 JSON 1行で stdout に出す。空、部分、取得不可の ToDo 応答も正しい DTO なら終了0。失敗時は stdout を空とし、stderr に理由を出す。通常認証失敗または自ペイン権限拒否は終了3、引数不正は終了2、対象不明・交代・通信・その他の処理失敗は終了1。

ディスクは `StateFiles` の保護された state root 配下で、専用接頭辞と `(kind, session_id)` のドメインを区切った SHA-256 によりファイル名を生成。内容は `{schema:1, kind, session_id, notes}`。未知 schema、不一致キー、重複 UUID、不正な note のいずれも破損として扱う。未作成ファイルだけが正常な空。Web と TUI は保存時間を版比較に使わない。

| 制限 | 値 |
| --- | --- |
| 入力と保存 | タイトル200、タグ1個60、group100 Unicode scalar、タグ20個、本文128KiB UTF-8、1件の JSON 最大256KiB、会話200件、文書最大768KiB encoded |
| transport | 小要求1KiB、保存 RPC 258KiB、メモ応答の全封筒784KiB、ToDo 応答512KiB。自ペインの二種だけ対応する応答上限を使用し既存の1KiB要求を維持。JSON深さ12、nodes最大8192を対象型で明示 |
| メモ IO | メモサービス全体で読み取り2枠、変更は受付を含め1枠、枠待ちなし。受付後の読み取りから置換完了まで5秒の同一 deadline。変更枠は worker が保有し終了時に返す |
| ToDo IO | 既存の record read 2枠・通常4秒、探索は既存 `Search` の上限。会話記録の探索・ヘッダー検査・切断行の判定・末尾走査を同じ4MiBの window 予算から差し引き、末尾は残量以内、1行1MiB以内。Claude の標準タスクは別枠で500候補、1ファイル64KiB、合計4MiB以内。結果500件、id100 bytes、テキスト・説明各4000 bytes以内と transport 上限の早い方 |
| 自ペイン / 更新 | 自ペインの二種は受信時から4秒以内で完了し、CLI は応答検証を含め5秒。画面で ToDo を開いている間だけ5秒間隔で再取得し、手動再取得も同じ一枠に合流する |

## 振る舞いの詳細

### 受付、保存、応答

1. UI は対象の workspace/pane/run と管理接続を固定し、source watch が返した `ReportRef` を読取・変更に渡す。通常 CLI は明示したペインと run を固定して管理 WS から読み、対象を省略した場合は自ペイン socket に従う。経路の失敗は結果として伝え、対象を変更して再試行しない。
2. 管理処理は実接続が通常セッションで有効な間に `Scope` と report を捕捉する。読み取りの開始と結果の公開で現在性を確認する。`ReportRef` を渡した場合は報告版を含む一致が必要。付け替えが発生した場合は現行の別会話へ繰り上げない。
3. 変更は実接続下で入力・報告・deadline を確認して変更枠へ受理し、worker を server に所有させる。変更枠の中で最新文書を読み、更新・削除は行の UUID と版を照合。版増加、UUID、時刻、保存文書の上限を検証してから stage する。複数クライアントの作成もここで直列化する。通常の読取は原子的置換の前後いずれかの有効な文書を得る。
4. `PreparedWrite::commit_with_publication` の rename を `BindingScope::publish_report_for_session` 内で呼ぶ。ステージングや namespace 検査、JSON処理、応答送信は保護ロックの外。置換前に期限・server の受付状態と保存先の従前状態を確認し、Source と auth を再入させない。受理後に元の WS が閉じても worker を abort しない。実セッションの失効、報告版の失効、run 停止、Source 交代は置換前なら拒否する。shutdown は新規受付を止め、既存の runtime の drain に受理済み worker を含める。
5. `TargetEffect::None` で cleanup が確定している拒否は原因を返す。置換と完了が確定したときだけ成功を返す。置換後の一部失敗、受理後の応答遮断や届かなかった応答は結果不明。公開に失敗した場合も commit を巻き戻さない。成功の内容は元の管理接続・対象でのみ公開し、別接続へ移送しない。
6. 自ペインは Hub が現行の `invocation_slot`、capability、workspace epoch、run、報告版を検査して読取専用の proof を捕捉する。既存の report/run gate と Source を使って開始・終了を照合し、非同期 IO は Hub 外で行う。応答の有界な nonblocking `try_write` ごとに proof を保持し、失効時は送信を打ち切る。CLI は完全で対応した封筒のみ stdout に出す。管理セッションの発行や偽装を伴わない。

### ToDo の選択

- 既存の会話記録探索・所有／リンク条件・Copilot の `session.start` 一致を使う。ヘッダーを優先して読み、同じ予算の残量だけ末尾を読む。先頭の切断行と末尾の未完行を除いて完結行を新しい順に調べ、最初の有効なスナップショットを採用する。Claude は `message.content` の `tool_use TodoWrite/input.todos`。Codex は `response_item.payload` の `function_call update_plan` の `arguments` を JSON 文字列としてパースし、`plan` を読む。Copilot は `tool.execution_start.data` の `toolName` が `TodoWrite` / `write_todos` / `update_todo` / `update_plan` のものと `arguments` の `todos` / `plan` / `items` を対象にする。Copilot の子 `agentId` と Claude の明示的な sidechain を無視する。同一行の複数候補は最後の有効候補を採る。
- 完全な空スナップショットはそれ以前の一覧を置換する。検査不能な新しい行・不正な ToDo 行／項目・省略は `partial=true`。新しい明示スナップショットに残せる有効項目がある場合はその範囲のみを返し、不正な内容だけを根拠に確定した空を返さない。走査上限に達しスナップショットが得られない場合は unavailable/limited とする。対応する Claude/Codex の読み切った記録に対象操作が無ければ available/empty。対応する明示操作が確認できない Copilot の記録は unavailable/unsupported。無い記録や安全に開けない記録はそれぞれ no_record / unreadable。
- Claude の標準タスクは、選択した会話記録に対応する既知の設定ルートの `tasks/<報告 session_id>/` だけを調べる。所有・リンク・名前と読取前後の同一性を checked descriptor で検証する。正規の task JSON の集合が読めれば会話内の TodoWrite より優先する。候補の不正・上限・差替えは partial または unavailable とし、確認できないフォルダーや別の共有一覧から補わない。フォルダーに task 候補が存在しなければ会話内のスナップショットを使う。
- 取得後に record の `still_named` と報告・run の現在性を検査する。ファイル差替えで旧内容を成功として公開しない。表示できる進捗は明示された文字列と状態に限り、説明は Claude の既知の description がある場合だけ含める。

### 通常画面、下書き、結果不明

- Web は現在のペイン操作に「セッションのメモ」「エージェントの ToDo」を追加し、フォーカスを一覧の検索または ToDo の見出しに移す。端末版は通常のペイン操作メニューから選択し、既存の Tab/Shift+Tab、方向キー、Enter、Escape と画面表示に従って操作する。本文の Enter は改行、保存はボタンまたは Ctrl+S（Web の macOS は Cmd+S も可）。削除は対象を明示した確認を置く。閉じたときは元の呼出元または生存する対応ペインへ復帰し、入力の route は通常の描画確認を経て戻す。
- メモ一覧は全文・タグ・グループを検索し、グループ順、更新時刻の降順、UUID の順で同順位を安定させる。Web はタグ・グループの絞り込みも提供。選択中の保存値を baseline とし、新規作成・選択・再読込・閉じる操作で dirty なら「編集に戻る」か明示の破棄へ進む。削除確認の取消も元の編集を維持する。Web は文字列と DOM の通常表示、TUI は制御文字を安全に描画して端末コマンド化しない。
- 画面は `Location`、管理接続世代、`ReportRef`、その窓の世代で読取・変更を関連づける。報告終了通知、run 交代、接続失効、画面変更で旧一覧・ToDo と書込操作を直ちに無効化し、古い read/ack を新画面に適用しない。失効時は元の dirty 下書きと対象を当該クライアント内に保持し、内容の参照と明示破棄を可能にする。異なる対象に自動適用しない。
- 送信中は二重操作を防ぐ。明示拒否は理由を示し、結果不明なら「現在の記録を再取得」で現時点の保存値と版を確認できる。保存・削除時の控えは残し、後から見えた文書を元の要求の成功と断定しない。新しい baseline を採用するには明示の選択が必要。処理の再送は行わない。ToDo 再取得は閉じたら停止し、更新待ちや過去の完了で背後のビューを書き換えない。

## ドメイン固有の考慮

- 永続化の SessionId は現行型の厳密一致。run UUID と report revision は短命な帰属証明であり、保存文書のキーには含めない。異なる run が同じ会話を正しく報告した場合は同じ保存値を読む。
- 通常の管理 API から落ちるローカルルーティングと、同じ server のペイン内読み取りをそれぞれ実入口で試す。中継 actor をこのメソッド群に通さない。fixture、私有 HOME・state・port と既存の非実アカウントのレコードを使用する。
- 変更は現行の状態保存、報告、通常管理接続の所有構造に収まる。追加する構造設計は report/connection と保存の引継ぎだけで、上記の保護順と worker の責務が直接タスク化できるため、別の architecture 工程は採らない。

## エラー処理 / 異常系

| 状況 | 画面と CLI から見える結果 |
| --- | --- |
| 不正要求、未認証、対象不明、限定経路外 | 管理 WS では `invalid_request`、`authentication_required`、`agent_not_found`。自ペイン socket の拒否は既存 `pane_invocation::Failure` を用いる。内容・保存パスを返さない |
| run／報告／接続失効、古い note 版 | 通知できる対象変更は `agent_changed`、版の競合は `session_note_conflict`。認証失効は `authentication_required`。下書きを残し、再取得を案内 |
| 明示的な資源上限・破損 state | `capacity`、`session_note_limit` または `session_notes_unreadable`。壊れた保存を空として上書きしない |
| 変更が送信前に拒否／受理後に確認できない | 前者は未送信または明示拒否。後者は `outcome_unknown` と draft を保持。現在の状態の再取得だけを行える |
| ToDo 記録なし・未対応・読取不全・部分取得 | 正常な空と別の表示。返せる範囲の結果は `partial=true` を伴う。自ペインの途中送信や不完全 JSON は CLI 失敗 |
| 期限・終了、その他の内部失敗 | 通常管理の既存コード `agent_cancelled` と `unavailable`。変更後の効果が判明しない場合は `outcome_unknown` を優先 |

## 受け入れ基準との対応

- AC1: 通常 Web／TTY の用意済み会話を選び、入力した複数行本文とタグ・グループを保存・検索・更新・削除し、別の通常クライアントと `sodactl` が同じデータを読む。
- AC2: 私有 state に保存し同会話を再報告した別 pane/run と再起動で読む。別会話と同字面の異種別報告を行い、専用キーで分離する。
- AC3: 二つの通常画面の同じ基準版から保存と削除を競合させる。fixture の report/run/接続を切り替える境界と A→B→A を試し、旧書込を現行へ適用せず dirty を保持する。
- AC4: 既存の保存効果分類を使い、受理後の切断と置換後の完了不明を隔離 server で起こす。再接続から現在の文書を観測し、二重作成・削除・自動再送がないことを確認する。
- AC5: 私有の Claude TodoWrite・標準task、Codex update_plan、Copilot tool 記録を読み、記録追記で画面の表示が更新される。完全な空、未対応／読取失敗、部分結果を別に確認。
- AC6: 複数の隔離報告と Copilot の子イベントを入力に、source watch、現行 publish、画面世代の抑止を通す。読取前後の原ファイル・実PTY入力を比較する。
- AC7: 管理ログインなしの実PTY自ペインと、通常ログインした CLI の明示ペインから DTO を確認。別対象 capability、失効 run、未認証、書込操作の入力は読み取り権限で通さない。
- AC8: 大きな入力と文書、不正 schema、リンク／差替え、記録の行と件数上限を隔離 fixture で与え、定義した上限と空／取得不可／部分を確認する。
- AC-I1: 実Web/TTYのペイン操作から各窓を開き、Escape と通常の閉じる操作、dirty の破棄取消と確定を行う。
- AC-I2: 入力済み dirty と元の保存値がある窓で、選択変更・新規・再読込・削除を確定前に取り消し、内容を確認する。
- AC-I3: 通常 Web と両通常起動経路（引数なし／明示state-dir）の実 TTY にキー入力を送り、一覧・編集・確定・取消・参照・復帰の経路を通す。Web のタグ・グループ絞り込みも DOM で操作する。
- AC-I4: 実ブラウザの active element と通常端末の入力 route を観測し、元の対象・交代後の対象の両方でフォーカス復帰を確認する。
- AC-I5: 窓内のキー、本文改行とスクロールを送り、背後の実PTYの入力ログに届かないことを確かめる。閉じて有効な pane へキーが届くことを確認する。
