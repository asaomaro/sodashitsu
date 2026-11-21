# 要件 · 追加エンジンの前面検出

## 背景

Rust版の実PTYによる観測はClaude CodeとCodexの画面状態、Muse Code・Antigravity CLI・GitHub Copilot CLIの一部実行名までを扱う。固定TypeScript版には、これら3種に加えてBob Shell、Grok CLI、Cursor Agentの実行名と端末上の判定規則がある。

## 目的

利用者がローカルまたは機器接続先で複数のエージェントを使うとき、各ペインの前面の種類と根拠のある状態が分かる。親の詳細項目T8.08のうち前面検出を受け入れる。

## ユーザーストーリー

- US1 · 複数のペインを使う利用者として、Bob Shell、GitHub Copilot CLI、Antigravity CLI、Muse Code、Grok CLI、Cursor Agentのどれが動いているかを区別したい。作業を確認する前に、一つずつペインを開く手間を減らせる。（AC1、AC3）
- US2 · ローカルと接続先で承認待ちや作業中を見分けたい。状態の根拠が足りないときは、待機と誤認して別の操作を進めずに済む。（AC2、AC3）

## 対象範囲

- 現在の実行プロセスの種類と端末上の状態を、既存の現行観測APIで返す。固定TypeScript版が扱う上記6種の別名と実ラッパー、herdrの規則とSodashitsuの追補を照合する。
- 会話の出所・本文、利用量、アカウント枠はT8.08の後続作業に属する。追加の画面UIは上位計画の表示工程に属する。

## 試験入力の出所

- 固定TypeScript版は `176b20258b2082fa92b70abebc07e08e3023caef`。別名・Museの版付き実行名は `packages/server/src/agent/agents.ts:55–120`。BobのNodeラッパーは同ディレクトリーの `ProcessMatcher.test.ts:100–110`、Cursorは `ProcessMatcher.ts:210–229` と `ProcessMatcher.test.ts:221–240`。
- 画面の入力は固定版の `third_party/herdr/agent-detection/{github-copilot,antigravity,muse,grok,cursor}.toml`、 `packages/server/assets/agent-detection/{bob,github-copilot-extra,antigravity-extra,muse-extra}.toml`。具体例は `packages/server/src/agent/{bobManifest,copilotManifest,antigravityManifest,MuseDetection}.test.ts`。Grokの題名 `Action Required` と `OSC 9;4;1;-1`・`OSC 9;4;0;0` は `third_party/herdr/agent-detection/grok.toml:33–38,77–113`。ネスト・優先度・同点の例は `packages/server/src/agent/ManifestEngine.test.ts:152–229`。
- 配布版の観測と既存形はRust版の `scripts/smoke_agent_observation_runtime.py:109–174`。Claude CodeとCodexの実PTYの既存入力・観測は `scripts/smoke --agent-observation-core`、`--agent-observation-runtime`、`--machine-operator-ready-screen`。旧scopeの停止は `scripts/smoke_agent_history.py::observe_retired_scope` を参照する。

## 機能と制約

- 既存PTYの現在runと対応する前面のジョブを識別する。一般のランタイムや子エージェントまで同じペインの所有と推定することを避ける。固定版が明示するBob ShellとCursor Agentの実ラッパーも扱う。
- 固定版が使う可視証拠を用い、作業中・承認待ち・根拠のある待機を区別する。種類が確定し、状態の裏付けが無いときは `status=observed`、種類を保持して `state=unknown` と `evidence=none`。前面の候補が競合したときは `status=unknown` と `agent=null`。Grokの対応するタイトルと進捗の現行表示も照合する。
- 現行の取得時間、プロセス数、画面の行数・バイト数を上限とする。応答に公開するものは現行の識別子、状態、根拠の種別と時刻に限る。画面本文、題名、PID、コマンド引数は内部の観測に限る。
- 指示・再開・会話の権限は各操作に既にある独立条件で決まる。Claude CodeとCodexの現在の観測と入力経路を検証する。

## 受け入れ基準

- [ ] AC1: 上記6種の実行名を隔離PTYで起こし、現在runの種類として観測する。Bob ShellとCursor Agentは固定版の実ラッパーを含める。同名を任意のNode引数に置いても `unrecognized` とし、別種類の子を起動した前面で最外側を採る。独立した2候補が競合する場合は `unknown` と `agent=null`。
- [ ] AC2: 上記6種の固定例を入力し、作業中・承認待ち・明示的な待機と状態根拠の無い画面を検証する。Copilotの承認UIと `◎ Working` の両方が見える場合は優先度の高い `blocked`、合成fixtureの同点は先に定義した規則が勝つ。Museの待機画面を描いたrunを置き換え、新runでMuseが前面として認識された直後は `state=unknown` と `evidence=none`、新しい待機画面を描いた後は `state=idle` となる。
- [ ] AC3: 配布ビルドの現行観測APIをローカルで6種、実OpenSSHでCopilotの作業中とGrokの明示進捗で検証する。公開欄は `version, workspace_id, pane_id, run_id, observed_at, expires_at, status, agent`、 `agent` は `id, kind, state, evidence`。画面本文・題名・PID・引数の出力が無いことを確かめる。ローカルの旧runで409 `agent_changed`、失効したSSHの旧scopeで非成功と観測結果を返さないことを確認する。上記の既存試験でClaude Code・Codexも確認する。
