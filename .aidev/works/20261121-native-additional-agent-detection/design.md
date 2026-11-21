# 仕様 · 追加エンジンの前面検出

## 観測の出力と権限

現行の `POST /api/v1/agents/observe` と機器のscope付き読取りを使う。応答version、現在runの照合、鮮度、公開フィールドは `crates/agent-observation/src/model.rs::Reply` と `crates/server/src/runtime/bridge/dispatch.rs` に従う。kindの値は `bob`、 `copilot`、 `agy`、 `muse`、 `grok`、 `cursor` を扱う。種類がある状態で画面根拠を得られなければ `observed/unknown/none`。前面候補の競合は `unknown` と `agent:null`、未識別は `unrecognized` と `agent:null`。

PTYランの前面プロセス群、個々の開始時刻、プロセスの同一性を既存の `ObservationProbe` で確認する。 `Agent::new` と状態のDTOで追加の可視根拠を扱う。入力の許可と会話の所有・再開は既存の各操作が判定する。 `editable_composer` は現在のClaude Code/Codexに限る。

`web/src/agent-observation.ts::agentSnapshot` も追加のkindと対応する状態を読取り、`web/src/components/AgentObservation.vue` の既存ラベル一覧に3種類の名前を足す。現在の画面レイアウトと操作を使う。配布アセットは通常のVueビルドから生成する。

## 固定入力

TypeScript版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/agent/agents.ts:55–151` を実行名に使う。Bobの実ラッパーは `ProcessMatcher.test.ts:98–110`、Cursorは `ProcessMatcher.ts:210–231` と `ProcessMatcher.test.ts:221–240`。

同じ版の `third_party/herdr/agent-detection/{github-copilot,antigravity,muse,grok,cursor}.toml` と `packages/server/assets/agent-detection/{bob,github-copilot-extra,antigravity-extra,muse-extra}.toml` を無改変で使う。試験画面は `packages/server/src/agent/{bobManifest,copilotManifest,antigravityManifest,MuseDetection,ManifestEngine}.test.ts` およびGrok・Cursorの当該TOMLの可視印から作る。Grokの題名と進捗は `grok.toml:33–38,77–113`。

## プロセス名とラッパー

- Linuxの実行ファイルのbasenameを固定版 `agents.ts` の6種の別名に照合する。Muse版付き実行名は `muse-bin-` の直後の数字で識別する。現行の実行ファイルとargv0・commの競合チェック、最外側の候補採用を使う。
- BobとCursorのラッパーはバイナリがNodeのときだけ、既存の有界な `cmdline` 読取りの先頭から確認する。Bobは絶対パスの `bin/bob` またはパッケージ `bobshell/dist/bob.js` を最初のscript引数として受ける。Cursorは最初のscript引数が絶対パスの `cursor-agent/versions/<version>/index.js`、Node実体は同じ親ディレクトリーの `node`。argv0には同梱Nodeまたは `cursor-agent`、scriptの前には省略可能な `--use-system-ca`。相対パス、制御文字、`.`・`..`、任意の先行オプションや評価式を対象から除く。
- 全引数を保存せず、限定された内部のラッパー種別だけをPTY観測結果に保持する。実行ファイルの確認、取得予算、現在runの確認と再選択防止は既存経路を使う。
- `crates/pty/src/linux/observation/proc.rs::{FILE_BYTES,PROCESS_LIMIT,THREAD_LIMIT,DEPTH_LIMIT,Budget}` の上限を使う。取得はファイル4KiBと末尾確認の1バイト、全取得128KiB、32プロセス、128スレッド、深さ8、開始から最長1秒。観測プロセスの情報取得に失敗した場合は `runtime/panes/owner/observation.rs` の現行の取得不能または期限の結果を使う。ラッパーの引数がprefix内で完結しない場合はラッパー種別の根拠を付けない。

## 画面と規則

- 上記の固定版のファイルを収録する。Apache-2.0のライセンスと帰属、元のコミットを記す。同じkindについてherdrの定義順の後に追補を加え、正規表現を最初に使うときに一度だけコンパイルする。 `crates/agent-observation/src/limits.rs` の24行、256列、8192セル、32KiBに従う。画面の取得上限を超えたときは表示の根拠を使わず、プロセスを認識できればkindと `unknown/none` を返す。
- ルールに使うregionは全体、下端の非空N行、入力枠直上の最後の非空行、題名、進捗。Bobの入力枠は固定版の水平線と枠の規則を使う。 `contains` は小文字で照合する。 `regex` はregion全体、`line_regex` は各式を同じregionのどれか一行に照合する。 `all`、`any`、`not` の評価を固定版と同じ順序で行う。
- `packages/server/src/terminal/Mirror.ts::bottomLines` と同じく、追加ルールの行は可視の物理行を使う。折り返しと観測範囲の外のカーソルがあっても、取得できた行とOSCを評価する。Claude/Codexの観測と指示で使う入力欄の幾何条件、同期更新中の取得拒否と既存上限を保つ。
- 一致した最も高い優先度の規則を選び、同点はデータで先に現れる規則を選ぶ。選んだ規則自身のstateと `visible_idle`、`visible_working`、`visible_blocker` が一致するときに根拠を返す。明示unknown、`skip_state_update`、一致なしは認識したkindを保持し、`unknown/none` を返す。
- 題名は `crates/terminal/src/metadata.rs::TITLE_BYTES` の4096バイトと制御文字の確認を通った値を内部で使う。Grokの進捗入力は既存OSCパーサーの処理点で、長さが固定の `9;4;1;-1` と `9;4;0;0` を区別する。そのほかの有効な進捗指定と端末リセットで観測値を解除する。観測値はrenderの数字に使う公開メタデータと分ける。規則の評価は固定版のregionに渡す `4;1;-1` と `4;0;0` に限る。状態の根拠となる画面と題名が空のときは、明示resetがidle、他の進捗指定で解除した後と端末リセット後がunknown。

## 受け入れ基準と試験

- AC1 — 6種の直接実行名を実PTYの前面で識別する。実Nodeを使ってBobの `node .../bin/bob` とCursorの同梱Node・`exec -a` を隔離し、`--use-system-ca`、argv0、script、親パス、Node評価式、任意の後続引数を個別に確認する。子と競合候補は実プロセスの親子・前面で区別する。
- AC2 — Bobの点字と選択、Copilotの帯と承認、agyの信頼、Museの待機、GrokのOSC、Cursorの停止ヒントを固定の画面例から取り出す。Copilotの規則を重ねてblockedを確認し、同点は順を反転する試験で確認する。Grokの進捗を `working`、明示resetを `idle`、別進捗または端末リセットの直後を `unknown` として実入力で観測する。縦24行を超える実PTYでカーソルが先頭のままGrokのOSCを送り、折り返し行を追加した後も作業中の根拠を返す。実PTYのMuseを旧runでidleにし、新runの同名kindがunknown、再入力でidleとなる順序を確かめる。
- AC3 — プログラムの配布ビルドから6種のローカル観測と、Copilotの `working`、Grokの明示進捗の `working` を実OpenSSHで確認する。キーは `version, workspace_id, pane_id, run_id, observed_at, expires_at, status, agent`、agent内部は `id, kind, state, evidence`。時刻・UUIDと個別enum、題名や画面の固有の値が無いことを確認する。旧runには409 `agent_changed`、旧物理接続のscopeには401、404または409で観測結果を返さないことを確かめる。既存の `--agent-observation-core`、`--agent-observation-runtime`、`--agent-observation-ui`、`--machine-operator-ready-screen` を通す。
