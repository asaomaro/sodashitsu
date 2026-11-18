# 調査メモ — エージェント報告

## 既存ソース

- Node側での機能面は `packages/server/src/agent/AgentReportSocket.ts` と `AgentIntegrationInstaller.ts`、現行Rustでは `crates/protocol/src/pane_invocation.rs`、`crates/server/src/runtime/{pane_invocation.rs,panes/{hub,owner}.rs}` と `crates/sodactl/src/pane_invocation.rs`。Rustの読み取り専用担当観測は `runtime/agents/{binding,resources}.rs`、`runtime/http/agents.rs`。旧方式のソケットや設定の変換を作らず、同じ機能をRustの現在仕様に結線する。
- 現在のRustソケットはLinuxの同UIDと現行runの個別認証を照合し、1接続1行1024バイト・期限2秒、待受16枠とHubへの投入16枠。状態照会は応答先が閉じた場合に破棄する。報告は小さい状態変更なので、Hubで採用した後に送信が途切れても状態は戻さないことを仕様に含める。コマンドは再送しない。既存の現在ペイン照会に新たなネットワーク動作を混ぜない。
- 認証可能なのはペインの現在のソケット・UID・実行材。フックから届いた識別子は、実エンジンの真正性・前面・実行の可否を保証しない。元々のRust観測も、実reportと状態推定を区別している。`Slot`で報告の寿命を実行に合わせ、通常終了・再開・削除で失効させる。HTTPは同じHubでIDとrunを確認できる。既存の観測レスポンスへ混在させる必要はない。
- 端末の外にある現在の環境設定は調査対象にせず、fixtureのHOME/エンジン入力/ペインで試験する。手動設定例は公開する。PATHで見つかる明示コマンドだけを動かす。

## 公式入力

- Claude Code は `SessionStart` の `source` として startup、resume、clear、compact、fork を受けられる。 `SessionEnd` は終了理由を追加する。両方とも標準入力の共通JSONに `session_id` と `hook_event_name` がある。ユーザー設定は通常 `~/.claude/settings.json`。現行のexecフォームではcommand/argsを分離できる。終了フックの既定予算は1.5秒で、まとめて伸ばさない設計をとる。[公式フック一覧](https://code.claude.com/docs/en/hooks)
- Codex は `SessionStart` で同じ5つのsource値を扱い、`SessionEnd` は現在reason other、メインのスレッドを対象とする。Codexの識別子例に `thr_123` があるため、Sodashitsu内部UUIDと混同せず、パスに解釈しない制限付きの不透明IDにする。ユーザーの `$CODEX_HOME/hooks.json` を公式方式として使い、通常のフック信頼確認は利用者のCodexにゆだねる。終了は同期で既定1秒である。stdoutは会話への入力になり得るため、レポートコマンドの出力は空にする。[公式フック一覧](https://learn.chatgpt.com/docs/hooks)
- 同一会話に同時に走るフックの完了順は保証されない。異なる会話の遅い終了で現在の会話を消さず、保持する状態は受理順と相関したIDに基づく。外部で実行中か、会話が再開可能かをそこから断定しない。

## 実行時間の試験

既存依存と同版のNix 0.31.3で、Linuxの標準入力に対する `poll` と `read` を確認した。実パイプの送信完了では2バイトとEOFを読み、改行途中で書き手を開いたままにすると100ms指定の期限で終了した（実測114ms）。Rustの安全なAPIから期限付き読取を構成でき、同期フックに別プロセス・補助スレッドは不要。プローブの時間は製品の性能測定に使わない。[実験コード](explorations/hook-poll/src/main.rs) [結果](explorations/hook-poll/result.json)

フックの入力は信頼できないので、JSONの入力バイト・節点数・重複の上限を持つ `crates/protocol/src/json.rs` を利用できる。STDINの読み取りを期限の内側にし、ソケット接続・応答までを同じ期限に含める。正確な入力上限と応答の形は設計で固定する。

## 実装アンカーと制約

- wireと既存上限は `crates/protocol/src/pane_invocation.rs`。現在ペインのCLIとUIDの確認は `crates/sodactl/src/pane_invocation.rs`。
- 実runと制御受付は `runtime/panes/{hub,owner}.rs`、Unixの接続は `runtime/pane_invocation.rs`、通常HTTPの認証境界は `runtime/http/agents.rs`。観測の物理IOは使わず、既存の通常認証と対象の選択条件を参照する。
- 現在のブリッジのルート表は `runtime/bridge/dispatch.rs`。HTTPの報告参照はローカル認証を明示し、別マシンの権限の追加は今回の条件に含めない。
- 実CLIへの公式図の入力は再現する。Claude/Codexの本物のアカウント、管理者のフック導入、エージェント実行、報告元エンジンの真正性はこの実験で確認していない。

T3点検ではpoll後に競合する読者がデータを取る場合を確認した。Linuxの `/proc/self/fd` から同じパイプの読取口を独立した状態フラグで開き、O_NONBLOCKが元stdinへ伝播しないことを実パイプの試験で確かめる。Codexのコマンド実行もパイプを使う。[Codex実装](https://github.com/openai/codex/blob/main/codex-rs/hooks/src/engine/command_runner.rs) [proc_pid_fd(5)](https://man7.org/linux/man-pages/man5/proc_pid_fd.5.html)
