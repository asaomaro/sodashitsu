# 仕様: 通常CLIでローカルの連携の線を設定する

## 概要・設計方針

通常の `sodactl graph` に全体の `pause` / `resume` と `link add` / `set` / `rm` / `pause` / `resume` を加える。CLI が現在の設定を読み、対象と変更内容を確定してから、同じ管理ソケットで版付き更新を一度送る。版検査と保存は既存サーバーが担当する。

## 対象範囲

- `graph_reads.rs` に `pub(super) mod control` を宣言し、`graph_reads/control.rs` に変更系の引数と処理を置く。`main` は `graph link` / `pause` / `resume` のみ `control::matches` / `run`（`ExitCode`）へ分岐する。`graph --help` は既存のヘルプと `control::USAGE` を合わせ、メインのヘルプにも新操作を載せる。
- `management-client/src/lib.rs` の `Method` に `GraphLinksUpdate` を加える。wire 名は `graph_links_update`、要求上限は128 KiB、応答上限は `MESSAGE_BYTES`、ノード上限は `MAX_NODES`。輸送ループには手を入れない。
- `docs/sodactl.md` のローカルグラフの利用手順を更新し、限定検証と正式スモークを追加する。

## 依拠する既存の事実

- `packages/cli/src/commands/graph.ts` の `resolve` / `addLinkOp` / `setLinkOp` / `perform` が従来の操作と種類別オプションの根拠。起動するサーバーとの通信には現行形式を使う（`primary-notes.md` P1）。
- `server/runtime/ws/graph.rs` の `start` / `deliver` / `reject` が管理ソケットで設定の読み書きを許可する（`docs/server-runtime.md` の管理RPCも参照）。`domain/src/graph_links.rs` の `Document::apply` / `apply_for_nodes` が版、対象ノード、設定値を検査して保存する（P2–P3）。
- `web/src/graph-links.ts` と `GraphLinksPanel.vue` の `setDraft` / `update` が種類と追加時の既定値の根拠（P4）。
- `graph_reads.rs` の `settings` / `projection` / `resolve_prefix` と `wire.rs` の `Rule::valid` / `Settings::decode` / `Projection::decode` を使う。`Projection::terminal` はエージェント操作用にrunを要求する。連携設定の端にはrunを要求しない。必要に応じて既存wire型のルール解析と検証を小さな `pub(super)` 関数で共有する（P5、root追加照合）。
- `management-client/src/lib.rs` の `Method` / `Socket::call_inner` と `ws_client.rs` の `Socket::connect` が、要求上限、期限、送信開始の境界、セッション・URL・TLS/CAの処理を提供する（P6–P7）。
- `scripts/smoke_agent_graph_links.py` の `setup_screen` と私有サーバーの起動・ログイン手順で、実PTYを用意できる（P8）。

## インターフェースと振る舞い

| CLI | `graph_links_update` の操作 |
| --- | --- |
| `graph pause` / `graph resume` | `pause_all { paused }` |
| `graph link add <from> <to>` | `add { from, to, rule, limit }` |
| `graph link set <link>` | `edit { id, rule, limit }` |
| `graph link rm <link>` | `remove { id }` |
| `graph link pause <link>` / `graph link resume <link>` | `pause_link { id, paused }` |

- `add` は `--kind trigger|supervise|approval` で種類を指定する。`trigger` は `--on done|blocked`、`--prompt`、`--output N` または `--no-output`、`--when-busy wait|skip` を受ける。`approval` は `--mode notify|delegate` と `--lines` を受ける。`--limit` は全種類共通。`set` では `--kind` を受け付けず、読み取ったルールの種類に合う設定だけを変更する。
- `trigger` の既定は `done`、本文 `次の結果を確認して、続きの作業をしてください。\n\n{output}`（`\n` は改行）、出力80行、`wait`。`supervise` は種類のみ。`approval` の既定は `notify` と40行。`limit` の既定は10。本文はUTF-8で8192バイト以下、行数は1～500、上限回数は1～100。`--no-output` は `trigger` の出力を `null` にする。
- `add` の両端は `graph_read` の現在の全paneから一意に解決し、`terminal` のみを受け付ける。runのない端末も指定でき、アプリpaneとの部分一致も曖昧と判定する。`set` / `rm` / 個別停止・再開の線は `graph_links_get` の設定から引く。既存の `IdSelector` で完全なUUIDか一意な先頭4文字以上の部分指定を解決し、欠落・曖昧な指定は更新前に拒否する。`set` は読み取った設定に指定欄を反映し、残りの値、種類、端を保持する。
- `graph_links_get` の `revision` を `base_revision` にし、`operations` に操作を1件だけ入れる。返った設定を既存wireで検証し、版が `base_revision + 1` であることと操作の結果が一致することを確認する。`add` は更新前に存在しなかったIDが1件で、端・ルール・上限が一致すること。`set` は対象ID・両端・更新後のルールと上限、個別停止・再開は対象IDと停止状態、全体停止・再開は全体の停止状態、`rm` は対象IDの消失を確認する。
- 適用が確認できた結果は `{ "phase": "observed", "result": Settings }` を返す。`add` の新規IDは `result.links` に含まれる。停止・再開の意味は現行の全体と個別の設定に従い、利用手順に両方を記す。`show` と `history` は既存の形式で使える。

## エラー処理と出力

| 終了値 | `phase` | `code`と判定 |
| --- | --- | --- |
| 0 | `observed` | 版と対象・期待結果が一致した設定を `result` へ返す |
| 2 | `not_sent` | `invalid_arguments` / `invalid_connection` / `target_not_found` / `target_ambiguous`。更新前の引数・設定・選択の問題 |
| 3 | `rejected` | `auth_rejected`。読み取り時も通常認証が明示的に拒否された場合 |
| 1 | `not_sent` | `connection_failed` / `observation_failed` / `request_not_sent`。更新要求を開始できなかった |
| 1 | `rejected` | `revision_conflict` / `invalid_request` / `not_found` / `capacity` / `observation_limit` / `frame_overlap`。サーバーの明示拒否 |
| 1 | `unobserved` | `outcome_unknown`。更新の送信試行後のTransport/InvalidReply、成功の相関不一致、更新へのoutcome_unknown/unavailable等、適用を確定できない場合 |
| 1 | `unobserved` | `output_failed`。確定結果の出力先書込が失敗した場合。要求の再送なし |

失敗はstdoutへ成功JSONを出さず、stderrにphase/codeだけの有限な一行JSONを返す。資格情報や任意のサーバー診断を転記しない。更新の再送は行わない。結果不明時は `graph show` / `graph history` を使い、現在の設定と履歴を確認してから再操作を判断する。終了値は既存CLIの0/1/2/3に揃える。

JSON結果は1行を先に組み立て、既存の方法で制御文字（DEL/C1を含む）と双方向制御文字をエスケープする。入力となる通常応答には `MESSAGE_BYTES`（約8 MiB）の上限があり、エスケープによる展開は最大6倍。出力上限は6*(MESSAGE_BYTES+256)とし、組み立て後の出力でもOSの書き込み失敗による途中切断はあり得るため、不完全な出力から適用の有無は判断できない。

## 受け入れ基準との対応

- AC1: 私有サーバーの実PTYを `graph_read` から取得し、3種類を既定値と明示値で追加する。返った新規IDと設定は `graph show` で確認する。
- AC2: 追加済みの線を入力に `set`、個別と全体の停止・再開、削除を行う。更新応答と `graph show` を照合し、未指定欄も確認する。
- AC3: CLI引数と私有の模擬管理ソケットの応答を使い、対象欠落・曖昧さ、明示拒否、競合、送信後の応答喪失、相関不一致、要求回数を確認する。
- AC4: 現行のルール定義と本CLIの入出力からヘルプと利用手順を作り、実CLIの `show` / `history` も確認する。
- AC5: コミット済み別worktreeの既存release targetと、私有サーバー・実PTY・通常認証で正式結合を一巡する。通常の端末入力と設定反映を観測し、タスク点検、独立最終レビュー、strict、進捗記録と履歴を保つmain統合・pushを行う。
