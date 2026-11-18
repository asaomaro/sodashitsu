# 設計 — ペイン内のエージェント報告

Sodashitsuが起動したLinuxのペインで、Claude CodeとCodexの公式フックをRustのCLIに結線する。現在のペイン確認と同じローカル認証を通して、現行runの報告を保持する。通常ログイン済みHTTPの読取から、そのrunの報告状態を調べられるようにする。

## フックからの入力

- `sodactl agent report-hook --engine claude|codex` を一つのコマンドとする。引数はこの順序で、追加引数を拒否する。正規の現在ペイン環境があるLinuxでだけ標準入力を読む。正しいフック用引数は、環境がない・エラー・未対応OS・成功のどの場合もstdout/stderrを空とし終了0。コマンド名だけ一致する不正な引数は既定の入力エラー2にする。標準入力や相手から届いた値を出力しない。（AC1、AC2、AC5）
- 一回のフックを標準入力からソケットの応答終端まで500msで打ち切る。最初の32KiBまでを上限とし、EOFで一つのUTF-8 JSONオブジェクトを確定する。重複キー・深さ16・2048節点の上限と余剰データを検査する。Linuxのフックが渡すstdinパイプを対象とする。`/proc/self/fd` 経由で独立した非ブロッキング読取口を得て、pollとreadを行う。別の読者が先にデータを読んだ場合も期限を守り、元のstdinの状態フラグには触れない。パイプを開けない環境では無出力で終了する。再試行しない。現在ペイン状態確認の既存3秒制限は維持する。（AC1、AC2、AC4）
- 公式JSONの `hook_event_name` と `session_id` を読み、開始では `source` も読む。受け入れるイベントは `SessionStart` と `SessionEnd`。開始のsourceは startup、resume、clear、compact、fork のいずれか。終了理由は使わない。ほかのフィールドは公式JSONで増え得るため、有界デコーダーで検査したうえで該当項目だけ取り出す。cwd、ログのパス、会話、モデル、命令にはアクセスしない。IDはASCII英数、ハイフン、アンダースコアの1〜128バイトで、ファイルパスにも命令にも解釈しない。（AC1、AC2、AC3）

## ローカルの通信と状態

- 既存の抽象Unixソケット、カーネルUID、runの認証材、接続16枠・Hub仕事16枠、1接続1要求/応答・1KiB・サーバー側2秒を維持する。接続元の環境を検証したからといってサーバー側の照合を省かない。クライアントは応答を最後まで読む間、送信側を開いたままにする。（AC2、AC4、AC5）
- 共通DTOは現在の `status` に加え、トップレベル `operation:"agent_report"` と `event` を持つ要求を定義する。version、pane_id、run_id、capabilityは現在と同じ。開始イベントは `{"type":"start","engine":"claude"|"codex","session_id":"…","source":"…"}`、終了はtypeをendとしsourceを含めない。未知項目・値・型・重複・不正な長さを拒否する。承認は `{"version":1,"result":{"pane_id":"…","run_id":"…","accepted":true}}` とし、端末IDとrunを照合してから結果を扱う。既存のstatus応答・固定拒否・CLIの見た目は変更しない。応答は報告内容や認証材を含まない。（AC1、AC2、AC5）
- Hubのrunに一つ、未報告・報告済み・終了済みの状態を保持する。正しい現在runへの開始で種別・ID・sourceを更新する。終了は報告済みの種別とIDが一致するときだけ終了済みへ移す。他の場合は受理して状態を維持する。区別できない同じIDの前後は、Hubが認証と期限を確認して状態処理を確定する順で扱う。別接続のaccept順やエンジンがイベントを作った順は使わない。状態は永続化しない。終了中、制御受付終了、古いrunでは更新・開示できず、再起動と退役で以前の報告を解放する。（AC2、AC3、AC4）
- Hubに投入された処理は、応答先の残存・絶対期限・サービス状態・実runを確認してから採用する。採用はHubでの状態確定で、確定後の接続切断では巻き戻さない。同じ報告を自動再送しない。報告はペイン内の情報として扱い、プロセス身元の確認、入力許可、起動準備済みの判定には用いない。観測側の状態推定は既存仕様のまま維持する。（AC2、AC3、AC4）

## 通常ログイン後の読取

- `POST /api/v1/agents/reported` を通常HTTPの読取要求に使う。現在の `/api/v1/agents/observe` と同じ厳密なworkspace_id、pane_id、run_id、セッション認証、本文上限、固定エラーを使う。通常セッションの出所と選択した現行runをHub側で再確認し、物理観測やファイルIOを始めない。ブリッジ参加者は専用ルート表と通常HTTP側の境界から除く。未認証・各種要求の違いを既存のエラーに揃える。Linux以外ではこのルートは登録しない。（AC2、AC3、AC5）
- 応答はversion 1、workspace_id、pane_id、run_id、status、agent。statusはunreported、reported、ended。報告済みの場合のみagentにengine、session_id、sourceを返し、それ以外ではnull。古いrunと停止中は現在の報告を開示せず、実行変更の409。HTTPのルートは報告の書込みを受理しない。読み取りの入場は独立4枠、受理から2秒まで。Hubが受け取った状態で切断や期限を迎えた仕事は、実際の回収までこの枠を保持する。内容は通常のno-store応答で扱い、画面の推定観測に付け加えない。（AC3、AC4、AC5）

## 利用手順・検証

- Claude Codeの設定例でユーザー設定のcommand/args、Codexのユーザーhooks.jsonで固定コマンドと通常のフック信頼確認を案内する。SessionStartとSessionEndを既存の利用者フックに追加できる断片とする。Sodashitsuや他のプロセスは利用者のファイルを書き換えない。Linux、公式JSONを流すfixture、実エンジンやアカウントの未検証範囲を明示する。（AC1、AC5、AC6）
- 実サーバー、二つの実PTY、正規の公式形式を標準入力に持つ実sodactl、通常HTTP Cookie、実ブリッジ、期限付きパイプを隔離環境で検証する。AからBへ認証材を使う要求、未認証の読取、誤順序の終了、旧・停止run、リーク、過大/未完了行、既存statusと別の端末を観測する。同じフックで標準入力のEOFを遅らせた後にソケット応答も遅らせ、期限を取り直さず無出力・終了0になることを観測する。正例と主要防御の除去による負対照、別作業ツリーの配布用スモーク、独立レビューを実施する。（AC1〜AC6）

## 依拠する既存の事実

公式のイベント・STDIN・設定・同期終了の時間は [Claude Code](https://code.claude.com/docs/en/hooks) と [Codex](https://learn.chatgpt.com/docs/hooks) のリファレンスによる。ペイン用プロトコルと有界JSONは `crates/protocol/src/{pane_invocation,json}.rs`。既存の現行runと所有は `crates/server/src/runtime/panes/{hub,owner}.rs`。通常HTTPとブリッジは `crates/server/src/runtime/{http/agents,bridge/dispatch}.rs`。実パイプの実験と実装位置は [research.md](research.md) を参照。

## 受け入れ条件の索引

- AC1: 両エンジンの公式JSONを実端末の実CLIで受け、現行runで報告する。
- AC2: UnixのOS資格、個別の認証材、現在runを照合し、別のペインと不正な報告の影響を防ぐ。
- AC3: 通常ログインと現行runを使い、未報告／報告済み／終了済みと、遅れた終了による任意の変更がないことを観測する。
- AC4: 標準入力、接続、Hub、停止・再起動後の実終結と他のPTYの稼働を検証する。
- AC5: 通常HTTPの読取、ローカル書込み、ブリッジの境界を照合し、公式フック設定の手順を用意する。
- AC6: 隔離バイナリ、負対照、独立点検、利用手順を確認する。
