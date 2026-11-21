# 調査 · 追加エンジンの前面検出

参照固定版は `/workspaces/sodashitsu-main-live-assistant-agents` の `176b20258b2082fa92b70abebc07e08e3023caef`。対象はT8.08の前面検出。

## 元の規則とfixture

- `packages/server/src/agent/agents.ts:55–151` はkindの別名、正規化と数字で始まるMuseの版付き実行名を扱う。`ProcessMatcher.test.ts:98–110` の実Bobは `node <prefix>/bin/bob` とその直の子。`ProcessMatcher.ts:210–231` はCursor同梱Nodeの `cursor-agent/versions/<version>/index.js`、同じ親のruntime、任意の `--use-system-ca`、Linuxの `exec -a cursor-agent` の順序を検査する。
- `third_party/herdr/README.md` では取得元 `da6bcd5969779bfe0396bcf89a8025d4375d611e`、Apache-2.0、無改変のルールデータ、TypeScriptへ移植した関数を記録する。対象のherdr 5ファイルと本製品のBobおよび追補3ファイルを、既存の順で利用できる。帰属表示と同梱のライセンスを引き継ぐ。
- `packages/server/src/agent/ManifestEngine.ts::evaluate` はregionの文字列を取り、contains、全体regex、行regex、all、any、notを評価する。同じ優先度では先に定義した規則を使う。可視根拠は一致した規則自身のフラグを使う。固定版の無一致のidleは、Rustの前面観測が使う未知状態と異なる。Rustの参照要件 `20261117-native-agent-observation/research.md` F7は、明示的な証拠を扱う現在の制約とその根拠を記録する。
- 9ファイルの対象regionは `whole_recent`、`bottom_non_empty_lines(n)`、Bobの `last_non_empty_above_prompt_box`、Grokの `osc_title` と `osc_progress`。PythonのTOML抽出とローカルのRust `regex 1.13.1` で、これらの式を23本すべて無改変でコンパイルした。 `23 expressions checked, 0 failing`。 `toml 1.2.1+spec-1.1.0` とregexはローカルで取得済み。
- `packages/server/src/agent/{bobManifest,copilotManifest,antigravityManifest,MuseDetection}.test.ts` に、Bobの英日スピナーと選択肢、Copilotの送信直後の帯と承認、agyのworkspace trust、Muse 1.4の待機欄がある。 `ManifestEngine.test.ts:152–229` は高優先のblockedと同点の順序を独立に検証する。

## Rustの既存入口

- `crates/agent-observation/src/process.rs` は前面候補を最外側で選び、実行名でMuse・agy・Copilotを識別する。 `tracker.rs:125–137` ではidentityと状態の根拠を分ける。競合はunknownかつagent無し。 `model.rs::Agent::new` と `detect.rs` は画面証拠を現時点でClaude/Codexに限る。 `editable_composer` と各入力の条件は表示観測から独立している。
- `crates/pty/src/linux/observation/proc.rs::names` は現在のrunとpidの同一性を確認し、`/proc/<pid>/cmdline` の有限なprefixからargv0を採る。固定版の限定されたNodeラッパーに必要な先頭部分を、同じ読取りから最小限の内部の識別結果に変換できる。
- `crates/agent-observation/src/screen.rs` の既存上限は24行、最大8192 cells・32KiB。 `crates/terminal/src/metadata.rs` のタイトルは長さと制御文字を制限する。 `third_party/vte/src/ansi.rs:1399–1406` は数値0–100を採るのでGrokの `OSC 9;4;1;-1` は現行metadataに届かない。state 0は表示上 `None` へ変換され、明示resetと既定が同値になる。Grokの規則で必要な二つの正確な入力について、既存parserの処理点から内部に観測事実を渡せる。
- `crates/server/src/runtime/bridge/dispatch.rs:72` は既存のterminal client接続で `/api/v1/agents/observe` を通す。 `scripts/smoke_agent_observation_runtime.py` は実PTYにANSI入力を送り、実HTTP、日本語入力以外の既存画面判定、現行runと切替を照合する。 `scripts/smoke_agent_history.py::observe_retired_scope` は失効済み接続の拒否を確認する。実CLIそのものの起動を要しない6種の描画fixtureを同じ隔離サーバーで扱える。

## 後続との接点

会話と利用状況の取得元は別に検証する。固定版 `packages/server/src/composeServer.ts:701–715` にBob、Copilot、agy、Muse、Grok、Cursorの異なるアダプターがある。今回追加する種類は利用量フィールドや会話へのアクセスの根拠には使わず、追加の表示観測として扱う。
