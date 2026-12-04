# 仕様 · 通常CLIから現在の担当へ指示を送る

## 方針と対象

通常管理WSに、既存のキー入力と同じ対象・権限の確認を使う `agent_prompt` を追加する。実端末での本文とEnterは `PromptAuthority::Local` を既存のprotected prompt経路につなぐ。CLIが書き込み結果を確認してから、必要に応じて同じ担当を観測する。Web/TUI、機器操作、予約、グラフ、デスクトップの入口と権限は現行のまま使う。

- プロトコルとクライアントは `crates/protocol/src/agent_prompt.rs`（新設）、`agent_keys.rs::{Target,Outcome}`、`crates/management-client/src/lib.rs::Method`。サーバーは `runtime/ws.rs::Method`・`runtime/ws/agent_keys.rs::Pending`、`runtime/panes/{mod.rs,hub.rs,agent_keys.rs}` と `owner.rs::{PromptAuthority,PromptVerification}`。
- CLIは `crates/sodactl/src/agent_prompt.rs`（新設）、`main.rs` のdispatch/help、`agent_keys.rs::reject_self` と `agent_monitor.rs` の有効観測・固定ID照合を必要な範囲で共有する。操作例は `docs/agent-observation.md` に追記する。

## 依拠する既存の事実

- [一次照合 P1–P6](primary-notes.md)。`graph_reads::current_fork_source` は全paneから一意な稼働端末を解決する。`agent_keys::reject_self` はローカルから呼ぶpaneの所有runと比較する。通常WSの `Pending` はdropで入力gateを失効させる。
- `BindingScope::{notice_actor,publish_run,run}` と `owner/observation.rs::{key_actor,PinnedActor}` は、対象の所有run・現在の接続とプロセスを確認する既存経路。`owner.rs::PromptVerification::{finish,review_output}` は本文とEnterを1秒間隔の追跡対象にし、入力中の画面を再確認する。`pty/src/linux/mod.rs::PendingInput::expected_bytes` はVTの貼り付け制御とEnterを含む。
- `management-client/src/lib.rs::Socket::call_with_start` は、送信前に開始できなかった場合と、フレームをバッファし得る段階以降で経路が失われた場合を区別する。`agent_monitor.rs::{observe,agent}` は観測期限と対象UUIDを確認する。

## CLIと結果

```text
sodactl agent prompt PANE --text TEXT --url URL [--ca-file ABS]
                      [--wait [--until idle|working|blocked] [--timeout MS]]
```

`PANE` は完全UUIDまたは全paneで一意な4文字以上の正規の接頭辞。引数と本文を接続前に検証する。本文は空白のみを拒否し、UTF-8で最大8192バイト。CR・LF・TAB以外のUnicode制御文字（ESC・DEL・C1を含む）を拒否する。CR・LF・TABを含む本文は、実ownerが貼り付けモードを確認できる場合に限る。本文の空白と改行を保持する。`--wait`の既定到達状態は`idle`。`--timeout` は--wait時の全体期限1〜600000ミリ秒（既定60000）で、接続・対象解決・送信・待機までを含む。--until/--timeoutは--waitなしでは拒否する。送信フェーズは接続準備から10秒まで、一回のサーバー書き込みは受付から4秒と結果回収の250msまで。CLIは未送信と送信後の不明を区別できる `call_with_start` の送信・返信期限を全体の送信期限内に収める。待機はコマンド開始時の全体期限の残りを使う。送信前に期限を迎えたら書き込まず、全書込確認後に迎えたら送信済み結果と待機失敗を返す。

通常の `SODA_SESSION`・URL・CA規則を使う。同一性の起点は1回のコマンド内で解決したrunと最初の有効な観測。CLIが得た4UUIDを明示する型付き送信で受付から書き込みまで固定する。利用者による対象指定は `PANE` とし、TS版 `--expect` の対象保護の目的は今回のコマンド内で行う4UUID照合で満たす。

- WS `agent_prompt` のparamsは `{workspace_id,pane_id,run_id,agent_id,text}` の固定形状。4UUIDは canonical・非nil・互いに異なる。未知項目・誤った型・サイズ超過を拒否する。エンベロープ上限24KiB、返信上限1KiB。
- 返信は `{target,expected_bytes,write}`。`target` は4UUID、`write` は既存の `Outcome` の `written{bytes}` / `partial{bytes}` / `unwritten` / `unknown`。PTYに受付けた場合の `expected_bytes` は本文+Enter（1バイト）、または本文+貼り付け開始/終了（計12バイト）+Enter。受付前に書き込みなしが確定した場合は `null` を許す。CLIが通信喪失からunknownを合成する場合もexpected_bytes:nullとする。written/partialは必ず有効なexpected_bytesが必要。CLIは応答のtarget完全一致、許容される期待数、`written` の一致・`partial` の正の厳密な下限と上限を検証する。
- CLIは対象を固定した送信の結果を `{version:1,target,expected_bytes,write,wait}` のJSON1行で返す。`wait` は `{status:"not_requested"}`、`{status:"not_started"}`、`{status:"reached",observation:Reply}`、`{status:"failed",error:エラー名}`。部分・不明でもその結果を返し、送信後待機が失敗しても `written` と待機エラーを返す。確実に送信前の入力・接続・対象解決エラーは通常のstderr JSONで返す。本文、端末の画面、認証情報、サーバーの未検証値を出力しない。
- 終了コードは `0`（全書込、任意待機を指定した場合は到達も確認）、`1`（未書込・部分・不明または実行/待機失敗）、`2`（引数・本文不正）、`3`（認証拒否）。認証失効が全書込確認後なら書き込み結果もstdoutに残し、wait.status:failed/error:AuthenticationErrorとして終了3にする。その他の待機失敗は終了1。

## 送信の振る舞い

1. CLIは普通のWSでpaneを解決し、既存の自端末確認と有効観測を通す。workspace/pane/run/agentを固定し、一度だけ送信する。サーバーは普通の接続という条件、caller/session、4UUIDを検証し、既存キー入力と同じ接続内pending枠を使う。
2. Hubはキー入力と同じ `bind`・`bind_held` で対象を再観測し、同じagent IDのClaude/Codexを確認する。`BindingScope::notice_actor` の前面proofとactor gateを取得し、LocalのHub jobに渡す。同じ活性run・空いている `active_prompt` を確認し、既存の `Handle::input_tracked` に投入する。選択したrunで採った手入力世代を照合する。既存入力ゲートのロック順を保つ。
3. `PromptAuthority::Local` は `binding.publish_run(&grant,None)` とactor gateで書き込み前の権限と対象を保持する。Ownerで前面proof、安定した空composerと貼り付けモードを確認してから、既存の `protected_text`、`guard_split_output`、`prepare_with` と `try_write_split_tracked_when` を用いる。本文が入った後の画面確認、手入力による失効、停止、前面の入れ替えを既存と同じ経路で扱う。画面の変化でEnterを止めた場合は、既に入った本文のバイト数を部分書込として返す。
4. `PendingInput` の結果で全書込・部分書込・未書込・不明を区別する。送信フレームをバッファし得る段階以降の通信・受領証喪失を `unknown` として扱う。確実な拒否と未書込は別担当に再解決せず終了する。部分・不明の後に再送や待機を行わない。全書込はPTYへの書き込み確認である。

## 待機の振る舞い

全書込の返信を検証した後で観測を開始する。同じrunと最初のagent UUIDを照合し、約500ms間隔で観測する。有効な `working` または `blocked` を一度以上観測するまで `idle` を到達扱いにしない。`working` または `blocked` 自体を到達条件に指定していれば、その条件に一致した活動観測で成功する。`State::Unknown` では待機を続け、担当の再確認不能・交代・run消失・認証喪失は失敗として終了する。活動を取り逃した場合は期限切れとし、全書込と観測結果を別々に残す。待機結果は指定した画面状態の観測であり、個別ジョブとの因果は追跡しない。

## 受け入れ基準との対応

- AC1: 別paneを持つ通常sessionと空composerのClaude/Codex実PTY fixtureから、解決と本文・Enterの回数を確認する。CLI/WSの入力fixtureでUTF-8、prefix衝突、自端末、非対応画面・modeの拒否を確認する。
- AC2: ownerの隔離fixtureから画面変化、手入力、失効、停止と交代を発生させ、受領証とPTYの実入力prefixを確認する。共有するagent keysの通常経路・既存protected promptの現在画面/前面変更の試験を対象とする。
- AC3: CLI fixtureの書き込み返信と順序づけた観測応答で、ACK直後のidle、活動後の到達、unknown・期限・失効・交代を確認する。送信済み結果を保持して追加送信がないことを観測する。
- AC4: protocol/management-client/CLIの有界入力・受領証のfixtureで上限、期限、認証経路、4UUID・期待バイト数の照合、JSONと終了コードを確認する。
- AC5: 既存の `scripts/smoke_cli_agent_keys.py` と `scripts/smoke_agent_monitor_cli.py` の隔離方式・実PTY fixtureを再利用する。コミット済み別worktreeで固定配布物による正式smokeを一度実行し、通常送信、活動後の任意待機、wait中のrun変更と書き込み結果を確認する。

## 作業の分け方

1. プロトコル・WS/owner・CLIを一緒に結線し、限定検証と対象同一性・入力の独立taskcheckを行う。変更crateの試験に加え、共有したagent keysとprotected prompt経路の関連試験を選ぶ。
2. 私有HOME・state・tmp・loopbackで実UIDを維持する正式smoke入口と利用手順を揃える。入口と契約をcrossで確認し、test工程で一回の正式結合を行う。
