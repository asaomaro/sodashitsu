# 仕様 — Linuxローカルの担当起動と前面観測

## 概要

通常CLIの空シェル起動と通常TUIグラフのペイン追加で、固定23種から担当を選べるようにする。起動、前面の種別観測、入力待ちの確認は従来の所有者が確定する。現在の担当種別と既存の命名・一覧・Web/TUI表示を接続する。 [要件](requirements.md) [調査](research.md) [決定 D1〜D3](decisions.md)

## 設計方針

- Rustでは対話起動と観測の種別を `protocol` の一つの有限型で表す。起動名・CLIの文字列・表示名の対応はその型に置き、派生する候補や検査で参照する。会話の `agent_report::Engine`、グラフの会話報告、通常タスクの `tasks::Kind` は現行の機能ごとの型を用いる。
- 現在のPTYが返す有限な実行像・wrapper証拠を、観測層が担当種別として解釈する依存方向を使う。既存の観測・名前・起動・グラフの所有と失効を通し、追加される型と証拠を各経路で照合する。 [D1・D2](decisions.md) [調査 F1–F8](research.md#判明した事実)

## 対象範囲

| 経路 | 変更箇所 |
| --- | --- |
| 通常CLI起動 | `protocol` の対話種別と `agent_start`、`management-client` の起動メソッド、`sodactl::agent_start`、serverの起動要求・名前予約、`tasks::file` の実行名解決 |
| 通常観測・名前と表示 | `pty` の観測用wrapper証拠、`agent-observation` の種別・manifest・画面採取、serverの名前・グラフ投影、既存Web観測・グラフdecoderと担当ラベル、TUIの担当ラベル |
| TUIグラフ起動 | `protocol::graph_pane`、serverの候補・起動準備、TUIの既存追加フォーム |

Linuxローカルの通常認証が対象。Webから新規ペインを作成する操作は、追加・起動・任意の監督線をまとめた `T13.03.other-controls` の残件に置く。 [D3](decisions.md) [一次照合 P16](primary-notes.md)

## 依拠する既存の事実

- `agent_start::Request` は固定項目と引数上限を検査し、CLIの `readiness` / `named_readiness` は全書き込み後に現在の対象を固定する。serverの `panes::agent_start` とownerの `start_shell_input` に前面照合・二段の入力・受領の処理がある。 [起動の型](../../../crates/protocol/src/agent_start.rs) [CLI](../../../crates/sodactl/src/agent_start.rs:110) [サーバー](../../../crates/server/src/runtime/panes/agent_start.rs) [owner](../../../crates/server/src/runtime/panes/owner/agent_start.rs)
- `tasks::file` の `InitialLaunch` は固定実行名のPATH解決、作業場所の保持と再照合、実spawnへの受け渡しを担う。グラフのopsは `graph_options` と既存の予約・追加・継続記録を経由する。 [初期起動](../../../crates/tasks/src/file.rs:207) [グラフの候補](../../../crates/server/src/runtime/operator_requests/graph.rs:765) [グラフの段階と所有](../20261203-native-tui-agent-graph/design.md#共有設定と既存タブへのペイン追加)
- PTYは所有前面の既存採取で `/proc` の実行像、argv0、`comm`、有限な `RuntimeWrapper` を返す。観測層に端末の画面判定とmanifest評価があり、`Capture` から `Screen::capture_observation` を使う。 `Screen::capture` と `capture_visible` には別の呼び出し条件がある。 [採取](../../../crates/pty/src/linux/observation/proc.rs) [wrapper](../../../crates/pty/src/linux/observation/wrapper.rs) [画面採取](../../../crates/agent-observation/src/screen.rs:15) [ownerによる要求処理](../../../crates/server/src/runtime/panes/owner/observation.rs:636)
- Webの `agentKinds` は観測応答と `named_agent` の両方で使われる。TUIのペイン追加は現時点でもフォームの一行に現在選択中の種類を表示する。 [Web観測](../../../web/src/agent-observation.ts) [Webグラフ](../../../web/src/agent-graph.ts) [TUIフォーム](../../../crates/tui/src/view/tab/graph/forms.rs:615)

## インターフェース / データ構造

- `protocol::agent_kind::AgentKind` は要件の23種を順序付きで列挙する。公開識別子・固定実行名・表示名を同じ表から取得し、CLIのparse、JSONの文字列検査、出力には同じ公開識別子を使う。 `cursor` の実行名は `cursor-agent`、`kiro` は `kiro-cli`。観測の `Kind`、グラフの `NamedKind` と名前予約の期待種別はこの型を参照し、Claude/Codex専用経路では既存 `Engine` から一方向に変換する。serdeは既存のJSON機能に従う。プロセス検出の別名は観測専用。 [固定表 P1](primary-notes.md)
- 通常CLIの `--engine`、管理WSの `agent_start` 要求・応答の `engine` を同じ型で検査する。WS応答は `target`、`engine`、`interrupt`、`command`、名前付きの `operation_id`。CLIは現行バージョンのJSONに `readiness` と名前指定時の `initial_name` を組み立てる。既存の `agent_start_name_status`、観測/名前API、認証、対象ID、入出力上限、終了コードを維持する。ヘルプの許可種別は同じ表を参照する。 [起動の型](../../../crates/protocol/src/agent_start.rs) [出力契約](../../../docs/agent-observation.md#空いている端末で担当を起動する)
- `InitialLaunch` は通常タスクの `Kind` を起動後に再利用する代わりに、再照合に必要な固定実行名を保持する。検索の本体は同じ実行名解決を通す。対話用コンストラクタは `AgentKind` の固定名を使い、通常タスクの準備済み指示は既存の `Kind::name` を持ち込む。既存の `Engine` を使う再開・MCP・fork等は現在の許可型を入口に保ち、二種からの変換だけを通す。利用者入力を実行名として受け取るコンストラクタは公開しない。 [実行名の検索と再照合](../../../crates/tasks/src/file.rs:164) [一次照合 P13](primary-notes.md)
- `graph_pane_options` の `engines` は `Vec<AgentKind>` とし、最大23件で重複を拒否する。空配列はshellだけを選べる状態。 `graph_pane_add.kind` はRustで `Shell | Agent(AgentKind)` と表し、JSONでは引き続き `"shell"` または公開種別の単一文字列とする。未知文字列、構造化値、選択したタブに発行された候補にない種別は拒否する。 `target_stamp`、既存UUID・要求の最大8KiB・結果型を維持する。 [現行の型と検査](../../../crates/protocol/src/graph_pane.rs)
- 観測応答の `agent.kind` とグラフの `named_agent.kind` は同じ既存キーで23種を受け入れる。 `state`、`evidence`、時刻、名前の構造は従来どおり。Webは既存 `agentKinds` と型付き表示名に23種を揃え、Rustと同じ固定集合であることを試験する。グラフの `agent` にある会話報告種別へ観測kindを流さない。 [一次照合 P14](primary-notes.md)

## 振る舞いの詳細

### 起動、入力結果と初期名

1. CLIは従来のペインUUIDまたは一意な接頭辞を解決し、対象runと入力を固定する。serverは通常認証、呼び出し元自身の除外、所有前面の対応シェル、競合、実行名と作業場所を検査する。PATHの絶対要素だけを探索し、候補検査はメタデータと正規化で行う。コマンド行には固定名から解決した絶対実行パスと個別に引用した各引数を用い、64引数、合計4000バイト、引用後4000バイトの上限を通す。
2. 名前付きなら不可逆の入力前に既存の一意名を予約する。既存ownerがCtrl+Cと行消去・コマンド・Enterを段別に受理し、手入力、run、前面、権限、期限を再確認する。確定した書き込み量を保持し、部分や不明の段を再送しない。両段の全書き込みを確認できた場合だけ通常観測で準備確認へ進む。
3. 同じrunの最初の有効な観測が指定種別なら、その担当UUIDを固定する。名前は同じ観測で確定し、`Idle` を待ってから名前を付ける必要はない。 `ready` は同じ担当UUIDの `Observed` かつ `Idle` を得た場合に返す。期限まで状態が判別できなければ、既存の準備失敗を返す。別種、交代、消失、失効では現在の対象へ付け替えない。確定済みの名前と入力の受領は、後続の準備失敗・通信不明でも保持し、未確定予約の解放は既存の規則に従う。 [起動・名前の現行契約](../../../docs/agent-observation.md)

### 前面プロセスの識別

- 直接実行は観測の `process::select` で、実行像のbasenameと固定実行名、および根拠のある観測専用の別名を照合する。Claude/Codexの既存の実行像規則と、argv0・commが相反する場合の拒否、複数の独立候補の曖昧判定を維持する。argv0・commの一致だけで一般ランタイムを担当にしない。 [既存の選別](../../../crates/agent-observation/src/process.rs) [比較 P4–P5・P8](primary-notes.md)
- Linuxの `proc::Names` と `RuntimeWrapper` の経路で、実ランタイムとscript・配布実行体、または下記の限定したtitleの組を検査する。PTYは既存Cargo依存のまま有限の証拠を返し、上位の観測層が `AgentKind` へ対応づける。scriptが残る形では、`cmdline` の4096バイト内でNUL終端した必要な引数だけを使い、eval、module起動、途中で切れた引数、後続の任意argvに含まれる名前を根拠から外す。 [採取・証拠の上限](../../../crates/pty/src/linux/observation/proc.rs) [既存wrapper](../../../crates/pty/src/linux/observation/wrapper.rs)
- Bob・Cursorの既存のNode規則を保つ。追加のNode/Bun形態では固定比較資料で判明したPi/Kimi/Qwen/Lettaの配布package末尾と該当する起動文法、Geminiの `@google/gemini-cli/dist/index.js` を引数のパス要素単位で照合する。Clineは公式のNode launcherと配布packageの `bin/.cline` / platform packageの `bin/cline` に対応する実行像・起動形態を使う。packageを特定できない `.cline`、`index.js`、開発用 `src/index.ts` を根拠にしない。HermesはPythonの実行像と標準の `hermes` console scriptが最初のscriptである条件を合わせる。固定資料に根拠のある形態だけを受理し、対応しない実行形態は識別不能として返す。 [P7–P8・P17](primary-notes.md)
- title書き換え後の証拠はPiのNodeと `pi`、HermesのPythonと `hermes` の組だけに対応する。実行像でランタイムを確認し、同じ4096バイト予算内で `cmdline` のEOFを確認したうえで、最初のNUL終端引数が既定titleと完全一致し、残りがNULだけで、`comm` も同じtitleと一致するときに限る。 `Process::names` の `comm` 採取後に組を判定し、同一プロセスの照合を通した結果だけを返す。別ランタイム、`comm` の不一致、後続の非空引数、EOF未確認・未終端は証拠なしとする。消された引数を復元・推測しない。titleは前面種別の推定材料であり、配布元の暗号的な証明や通常grantの認証には使わない。 [採取の実装](../../../crates/pty/src/linux/observation/proc.rs) [公式資料と採取実測 P18](primary-notes.md)
- 所有PTYのrun・session・tty・前面group・実行像、観測採用時の期限と画面改訂は既存の照合を通す。観測で獲得した種類・状態の表示によって、会話報告、承認返信、自動指示送信、再開権限を広げない。 [観測の境界](../../../docs/agent-observation.md)

### 画面の根拠と上限

- 固定herdrから追加15種分を既存のmanifest evaluatorへ登録し、現行のNOTICE/LICENSEと参照リビジョンを記録する。全追加ファイルのコンパイルを確認する。状態判定は現行の可視フラグとゲートによる。非一致・根拠不足は `Evidence::None`、型が判別できても状態は `Unknown`。Pi、Gemini、OpenCode、Kimi、Droid、Kilo、Qoder CLIに入力待ちの新規推定は追加しない。 [P9・P11–P12](primary-notes.md)
- 通常観測は既存の末尾24行の範囲とcursor・wrap判定を保ち、同じ画面の直前最大6行をQwenの評価用に採取する。既存24行と追加行は合わせて列256、セル8192、UTF-8 32KiB以内。追加行が予算・採取条件に収まらない場合は24行の有効な観測を使い、Qwenの拡張範囲を要する判定は根拠なしとする。 `Screen::capture` と `capture_visible` の入力欄・全可視行の契約を保つ。
- manifestのregion検査で最大30行を受理し、Qwenの `bottom_non_empty_lines(30)` は同一採取の現在画面の末尾最大30行から非空行を選ぶ。通常観測ではQwen以外の担当に末尾24行を使う。4KiBの観測JSON上限、時刻と期限の照合は現行どおり。 [採取と上限](../../../crates/agent-observation/src/screen.rs) [P15](primary-notes.md)

### グラフの候補と既存UI

- サーバーは発行する対象スタンプに対応する作業場所を既存の通常grantで確認し、固定表の順に現在のPATHから利用可能な候補を一回の既存ワーカー・期限・起動枠内で調べる。確定時に発行済みの候補、対象スタンプ、現在のgrantと作業場所を照合し、POSIX shellまたは選択した型で既存の作成・直接spawnへ渡す。プロセスの起動後に監督線を独立の段階として扱い、同一操作の受領・重複・継続条件を維持する。 [候補と受付の現行経路](../../../crates/server/src/runtime/operator_requests/graph.rs)
- TUIは既存フォームの種類欄に一度に一候補を出し、shellとサーバーの候補を同じキーで巡回する。追加先が変われば候補を取り直し、旧indexの別種への読み替えを防ぐ。確認画面は追加先・種別・監督役を確認できる既存の確定段階を使う。結果欄は作成・起動・監督線を表示し、新規ペインの入力待ちは通常観測の状態で示す。Webは既存 `AgentObservation.vue` の表示名を受容集合に揃え、名前・状態・有効期限を既存のdialogで表示する。両画面とも既存のキー・取消・フォーカス・PTY入力の境界を使う。 [TUIフォーム](../../../crates/tui/src/view/tab/graph/forms.rs) [Web担当情報](../../../web/src/components/AgentObservation.vue) [既存UIの操作](research.md#表示の境界と既存操作q3q4)

## ドメイン固有の考慮

- 取り込む証拠は専用の実UID・HOME・state・PATH・port・PTYで確認する。procや画面は読めた範囲の証拠として使い、実サービスへのログイン・モデル準備・処理完了、書き込んだコマンドとのOS上の因果を主張しない。
- 実装・検証を、種別と対話起動、前面・画面観測、既存UIと利用経路の結合の通常3項目でまとめられる。境界は既存の `protocol` → 利用crate、PTY → 観測の関係をそのまま用いる。新規の所有者・依存方向・永続化はこの設計に必要ない。 [PJの進め方](../../../AGENTS.md)

## エラー処理 / 異常系

| 入力または事象 | 返す結果 |
| --- | --- |
| CLI/WSの未知kind、パスの指定、超過・制御文字、偽の対象 | 既存の入力不正または対象・権限エラー。端末へ入力しない |
| 前面変更・手入力・失効、段の部分書き込み、応答喪失 | 未適用の段を止め、既知の `written` / `partial` / `unwritten` と確定できない `unknown` を保持。自動再送しない |
| kindが判明し、画面証拠なし | `Observed` の種別と状態 `Unknown` を返す。CLIで同じ対象が期限まで `Idle` にならなければ `AgentReadinessTimeout`。名前の確定可否は既存の名前照会結果で判断 |
| 別種・前面の曖昧さ・対象消失・古い観測 | 既存の対象変更・確認不能・期限・失効の分類に従う。別担当へ準備確認、名前、入力を転用しない |
| グラフの候補不整合、作成後の起動失敗、応答不明 | 既存の拒否または該当段階の結果と既知のペインを返し、確実な失敗だけが従来の明示的な継続の対象 |

## 受け入れ基準との対応

- AC1: 固定表をRustの種別・実行名・要求/RPCの往復へ入力し、全23種と2例外、候補外文字列を確認する。既存 `smoke_cli_agent_start.py` の実シェルと受信fixtureへ空引数・特殊文字を渡す。
- AC2: 同じ実シェルと既存の段間干渉fixture、通常認証と失効のWS試験を使う。段別の受領、旧run・前面・自ペイン・無資格の拒否、既知の効果を確認する。
- AC3: 各固定種別の実行名、根拠のあるwrapper形態、追加15種の固定manifestの入力を、既存のPTY採取・評価試験へ与える。Pi・Hermesの単一titleと、別ランタイム・不一致 `comm`・後続の非空引数・未終端・予算内でのEOF未確認の各拒否例を含める。Qwenの24行を超えた位置の証拠と予算内外、Claude/Codexの既存の `ready`、追加種別の明示 `idle`、証拠がない場合のCLI期限切れを確認する。
- AC4: 実CLIの初期名fixtureに追加種別と既存名の競合、別種と担当交代を入力する。準備未確認でも確定した名前、開始前の拒否と確定済みの入力結果を確認する。
- AC5: 隔離PTYの追加種別を通常観測し、実CLIの `list/read/wait/rename` へペイン指定と `@NAME` を入力する。名前の解除、期限、旧担当の拒否は既存の命名fixtureで確認する。
- AC6: 同じ追加種別の観測・名前を、厳密なWeb decoderと配信済みの担当情報、通常TUIのグラフ表示に入力する。対象変更や期限後の旧名・旧種別に対する既存の表示破棄を確認する。
- AC7: 隔離PATHにインストール済みの追加種別、未導入種別、shellを用意する。通常TUIの既存グラフで候補・確定・起動・監督の段階を実TTYで確認し、別の通常観測で新規ペインの種別と状態を確かめる。
- AC-I1: 既存ブラウザ試験と実TTYへ［担当情報］の開閉、`Ctrl+B a` とグラフの `a`、閉じる/各Escapeを入力し、起点とグラフへの復帰を確認する。
- AC-I2: 候補の巡回、確認前の取消、別のEnterでの確定を実TTYへ入力する。取消までペインが増えず、確定後は既存の段階結果を読めることを確認する。Webの［更新］は現在の担当を再観測する。
- AC-I3: ブラウザのTab・Enter/Space・Escapeと、実TTYのTab・矢印・Enter/Space・Escだけで対応操作を通す。
- AC-I4: Webの選択変更とTUIの別フォームへの離脱を、結果の遅延中に入力する。表示・選択・フォーカスの既存の復帰先を確認する。
- AC-I5: 開いている情報画面・フォームへキー・貼り付けと対応するホイールを入力する。背景PTYと、閉じた後の選択操作に届く入力を観測する。

検証は変更した型・観測・サーバー経路と既存Web/TUIの影響箇所に絞る。 [調査の実装・試験アンカー](research.md#実装アンカー) を使い、途中は追加動作と安全境界の限定確認を行う。正式結合はコミット済みの外部worktreeで固定した `soda`、`sodactl`、配信Webを用いる一回にまとめ、同じ候補でCLI・実PTY・通常TUI・ブラウザーを確認する。独立タスク点検は起動・観測・名前の所有境界へ掛け、変更差分全体の独立最終レビューへ引き継ぐ。 [PJの検証方針](../../../AGENTS.md)
