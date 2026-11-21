# タスク · 追加エンジンの前面検出

固定TypeScript版の規則とfixtureを再利用する。T1からT3は現行の型・根拠、観測する情報、端末解析に関わるためタスク単位で独立点検する。T4は実入口の試験と文書を対象とし、全体crossで点検する。各タスクを検証してからローカルにコミットする。

- [x] T1: 固定ルールを取り込み、現在の画面・種類の観測とVueの受取りに結ぶ。
      対象: 固定TOMLと帰属、`crates/agent-observation/src/{detect,model}`、`web/src/agent-observation.ts`、既存の担当情報Vue、Vueビルドアセット。 [規則仕様](design.md#画面と規則)
      依存: なし
      AC: AC1, AC2, AC3
      点検: 6種類のkindを直接与えた規則評価とDTO・Vueを試す。同点と優先度、出所のルール順、regionとall/any/not、無一致と読込み失敗、kindとstate/evidenceの対応、Claude/Codexの入力に対する既存の境界を確認する。固定規則の全パターンが一度ずつコンパイルできること、Vueが同じ閉じたkind集合を読み、必要な既存ラベルを表示することを確認する。実プロセスからの追加識別はT2、Grokの題名と進捗の実取得はT3。
- [x] T2: 現行のPTY前面で追加の直接実行名と実Nodeラッパーを識別する。
      対象: `crates/pty/src/linux/observation/proc.rs` の有限prefixと観測、`crates/agent-observation/src/process.rs` の選択。 [プロセス名とラッパー](design.md#プロセス名とラッパー)
      依存: T1
      AC: AC1, AC3
      点検: 固定版にある直接名、Museの版付き名前、Bobの最初のNode script、Cursorの同梱Nodeと `exec -a`、許された単一オプションを試す。正規scriptの後ろの通常引数は種類の根拠に使わず、正規ラッパーは元の種類で観測する。無関係なNode scriptの後続引数だけに `bob` や `cursor-agent` が現れる場合はunrecognized。eval、途中で切れたargv、相対パスや親の差異、実行ファイルと名前の競合でラッパーを認識しない。前面の最外側と独立候補の競合を既存の実プロセスで照合する。
- [x] T3: 実端末の内部メタデータからGrokの題名と明示進捗を規則へ渡す。
      対象: `third_party/vte/src/ansi.rs` のOSC分岐、`third_party/alacritty_terminal/src/` のイベント、`crates/terminal/src/{events,metadata}.rs`、`crates/agent-observation/src/screen.rs`。 [画面と規則](design.md#画面と規則)
      依存: T1
      AC: AC2, AC3
      点検: 画面と題名に他の印が無い実VTで `9;4;1;-1` はGrokのworking、`9;4;0;0` はidle、別の有効な進捗と端末リセットはunknownになる。その他の負数・制御文字は印を作らない。表示用の通常数値は従来どおり描画に出て、明示resetで消える。`-1` は通常数値に変換しない。題名の上限と公開DTO、非Grokの画面判定、シンクロナス更新時の観測境界を確認する。
- [x] T4: 配布版の前面観測をローカル・実OpenSSH・既存Vueで確認する。
      対象: `scripts/smoke_agent_observation_runtime.py` と `scripts/smoke_agent_history.py::observe_retired_scope` に倣う隔離fixture、`scripts/smoke` とaidev起動確認、利用手順。 [実経路の試験](design.md#受け入れ基準と試験)
      依存: T2, T3
      AC: AC1, AC2, AC3
      点検: crossで実施する。配布版ローカルの6種、実OpenSSHのCopilot workingとGrok明示進捗、Museの同名新runに旧画面を使わず新入力でidleとなる順序、旧run409と旧scopeの拒否を観測する。キー集合と画面／題名／PID／argvの非公開、従来のClaude/Codex観測と入力、Vueで追加のkindを表示することを確かめる。

## 起動確認

今回の現行観測にローカル・実OpenSSHの隔離起動確認を追加する。既存の `--agent-observation-core`、`--agent-observation-runtime`、`--agent-observation-ui`、`--machine-operator-ready-screen` を使い、変更範囲の正規表現、PTY観測、端末のネイティブ解析、公開型とVueを確認する。
