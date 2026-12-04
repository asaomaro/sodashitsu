# 仕様 · 現在の担当に名前を付けて操作する

## 方針と対象

名前はLinuxローカルサーバーの実行時メタデータとする。通常の担当観測と同じ現在の物理担当に付与し、その名前から開始したCLI操作は一度解決したworkspace/pane/run/agent UUIDを保持する。通常の起動・入力・観測とWeb/TUIの現在担当表示を拡張する。pane label、保存形式、物理UUIDとその発行条件、承認・完了・グラフ配送の判定には従来の経路を使う。

- A1は `crates/protocol/src/{lib,agent_start,agent_keys,graph}.rs` と `crates/agent-observation/src/{model,limits}.rs` の有界な現行型。[一次照合 P1–P10](primary-notes.md) [調査 A1–A4](research.md#実装アンカー)
- A2は `runtime/agents/{binding,resources}.rs` と `runtime/panes/{agent_jobs,hub,mod,work_binding,owner/observation}.rs`。小さな名前表は観測Contextと共有し、現在の担当との結合はそのrunのownerで行う。通常のowner直返しとグラフ用観測の双方を考慮する。
- A3は `runtime/ws/agent_keys.rs` の通常入力、`runtime/panes/agent_start.rs::{Reservation,Receipts}`、`management-client/src/lib.rs::Method` と `sodactl/src/{agent_start,agent_monitor,agent_prompt,agent_keys,graph_reads}.rs`。A4は `web/src/{agent-observation,agent-graph}.ts`、`components/AgentObservation.vue`、Rustの `graph_reads/wire.rs`、TUIの `connection/tab/graph.rs` と `view/tab/graph.rs`。利用手順は `docs/agent-observation.md`。

## 型と現在性

ASCIIの`[a-z][a-z0-9_-]{0,31}`を表す共通の固定長 `AgentName` を使う。`model.rs::Agent` に `Option<AgentName>` を持たせ、物理検出器の出力は `None`、通常観測の組み立てでだけ現在名を付与する。JSONでは未命名時に `name` を省略し、命名済みの場合は最大32バイトの文字列として符号化する。`Agent` と `Reply` はCopyを維持できる。名前がある場合も状態・根拠・時刻の検証は現行のまま適用する。Rust/Vueで `Agent` の既存4キーと任意の `name` 1キーだけを許し、存在する `name` は書式と上限を検証して `null`・未知キーを拒否する。観測は4KiB・深さ4・48ノードの現行予算に収める。追加のJSON型はprotocolの `json` cfgへ置き、no-default-features経路を保つ。

名前表は名前から1件だけ参照できる。1 pane/runにつきライブ名と起動中予約はそれぞれ最大1件とし、サーバー全体でも各 `sodashitsu_domain::MAX_PANES` 件を上限とする（現在64、Webの対応上限は `workspacePaneLimit`）。ライブ行は割当てUUID、名前、現在のworkspace/pane/run/agent UUID、kind、鮮度、所有前面の `ProcessImage` を持つ。予約は起動UUID・名前・workspace/pane/run・期待kind・通常の接続・期限を持つ。一意性の確定は名前表の同じ短いmutex下で行う。明示解除で空き、同名の再指定または未命名の解除は無変更として既存名を返す。時刻・世代を更新する技術的な再観測を名前変更通知にしない。既存の表示は現在値の取得で更新する。

## 寿命と物理観測の返送

1. `State::agent_job` は現行どおりownerへ転送する。既存 `agents/resources.rs::Ticket` の有界workerが `probe.sample` の後、`Target::needs_image` から名前/予約のあるrunという条件を短く確認し、同じ採取へ `pin_images` する。名前表ロックを解放した上で採取し、SourceのguardはこのI/Oに持ち込まない（既存 `bind_notice_observation` はreadonlyの像採取だけを追加する例）。ownerの `Observation::finish` が `Target::with_current` の下で採取を確定する箇所では、既に取得済みのcandidate/像とmetadataを短く照合・確定するだけとし、worker開始やawaitを置かない。通常観測と採用した `ObservationReply::Graph` が同じ物理確定条件を用いる。Fork・completion・graph inputの専用観測結果を名前付与の証拠に流用しない。Caller用の `Reply` はownerで名前を合成してから通常のoneshotへ返す（`Hub::observe_agent` が受領してHTTPが符号化する）。Hub側だけに上書き処理を置かない。[採取と返送の一次照合 P7・P10](primary-notes.md)
2. 同じ像・前面・kindの fresh な通常観測で名前を表示できる。同runの別像・別kind、所有前面を離れたことが確定した観測、正常な新規採取で確認した `Unrecognized`、停止・閉鎖・run終了では解除する。`Unknown`/`Stale` や観測の期限切れでは確証があるまで表示と解決を止める。通常の観測キャッシュUUIDが期限だけで失効した場合は、同一の所有プロセスの像と前面を再検証できた次の観測だけに同じ名前を付ける。新しい表示用の観測UUIDをそのまま使い、以前のUUIDで開始した読み書きや起動の準備確認を貼り直さない。確認済みの交代後に古い行を復元しない。
3. owner終了とSlotのrun交代で該当runの名前と予約を消す。名前を保存へ書き込まないため再起動後は空になる。古い名前が競合した場合は必要な1件だけを通常の有界観測で確認する。別像・終了が確認できた場合は割当てUUIDを照合して解放する。確認不能なら占有を維持し、競合または観測不能を返す。名前だけの定期全pane走査は設けない。
4. 書き込みに相当する名前変更と予約確定は `Source`・普通grant・所有runの現在性を保持した後に名前表を更新する。名前表を保持したままSource・認証・プロセスを取り直さず、別担当への再検証や重い実行像確認を待たない。`PinnedActor::current` は前面と所属の最終確認に限り、実行像の同一性には既存有界workerの `ProcessImage` 確認を使う。`finish` で起動のgrantを検査するときは予約UUIDを先に短く読み、名前表を解放してからSourceの既存現在性の下で該当する通常grantを使い、名前表へ戻って同じ予約だけを消費する。Sourceの再取得と認証の再入を避け、返信や通知はguard解放後に行う。

## CLIとワイヤー

```text
sodactl agent rename PANE|@NAME (--name NAME|--clear) --url URL [--ca-file ABS]
sodactl agent start PANE --engine claude|codex [--name NAME] --url URL [--ca-file ABS] [--timeout MS] [-- ARG ...]
```

`read`、`wait`、`prompt`、`send-keys`、`rename` の対象に `@NAME` を使える。従来の完全pane UUIDと一意な4文字以上のUUID接頭辞は同じ意味とし、`@`の有無で解析を分ける。`start` は空shellのpane指定、`get`・`usage`・`subagents` は現在の明示ID指定を使う。`get` の通常観測には名前が含まれる。`list` は `agent.name` を表示する。

- 通常WS `agent_name_resolve {name}` は一度得た名前行に対して通常の有効観測を行い、同じ割当てUUIDかつ同じ物理担当であることを再照合して `{target:{workspace_id,pane_id,run_id,agent_id},name}` を返す。確認が終わる間に解放・再割当てされた名前は対象変更。返信後は名前を引き直さず、UUIDで固定する。`read` は既存画面取得の前後、`wait` は最初から各観測、`rename` は適用直前に同じ4UUIDを照合する。`prompt` と `send-keys` は `@NAME` の解決で得た `agent_id` をCLIに保持し、後続観測を `Some(expected_id)` で照合する。同じ4UUIDを既存の要求 `Target` に入れ、サーバーの既存送信口と実書込の照合を通す。UUID/prefix指定は現行どおり、解決した3UUIDに対する有効な観測で `agent_id` を一度確定する。既存の自ペイン保護と期限は名前参照でも適用する。
- 通常WS `agent_name_set {workspace_id,pane_id,run_id,agent_id,name}` の `name:null` は解除。未命名の初回も含め、`Context::bind_held` で通常Callerに限定した有界観測を行う。既存の `needs_image` に従い、この要求では名前・予約の有無にかかわらずworkerで `pin_images` を行う。対象UUIDと実行像を再確認し、ownerの適用時に同じgrant・run・instanceを照合して名前表を一回更新する。この像は名前メタデータの同一性確認のみに使う。返却は `{target,name,changed}`。CLIの成功JSONはこれを1行出力する。名前系のWS要求・返信は各1KiB以内。canonical UUID、重複・未知項目、余分な型を現行の閉じたJSON規則で検証する。
- CLIの名前操作は接続を含む10秒以内、名前解決を含む既存操作はそれぞれの現行の単調期限内。`AgentNameConflict`、`AgentNameNotFound`、対象変更、観測不能、通信結果不明を区別する。終了0は確定成功、1は競合・不在・変更・観測不能・期限・結果不明、2は引数不正、3は認証拒否。失敗時は既存stderr JSONとする。送信結果を持つ `start` と `prompt` は既存どおり確定・部分・不明を結果に残す。

## 起動時の初期名

1. `agent_start` の通常起動は現行の対象3UUID・engine・argvの5キー。名前付きの場合だけ `name` と `name_wait_ms` を両方追加する。片方だけの指定、`null`、未知キーを拒否する。名前付きの予約はサーバー受付を起点とし、CLIが送信直前に残時間として渡した `name_wait_ms`（1〜300000）を上限とする。要求12KiB・返信1KiBの現行上限を使う。不可逆入力前に通常grant・活性run・名前競合を確認し、起動UUIDで予約する。WS書込RPCの `Pending` gateは二段入力専用。初期名予約とその確定結果は元の通常WSの小さな接続内記録で保持する。書込RPCの完了とdropでは待機中の予約を閉じない。
2. コマンドが全書込と確定した時だけ、段別結果の確定点の単調時刻と合わせて予約を結合待ちにする。それ以前に採取を始めた証拠と、全書込を確定できない起動からは名前を付けない。結合待ちの最初の有効な担当観測をownerで処理し、同じrun・期待kindなら観測UUIDへ名前を移す。最初が別kindなら予約を終えて解放し、後の担当を採用し直さない。先に担当が変わったことが確認された場合も同じ。
3. 写し込んだ初期名と確定UUIDは、現在のライブ名とは別に起動の確定結果として元WSに置く。名前付きの書込返信に起動UUIDを含め、同じ通常WSの `agent_start_name_status {operation_id}` で `{target,operation_id, status, agent_id?, error?}` を取得する。状態は `pending`、`bound`、`failed`。`bound`だけagent UUID、`failed`だけ固定エラー名を添える。状況応答の通信喪失・照合不能・不正応答は、確定結果をまだ得ていなければCLI側の名前結果を `unknown` とする。CLIは書込RPCが返っても元WSを保持し、既存の通常観測で準備を調べ、確定結果のUUIDを最初の担当UUIDとして固定する。準備時の観測がこれと異なればwrite結果付きの失敗。既に同instanceの名前が変更・解除されても、確定結果を別actorへ付け直さない。
4. 全書込前の失敗、元WSの切断・失効、期限、run終了で未確定予約を正確な起動UUIDで解放する。接続内には一度に一つの有効な初期名起動記録を保持する。有効期限切れは読み取りと競合判定から除外し、元WSの記録はdropまたは期限で掃除する。名前が確定した後は待機だけの失敗・切断・期限でライブ名を解放しない。CLIの名前付き起動結果に `initial_name` を加える。確定時は `{status:"bound",name,agent_id}`、失敗が確認できた場合は `{status:"failed",name,error}`。予約が結合待ちへ進まなかったことが未書込・部分書込などの受領証から確定した場合だけ `{status:"not_started",name}`。送信後の応答喪失や不正な受領証などで全書込やサーバー側の確定を否定できない場合は `{status:"unknown",name}` とし、再送を行わない。ここでの名前結果とCLI自身が準備待機を始められたかは別に返す。名前指定なしでは `initial_name` を省略する。既に確定UUIDを得た後に準備や通信が失敗しても `bound` と既知の二段writeをそのまま返す。初期名とreadyは書込後に観測した対象へ結び付ける。個別コマンドとOS子プロセスの因果は扱わない。

名前付き起動の終了条件は次のとおり。全書込後の準備観測と初期名の状況照会は元の全体期限を共有する。

| 確認できた結果 | `readiness` | `initial_name` | 終了 |
| --- | --- | --- | --- |
| 二段とも全書込、名前確定、確定UUIDと同じ `idle` | `ready` | `bound` | 0 |
| `idle` を観測し、名前の状態が `pending` | 同じ期限内で照会を続ける | 確定待ち | 継続 |
| 名前の確定前にCLI期限に達した、または応答を確認できない | `failed` (`AgentNameOutcomeUnknown`) | `unknown` | 1 |
| サーバーの名前処理失敗を確認 | `failed` (`AgentNameAssignmentFailed`) | `failed` | 1 |
| 名前確定後の準備失敗、担当交代または通信喪失 | `failed` | `bound` | 1 |
| 認証拒否を確認 | `failed` (`AuthenticationError`) | 既知の `bound` は保持し、確定を否定できない場合は `unknown` | 3 |

CLI期限だけではサーバーでの未確定を断定しない。サーバーの相対期限と元WSの切断伝達に差があり、CLI期限より後に名前が確定する場合がある。送信前・未書込・部分書込を確定できる経路は、既存の起動結果と上記の `not_started` の規則を使う。

## 表示と予算

Webの担当情報は通常観測の `agent.name` を文字列として表示する。グラフの報告由来 `agent` とは別に有効な名前がある場合だけ `named_agent:{id,kind,name,expires_at,fresh_for_ms}` を `GraphRead` および `graph_screen_read` のpaneへ含める。active runが同じで、ownerが採用した現在の4UUID・kindと同じ名前行だけを投影する。報告kindとだけ照合して名前を結び付けない。TUIグラフとWebグラフは名前を物理担当のkindと組み合わせて表示し、pane labelや報告情報は現行どおり扱う。サーバーは既存の単調時計による鮮度期限から現在との差をミリ秒に切り捨てる。残りが0なら `named_agent` を省略し、正なら `fresh_for_ms`（1〜5000）として返す。Web/TUIは、応答に対応するグラフ要求の開始時点を自分の単調時計で記録し、その時点に `fresh_for_ms` を加えた期限まで名前を表示する。通信中の経過時間もその期限に含める。`expires_at` は有界な表示用情報とし、名前の表示期限の判断には使わない。既存の画面更新要求時に、必要な場合は名前を持つ候補だけ通常観測で更新する。候補の確認はHub内で待たず、既存の観測枠と画面要求の全体期限に収め、時間内に確認できない行では `named_agent` を省略する。グラフ用の新規全端末watchや定期走査は加えない。

グラフのRust/VueとTUIの `protocol::graph::GraphScreen` の厳密な形状を同期する。`named_agent` は活性terminalの任意1キーとし、存在時は閉じた5項目を検証する。IDは正規UUID、名前・kind・時刻は現行の有界値、`fresh_for_ms` は1〜5000の整数とし、`null` や未知キーは拒否する。最大64枠分を含めて既存frame上限（TUI 256KiB、通常管理WS `STATE_BYTES`）で符号化・読取できることを確認し、境界に達した場合は既存の上限エラーを使う。外部へOS像やプロセス情報を送らない。

## 受け入れ基準との対応

- AC1: 私有PTYの有効観測を入力に assign/rename/clear、形式違反・競合・古い4UUIDを試す。通常観測とCLI一覧、既存WebのDOMとTUIの表示結果に同じ名前を確認する。グラフ応答を遅らせたfixtureで、名前の表示が要求開始から残余鮮度を越えないことも確認する。
- AC2: 同じ所有像の更新、観測失効後の再確認、別像・停止/run交代・閉鎖・再起動を隔離fixtureに作り、名前の可視性と解放を確認する。並行要求の入力fixtureで同名を一つしか確保せず、同名指定や未命名の解除を無変更で返すことを確認する。
- AC3: 私有実shell、二段writeの受領証、全書込前後の順序付けた担当観測で事前予約、競合時の無入力、最初のkind、確定UUID、期限・切断・ready失敗時に残る名前とwrite結果を確認する。書込返信または状況応答を失う入力では `unknown` を確認し、既知の `bound` が後続通信失敗で消えないことも確認する。
- AC4: 厳密な型・規定上限の境界fixtureと普通のsessionを使う。UUID/prefixと`@NAME`、解決後の再割当て、readの前後、waitが別IDに移らないこと、prompt/keysの書込が別IDへ届かないことを確認する。
- AC5: 既存の実UID・私有HOME/state/loopbackにより配布CLI・実PTY・対象ブラウザDOM・実TUIの代表例をコミット済み別worktreeの正式smoke一回で確認し、観測対象と未確認範囲を文書化する。

## 作業の分け方

1. A1・A2と既存担当の命名/解決、普通観測と既存表示までを結線する。所有・一意性と表示ID相関を独立taskcheckで点検する。
2. A3の起動予約とCLIの名前参照を同じ機能へ結線する。不可逆入力の前後・期限・確定UUIDを独立taskcheckで点検する。
3. A4の隔離fixtureと利用手順を揃え、crossでは入口と契約だけを照合する。正式結合と独立最終レビューはwork単位で行う。
