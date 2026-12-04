# エージェント連携の状態確認

## 構成と既存の根拠

通常CLI → 既存の認証済み管理WS → Linuxサーバーの状態確認 → 有界のファイル・メタデータ読取 → 3種の結果、の一方向で完結する。接続管理・認証・配布・ペインの責務を動かさず、既存WSとworkerへ小さい読み取りを追加する。共有状態の遷移や新しい依存方向がないため、構成はこの文書にまとめる。

- プロトコルは `crates/protocol/src/agent_report.rs::ReportedEngine` の3種と `json::{Limits,parse}`、クライアントは `crates/management-client/src/lib.rs::Method` と `crates/sodactl/src/{main,ws_client,client}.rs`。既存の通常接続と表・JSONの使い分けを利用する。[研究 A1・一次 P1〜P3](research.md)
- `crates/persist/src/file.rs::{BoundedFile,ReadPolicy}` と `operation.rs::{OperationPool,Context}`、PATH予算は `crates/tasks/src/{limits,file}.rs` の `PATH_ENTRIES`、`PATH_BYTES`、`EXECUTABLE_BYTES` と `paths` を参照する。task launcherの検出契約は変えない。[研究 A2・一次 P6〜P7](primary-notes.md)
- `crates/server/src/runtime/{ws,lifecycle}.rs` と `ws/graph.rs` の通常 `ClientLease::grant`、`ConnectionGrant::{check,publish}` と有界応答を参照する。現行フックの根拠は `docs/agent-reports.md` と `crates/sodactl/src/agent_hook.rs`。matcherの既定値と非対応イベントは公式仕様による。[一次 P3〜P5、P8〜P9](primary-notes.md)

## インターフェース

- `sodactl agent integrations --url URL [--ca-file ABS] [--json]`。認証は現行と同じ `SODA_SESSION`。表は `kind / 実行ファイル / フック` の3列、JSONは下記結果を出す。正常な一覧の一部が `unknown` でも終了0。接続・権限・プロトコルや要求全体の失敗は既存CLIの失敗経路で非0とし、正常結果を出力しない。
- WSは `agent_integrations_status`、管理クライアントは `Method::AgentIntegrationsStatus`。要求 `params` は `{}` のみ。RPC本文は双方ともエンベロープ込み2 KiB以下。成功値のトップレベルは `agents` 1キー、その直下は必須の `claude`、`codex`、`copilot` の3キーとする。

  ```json
  {"agents":{"claude":{"cli":"detected","hook":"installed"},"codex":{"cli":"not_detected","hook":"needs_update"},"copilot":{"cli":"unknown","hook":"not_installed"}}}
  ```

  `cli` は `detected / not_detected / unknown`、`hook` は `installed / needs_update / not_installed / unknown`。未知・重複・欠落キー、null、別型、未知語彙を拒否する。表は3種を上の順に並べ、CLIは「あり／なし／不明」、フックは「導入済み／更新が必要／未導入／不明」とする。DTOはプロトコルの現行型に置く。

## サーバーでの読取

- サーバー起動時に固定する `RootSources` はプロセスの `PATH` と次表のユーザー設定パスを保持する。設定先の環境値が未設定または空なら絶対 `HOME` から既定パスを組み立てる。非空の指定が相対、NULあり、上限超過なら当該フックは不明。既定パスに必要な有効な `HOME` を取得できない場合も不明。パスは各4096 bytes以下とし、設定ファイル名を連結した結果にも適用する。要求やペインの環境、PJ、実行時cwdから探索先を決めない。fixtureは起動時に私有の `RootSources` を明示する。
- CLI側の候補名は `claude`、`codex`、`copilot`。PATHは64要素・合計64 KiB以下、空と相対要素を検索しない。候補パスは4096 bytes以下。通常の実行ファイルへのリンクを含めたメタデータを確認し、通常ファイルかつ実行ビットのいずれかがある場合は `detected`。検出できる候補がなく、探索中に権限やI/O・パス上限等で確認できない候補があれば `unknown`。すべて確認した場合の欠落・非ファイル・実行bitなしは `not_detected`。PATH自体の未設定・上限超過は全CLIを不明にする。 `detected` は静的な発見を表し、実行可否、ACL、CLIの認証は確認しない。
- フック読取は各ファイル256 KiB以下、計3ファイル。 `BoundedFile::open`、`ReadPolicy::private`、`read_stable` を使用する。指定ファイルの欠落（ENOENT）のみ未導入にできる。権限、末尾リンク、非通常ファイル、不適切な所有・mode、変更検出、その他の読取失敗は不明。現行の重複キー拒否付き厳密JSONを、ファイルごとに入力256 KiB・深さ32・ノード16,384で読む。
- サーバーに既定2枠の既存 `OperationPool` を1つ保持し、1要求1枠で即時入場する。満杯は `Busy`、受付から2秒の単調期限をworkerまで通し、期限超過・結果取得不能は要求全体を `Unavailable` とする。workerがブロックしても枠を実終了まで占有し、期限後に成功を公開しない。個々の読取失敗は上記の不明として他項目を続けられる。接続ごとに未完了は1件。WS側の処理は待機中も切断とgrant失効を扱い、取り消しは既存operation寿命に従う。
- bridgeおよび通常セッションのgrantを持たない接続は、調査を始める前に拒否する。通常 `grant.check()` の成功後にworkerへ渡し、読取中に認証やクライアント表のlockを保持しない。完了時も既存WSの通常grant付き非待機公開でセッションと接続の現在性を確認し、失効後の結果を出さない。入力gateやペイン認証には登録しない。

## 現行フック照合

| 種類 | 環境変数を基準にした設定先（未設定・空のときのHOMEからの位置） | 必須イベントと照合対象 | 現行コマンド形 |
| --- | --- | --- | --- |
| Claude Code | `CLAUDE_CONFIG_DIR/settings.json`（`.claude/settings.json`） | `SessionStart` は `startup\|resume\|clear\|compact\|fork` の各値、`Notification` は `idle_prompt`、`SessionEnd`、`UserPromptSubmit`、`SubagentStart`、`SubagentStop` は全対象 | `type: command`、`command: sodactl`、`args: ["agent","report-hook","--engine","claude"]` |
| Codex | `CODEX_HOME/hooks.json`（`.codex/hooks.json`） | `SessionStart` は `startup\|resume\|clear\|compact\|fork` の各値、`UserPromptSubmit`、`Stop`、`SessionEnd` は全対象 | `type: command`、`command: sodactl agent report-hook --engine codex`。 `Stop` のみ末尾に `; printf '{}\n'`（デコード後の値。JSON上ではバックスラッシュを二重に書く） |
| Copilot | `COPILOT_HOME/hooks/soda-agent-report.json`（`.copilot/hooks/soda-agent-report.json`） | `version: 1`、`sessionStart` | `type: command`、`bash: sodactl agent report-hook --engine copilot`。所定例の `timeoutSec: 10` を使用でき、タイムアウト調整値はコマンドの照合に使わない |

- Claude/Codexはルート `hooks` のイベントキーからグループ配列、各グループの `hooks` 配列中のコマンド項目を読む。matcherはグループ側で照合する。Copilotは `hooks.sessionStart` の直下のコマンド配列を読む。所定キーの欠落と空配列は対象項目なし。存在する所定コレクションが別型、所定matcherが別型、明示された対応範囲外のCopilotの版、構造不正や解析失敗は不明。無関係なキーや整形式の別フックを許容する。
- matcherを受け付けるイベントでは、省略、空文字、固定の普遍表現 `*` と `.*` を全対象として扱う。ASCIIの英数字・アンダースコア・ハイフンからなる語1つ、またはその語の単純な `|` 列は語の集合として読む。Claudeでは単純な `,` 列も許容し、語の周囲の空白を除く。Codexの式は空白を除かない。表の各値を、同じイベントに正しいコマンドがあるグループの集合の和で確認する。順序や重複は問わず、全対象のイベントには普遍matcherが必要。その他の式は解釈せず、既知の一致だけで要件を満たせないときに結果が変わり得れば不明とする。公式仕様でmatcherを無視するClaudeの `UserPromptSubmit` とCodexの `UserPromptSubmit`、`Stop` は、matcherが省略または文字列なら全対象として扱う。
- 配置違いを検出するため、ルート `hooks` 直下の各イベントについて、Claude/Codexはグループ配列→グループ直下の `hooks` 配列→コマンド項目、Copilotはイベント直下のコマンド配列を、同じJSON予算内で走査する。表にないイベントはこの既知の位置で痕跡だけを探し、そのイベントのschemaは検証しない。明示的な痕跡は、コマンド項目の `command="sodactl"` とargv先頭の `["agent","report-hook"]`、または `command`／`bash` の先頭3語がリテラルの `sodactl agent report-hook` のいずれか。語の区切りはASCII空白のみとし、導入済みの判定では表の固定コマンド形との完全一致を使う。説明欄や他コマンドの引数の一致は痕跡に含めない。
- 所定構造を読めるとき、表の全要件を確認できれば `installed`。結果を変え得る未解釈matcherなど、根拠が足りない場合は `unknown`。現行連携の痕跡があり、必須イベントやmatcherの被覆、argvや固定コマンドが不足していると確認できれば `needs_update`。対象の痕跡がなければ `not_installed`。CLI結果とは独立に計算する。

結果には固定語彙のみを含める。エラーと追加ログも固定コードとし、環境変数、OSパス、入力JSON・パーサーの原文、イベント名、CLI/フックの実行文字列、資格情報は返さない。プロセス起動、ファイル書込み、拡張実行、PTY、通知、監視は生じない。利用者向け文書では参照するユーザー設定とサーバーのPATH、手動手順、個別ペイン・PJ/managed層・信頼・実際の実行や報告を判定しないことを示す。

## 受け入れ基準との対応

- AC1: 私有のサーバー・管理セッション・専用CAを既存接続fixtureから供給する。CLI表と厳密JSON、通常WSのbridge・失効・不正形状の拒否を確認する。
- AC2: 明示 `RootSources` に、現行手順の3種のJSON、欠落・不完全・無関係の各フック、全対象・順序違いのmatcher、実行bit付きダミー・欠落候補を供給する。実行ファイルとフックの結果の独立性を確認する。
- AC3: 私有fixtureの権限・所有ポリシー違反、非通常ファイル、重複キー、サイズ超過、worker満杯・期限を使う。項目固有の不明と要求全体の非成功を区別する。
- AC4: 私有のダミーCLI／フックに起動時のマーカーを用意し、正常・失敗いずれでも起動しないことと設定前後を比較する。私有設定に置いた秘密値が結果・エラー・追加ログに出ず、CLIと報告の文書から手動作業へ進めることを確認する。

taskは実装・CLIと正式fixture・文書の2件を基本とする。DTOとmethod契約を先に固定し、サーバーとCLIをファイルの重複なしに分担できる。途中は判定・権限を中心とした限定試験、正式結線はコミット済み候補の別worktreeで一度確認する。
