# 仕様 · GitHub Copilot CLIのペイン別利用状況

## 概要

現在のCopilot報告に記されたセッションUUIDの物理記録から、入力・出力・キャッシュ・推論・コンテキスト・AIC・プレミアム回数を取得する。通常ログインの現行HTTPと、現在選択したTerminalClientのWSで使う。画面を開くたびに必要な時だけ読む。

## 依拠する既存の事実

- 固定TypeScript版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/usage/copilotEvents.ts::{refresh,consumeChunk,line}`、 `copilotAdapter.ts::copilotUsageOf`、 `copilotEvents.test.ts:53–176` が数値、途中行、完結行、上限と交換の入力を示す。
- Rustの `crates/agent-usage/src/source/copilot.rs::{visit,matching_header}` が絶対パス、UUID・記録の名前と物理ファイルを現在報告と結ぶ。 `crates/agent-usage/src/source/conversation.rs::revision` と `crates/persist/src/file.rs::BoundedFile::read_window_stable` は物理実体と現在のFD統計を照合する。改行位置の条件は同 `conversation.rs::read_record` で確認できる。 `crates/agent-usage/Cargo.toml` の既存jiffでISO時刻を読める。
- `crates/protocol/src/agent_usage.rs::{Reading,Usage,Tokens,ContextTokens}` が公開される数字とモデル名を制限する。 `crates/server/src/runtime/agent_usage.rs::Broker` が2件の物理読取り、4秒の期限とrun・報告の照合を行う。
- `crates/server/src/runtime/http/agents.rs::usage` は機器actorを拒否する。 `crates/server/src/runtime/ws/conversation.rs::{start,deliver}`、 `crates/server/src/runtime/panes/work_binding.rs::BindingScope::publish_report` はBの現在WSでファイルを読み、送信前にrun・報告と元の機器接続を再照合する。実SSH試験は `scripts/smoke_agent_copilot_conversation.py` を使う。

## インターフェース

- 既存HTTPの `POST /api/v1/agents/usage` は通常ログインと `workspace_id,pane_id,run_id` を受ける。同じ引数のWSメソッド `agent_usage` を用意し、通常ログインのWSと現在選んだBのTerminalClientで扱う。kind・セッション・ファイルパスを要求で受けず、実行先の現在報告から採る。既存の機器HTTPの拒否は、同じ入口のまま試験する。
- 応答は既存の `version,workspace_id,pane_id,run_id,status,usage,partial`。Copilotの記録では `usage.engine=copilot`、 `basis=transcript`。 `tokens`、 `model`、 `context` は既存の型を使い、 `breakdown=null`。AICは `usage.credits={unit:"aic",amount:<ナノ量÷10億の数値>}`。プレミアム回数は `usage.premium_requests` に最後のcheckpointの整数値。固定版の `copilotUsageOf` と同様に、ナノ量の合計が正のときだけ `credits` を出す。欠落・無効・有効な0のみのいずれもAIC欄を省く。プレミアム回数は有効なcheckpointが無ければ省き、明示0は0を返す。Copilotの記録では `scanning` と `updates_stopped` の真偽値を加える。利用行がまだ無ければ `not_recorded` と `usage:null` でも読取りの進みを示す。
- 公開時刻は、有効なrecord/checkpointの最も新しいISO時刻をjiffでUnixミリ秒に変換し `usage.updated_at` に載せる。時刻の記録が無いときは現在時刻を使う。ここで持つ情報は数値・有限の型とモデル名に限る。USD、契約の残枠、任意パスと本文のキーは出さない。

## 集計と読み取り

| イベントとフィールド | 有効な入力と採用方法 |
| --- | --- |
| `session.usage_record.data.usage.inputTokens/outputTokens` | 両方とも0〜MAX_TOKENSの整数を要する。片方が欠けるか範囲外・型違いなら、その利用行全体を採用しない |
| 同 `cacheReadTokens/cacheWriteTokens` | 同じ範囲の整数。欠落・無効は0。通常inputを `max(0,inputTokens-cacheReadTokens-cacheWriteTokens)` とし、入力を超えた場合にも記録されたキャッシュ欄自体は採る |
| 同 `reasoningTokens` | 同じ範囲の整数。欠落・無効は0。推論は独立欄、totalは通常input+output+キャッシュ読み+キャッシュ書き |
| 同 `model/maxPromptTokens` | モデル名は `Model::parse` を通り、無効なら直前のモデル名を使う。コンテキストは最新の有効入力全体と1〜MAX_TOKENSの窓。窓が無効ならnull |
| 同 `copilotUsage.totalNanoAiu` | 同じ範囲のナノ量の整数。欠落・無効は0。記録を合計し、公開時に10億で割る |
| `session.usage_checkpoint.data.totalPremiumRequests` | 0〜MAX_TOKENSの整数。最後の有効値を採り、欠落・無効なcheckpointは値を変更しない |
| 両イベントの最上位 `timestamp` | 有効な数値を採った行にある有効なISO文字列をjiffでUnixミリ秒に変換する。大きい時刻を保つ |

MAX_TOKENSは `crates/protocol/src/agent_usage.rs` の9,007,199,254,740,991。加算が範囲を超えた欄は上限で留めて `partial` を示す。固定版の値の組は `copilotEvents.test.ts:53–71,159–176`、今回の具体的な数字は同workの要件AC1・AC2。

- ファイルを読むのは現在報告と同じ実行先。UUIDの開始行と正確な実体を既存のCopilot記録の入口で照合する。1回の追加読取りは4MiBまで、1行1MiBまで。固定記録が書くリテラルな種別名を完結した行の範囲で探し、候補はJSONを解析して最上位の `type` と対応する型を再検査する。フィールド順と区切りの空白に依存せず、先頭256バイトの後ろに種別がある行も読む。会話や利用量以外の行は読み飛ばす。
- 状態は最後に処理した完結行直後、長い行の廃棄途中の位置、物理実体、検証印、数字・モデル・時刻だけを保持する。追加窓の末尾をまたぐ1MiB以下の行は、その行の頭を位置に残して次の窓で再読する。4MiB窓を読む間に1MiBを超えた行は改行まで進める。長い行を捨てて改行した直後から始まる小さい行を窓の都合で飛ばさない。次に読めるファイルバイトが窓外に残るときに `scanning`、現在EOFに未完結の行だけを残すときと、上限停止したときは `scanning=false`。
- 512MiBは同じ物理ファイル版を先頭から採るときのoffset上限。重ね読みのI/O累計は数えない。末尾の改行を含めて512MiBちょうどで終える有効行を採用し、上限をまたぐ行と後続は採用しない。512MiB境界に達するか、残りの上限内で行が完結せず境界より先に記録があるときは `updates_stopped=true` と `partial=true`。このファイル版で追加読取りは行わず、短縮・交換があるかを各要求で確認する。
- 同一実行先の `Sources` に、最近使ったセッションの数字を最大64件保持する。使った順で古い数字を回収し、回収された会話は次の要求で先頭から同じ512MiBの範囲を読む。ファイルを開いたまま保存せず、同じ実体・同じ位置かを各要求で確かめる。 Copilotが既存行を変更せず追記する前提で、長くなった同一inodeの既読部分は先頭・読取り位置直前の各4KiBを検証する。同じサイズでもファイルのmtime・ctimeまたは検証印が変われば再集計する。中間だけを書き換えて末尾も伸ばす場合は検証印が同じなら元の集計を保つ。同じサイズで検証印と観測時刻が同じ書き換えにも同じ制約がある。同じセッションの進み方は同時に一つだけ確定する。交換、短縮、照合に失敗した書き直しで集計を初期化する。読み取りの途中でファイル・名前・現在報告が変わったら古い数字を公開しない。
- 通常HTTPと選択WSは同じブローカーの2枠と期限を使う。WS側ではエンコードしてからも現在run・報告、物理接続を確認する。別接続から能力を推測して処理せず、同じ機器scopeの応答だけを返す。

## 受け入れ基準と試験

- AC1: 固定版の行型で通常入力100、出力30、キャッシュ読み35・書き15、推論7、総数180を比較する。最新のcontextは50/100、checkpointの最後は7、AICは `amount=0.15,unit=aic`。明示AIC 0だけの場合とAIC欠落の場合の両方で `credits` が無いことも確認する。時刻、文字列として許可するモデル名、公開キーを照合する。
- AC2: `copilotEvents.test.ts` の各fixtureをRustで使う。完結行の累計121、180、追記後243、長い行を飛ばした次の行の境界を確認する。種別の前に256バイトを超える空白やキーを置き、窓をまたいでも採用され、`scanning` が真から偽になることを観測する。512MiBちょうどの最終完結行と、境界をまたぐ行の結果・停止とpartialを区別する。交換17、短縮11、リンクまたは別UUIDで数値なしを確認する。既存のCopilot記録と同じ開いた実体を使い、FDを保持しないことを確認する。
- AC3: 固定版イベント形を隔離サーバーA/Bに置き、同じ会話UUIDでもAのHTTPは総数180、実SSHで選んだBのWSは97。物理I/O中の報告切替と送信前のrun交代は `agent_changed` で数値無し。Bの応答を保留して物理切断し、旧WSに数値が届かず新scopeでBの現在結果を取る。2件の保留で3件目を拒否し、解除後の再試行が成立する。既存のClaude Code・Codex利用状況、Copilot本文と転送拒否、汎用機器HTTPの拒否も回帰確認する。
