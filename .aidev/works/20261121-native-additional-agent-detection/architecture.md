# 構造 · 追加エンジンの前面検出

## データと依存

```mermaid
flowchart LR
  Rules["固定版のTOML規則と帰属"] --> Eval["agent-observation 規則評価"]
  P["PTY前面の実行名・有界なランタイム種別"] --> Track["agent-observation 前面候補の選択"]
  Term["端末画面・内部の題名と進捗"] --> Eval
  Track --> Eval
  Eval --> Dto["現行の観測DTO"]
  Dto --> Owner["ペイン所有者の現在run・画面判定"]
  Owner --> Api["通常HTTP・同じ機器scope"]
  Api --> Vue["既存の担当情報画面"]
```

- `crates/pty` の前面観測は現在の実行ファイルと有限prefixを収集する。ラッパーの文法は実行名との合わせ方を一箇所に置き、観測で使う固定されたBob/Cursorの識別情報を上へ渡す。ライブラリー間の循環を避けるため、PTYはプロトコルkindを参照しない。非Linux側は既存のUnsupported観測に合わせる。
- `vte` のOSC progress分岐は既存の数値イベントと、明示された `-1` と `0` の観測イベントを区別する。`crates/terminal` の既存のイベント受取りでGrokの状態に使える二値を内部メタデータに残す。通常の有効な数値の進捗と端末リセットは端末表示を更新し、該当する場合は内部メタデータを消す。
- `agent-observation` は前面の候補を選び、現在の端末だけを参照する。Claude/Codexの画面判定は `detect.rs` の現在の関数を使う。追加6種は固定規則を種別ごとに用意し、初回だけ構文確認とregexコンパイルを行う。規則の読込みに失敗したときは認識済みのkindを保持し、`state=unknown`、`evidence=none` を返す。
- `crates/server/src/runtime/panes/owner/observation.rs` が保持するrunと画面のrevisionで、返信の現行性を確認する。通常HTTPと機器中継は現行の同じ要求型・応答型を使う。DTOを見るVueはschemaのkind追加と既存ラベルの補足で結線する。現在のkind一覧とstate/evidenceの対応はRustとTypeScriptで照合する。
- `editable_composer` と既存の担当指示はClaude Code/Codexの空入力欄を根拠にする。観測用の追加kindや規則は、端末入力許可を発行する経路に渡さない。

## 検証の境界

- AC1を [設計の実行名とラッパーの試験](design.md#受け入れ基準と試験) と `crates/pty/src/linux/observation/tests.rs` の実前面fixtureを使い、プロセスの直接名、ラッパー、最外側・競合の選択で観測する。
- AC2を [固定入力](design.md#固定入力) の規則と実VTの題名・進捗・画面遷移で観測する。壊れたルールの読込みは当該kindの `unknown/none` を使い、同名の新runで以前の画面が使われないことを確認する。
- AC3は [設計の実経路の試験](design.md#受け入れ基準と試験) のとおり同じ配布ビルドでローカルと実OpenSSHの現在run・対象を照合する。旧runは `scripts/smoke_agent_observation_runtime.py` と同じ通常観測、失効したscopeは `scripts/smoke_agent_history.py::observe_retired_scope` と同じ物理切断と再選択を用いる。Vueの受理・状態対応は `web/tests/agent-observation.test.ts` と `--agent-observation-ui` で検証する。
