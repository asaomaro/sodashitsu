# 仕様 · CLIで現在の担当を見つけて確認・待機する

## 概要と対象

`sodactl` の通常認証で接続先 Linux サーバーのローカル端末を調べる。`agent_monitor` に新しい3入口を置き、`main.rs` のdispatch/help、`graph_reads` の `current_fork_source` と新しい `current_candidates`、`agent_read::observe`、`machines::Server` と `client` の共通処理を使う。利用例は `docs/agent-observation.md` に追記する。画面・状態・一覧は既存経路から取得する。

## 依拠する既存の事実

- [一次照合 P1–P7](primary-notes.md)。`GraphRead` の稼働runから候補を決め、`graph.rs::Run::from_report` の報告欄の有無にかかわらず `agents/observe` で担当を確認する。
- `crates/domain/src/lib.rs::MAX_PANES` は64。`crates/server/src/runtime/agents.rs` の観測枠は同時2件・秒8件・同run 250ms間隔。`agent_read::observe` の429時の再試行は最大3回・250ms間隔。
- `agent-observation/src/tracker.rs::Tracker` は、観測が継続し同一の前面プロセスなら同じIDを再利用する。有効期限は `limits.rs::FRESH_MS` の5秒。`owner/observation.rs::finish` は普通の観測で `Observed` が得られない場合に現在の観測を失効させることがある。
- `panes/snapshot.rs::TextSnapshot` は可視の文字行を返し、文字とタイトルは合計512KiB以内。`panes/hub.rs::Slot::info` のJSONは最大2MiB。`crates/pty/src/model.rs::Geometry::validate` と `crates/terminal/src/lib.rs::MAX_DIMENSION` の端末各辺は最大4096。

## CLIとデータ

```text
sodactl agent list --url URL [--ca-file ABS]
sodactl agent read PANE [--lines N] --url URL [--ca-file ABS]
sodactl agent wait PANE --until idle|working|blocked [--timeout MS] --url URL [--ca-file ABS]
```

共通のURL・CA・`SODA_SESSION`規則を使う。`PANE` は完全UUIDまたは4文字以上の一意な正規の接頭辞。対象は `graph_reads::current_fork_source` で、全paneのうち一意に解決したものが稼働terminalであることを確認する。引数の検証は接続前に済ませる。`--lines` は1〜500、指定を省くと全可視行。`--timeout` は正の10進整数のミリ秒（既定60,000、最大600,000）。一覧の期限は30秒、画面取得は10秒。各操作の単調時計期限はHTTP/WSクライアントの接続準備から最後の応答採用までに適用し、個別HTTP timeout・429再試行・待機間隔も同じ期限に収める。

成功時は改行付きUTF-8 JSONを標準出力に1件出す。対応するagentフィールドは既存の `agent get` と同じ現行型を使う。

| 入口 | 成功 JSON |
| --- | --- |
| `list` | `{version:1, agents:[{workspace_id, tab_id, pane_id, run_id, observed_at, expires_at, agent}]}` |
| `read` | `{version:1, workspace_id, pane_id, run_id, agent_id, screen:[行文字列, ...]}` |
| `wait` | 条件に一致した観測の既存 `Reply` |

行の順・空行・空白を保持し、画面は現在の可視表示を上から下へ返す。末尾指定は可視行を `min(N, 行数)` 行取る。JSONのC0エスケープに加えて、画面由来のDEL/C1と方向制御・行区切り文字をJSONの `\uXXXX` で出し、JSONをデコードした行は元の文字を保つ。画面出力はエスケープを含め4MiB以内。stdoutに書く前に応答検証とエンコードを完了する。

## 振る舞い

1. 一覧は `graph_reads::current_candidates(socket, deadline)` が検証済みの `GraphRead` から抽出した `(tab UUID, AgentRequest)` の列を使い、表示順に既存 `observe` を逐次実行する。projectionの内部型は `graph_reads` 内に置く。候補の観測開始は250ms以上間隔を空ける。`Observed` を一覧に含め、`Unrecognized` の候補は除く。結果は候補ごとの観測時点の一覧で、時刻と期限を各行に付ける。各候補の観測でrun消失・変更を検出した場合や、観測不能・時間切れがあれば不完全な一覧を成功として出さない。列挙の基準は最初のprojectionとし、その後に加わったpaneや並び変更まで一括の原子snapshotとして保証しない。
2. 画面取得は開始時にworkspace/pane/runを解決し、最初の `Observed` でagent IDを固定する。現在の認証で `GET /api/v1/panes/{pane}` を取得し、同じpane/run・`running`・可視画面を確認する。最初の観測開始から250ms以上を空けてもう一度 `observe` し、同じagent IDを確認してから出力する。画面と前後の観測は独立した採取なので、一度離れて観測前に戻るなど、採取の間だけの変化までは確認できない。
3. 待機は開始時のworkspace/pane/runと最初の `Observed` のagent IDを固定する。初回を含め各 `Observed` のagent IDを照合してから状態を比べる。一致すればその `Reply` を返す。別の状態や `State::Unknown` は同じ対象のまま約500ms後に再観測する。`Status::Unknown` または `Stale` は担当を再確認できないため観測不能とする。対象は再解決しない。通常の間隔は5秒の観測期限より短くし、長い停滞後に同じプロセスへ新しい観測IDが付いた場合も引き継がない。`idle` は入力を待つ画面の観測を意味する。連続する別コマンドはそれぞれの開始時点で解決する。

`GraphRead` と `Reply` の既存の厳密なデコーダーとサイズ制限を使う。`Reply` の `observed_at ≤ 現在のepoch時刻 < expires_at` とコマンドの単調時計期限を応答採用前に確認する。時刻を確認できない場合や期限切れの観測は `AgentObservationUnavailable` とする。PaneInfoは `client::bounded_body` と既存の厳密JSONパーサーで2MiB・深さ・要素数を制限し、上位7項目と必要な画面フィールドの型を確認する。`screen` は実際の `rows` 個の文字列で行数は1〜4096、文字の合計は512KiB以内。合法な4096行に外側の構造を加えたノード予算を持たせる。

## エラーと終了コード

| 終了コード | 状態 |
| --- | --- |
| `0` | コマンド成功。全候補を確認した真の空一覧は `agents:[]` |
| `1` | `AgentTargetUnavailable`（不在・停止・担当未検出）、`AgentTargetAmbiguous`（接頭辞衝突）、`AgentRunChanged`（対象解決後の消失・run変更（初回observeの404/409/NotRunningを含む））、`AgentInstanceChanged`（別agent ID）、`AgentObservationUnavailable`（unknown/stale/unsupported、観測枠回復不可）、`AgentWaitTimeout`（待機期限）、既存 `NetworkError`（通信・不正応答）。一覧・画面取得の全体期限は `AgentObservationUnavailable` |
| `2` | `InputError`。入力形式や範囲が不正 |
| `3` | `AuthenticationError`。サーバーが認証を拒否 |

失敗時は通常CLIのstderr JSONを使い、成功結果は出さない。対象取得後の404・409・`NotRunning` と画面のrun不一致は `AgentRunChanged`、固定済みagentが別IDまたは `Unrecognized` になれば `AgentInstanceChanged`。初回 `Unrecognized` は `AgentTargetUnavailable`。`State::Unknown` が継続して待機期限を迎えた場合は `AgentWaitTimeout`。

## 受け入れ基準との対応

- AC1: 隔離PTYの担当・通常shell・停止paneを現在projectionから列挙する。読取応答のテストで真の空と観測不能を区別する。
- AC2: 隔離PTYへ書いた可視の行を全件・末尾指定で取得する。論理テストで取得前後の別run・別agentの応答を拒否する。
- AC3: 隔離PTYの画面変化を同一agentで待つ。論理テストで初回一致、unknown、期限、消失、run/agent変更を扱う。
- AC4: 既存のURL/CA/sessionを通し、CLI引数・prefix衝突、別runまたは不正なJSON、画面文字のエスケープ、既存取得入口を対象に `sodactl` の試験を一度実行する。
- AC5: 正式smokeはコミット済みの別worktreeで `scripts/smoke_agent_observation_runtime.py` の私有state・実PTY fixtureを利用し、通常認証で一覧→画面→待機、対象変更による不成功を確認する。

## 作業の分け方

1. 3入口と共通の認証・選択・期限・出力を実装し、CLIの限定試験で入出力・同一性・期限を確認する。対象同一性の実装を独立taskcheckで点検する。
2. 既存の隔離PTY fixtureに正式smokeの結合ケースを追加し、利用手順を文書化する。crossで入口・手順・fixtureを照合し、正式smokeで結合ケースを一度確認する。
