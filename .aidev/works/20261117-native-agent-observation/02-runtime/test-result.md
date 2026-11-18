# 実装中の検証記録

## T1: caller / Source / admission / actual IO

- private HOME/TMPDIR/PATH、専用 StateFiles/auth/controller/PTY を使用。実稼働 state / CLI / credential 不使用。
- exact source 復元後の通常ビルドで server lib `runtime::agents::tests::` 21 件、既存 `runtime::caller::tests::` 3 件が成功。`cargo fmt -- --check` 成功。生出力は [t1-positive.log](t1-positive.log) / [t1-caller-regression.log](t1-caller-regression.log)。
- 16 論理 guard / 17 変異を個別に実ビルドし、指定 test の FAILED / exit 101 を確認。期限切れと明示取消の settlement は同じ論理 guard の 2 分岐として数える。コンパイル失敗・tool timeout・test timeout を陰性と数えていない。各回 finally で元の全バイトと SHA256 の一致を確認した。
- 対象: runtime pointer / target auth / Context pointer / PJ epoch / literal pane content / terminal kind / membership / Source publication / capacity / frequency / stopping / actual worker ticket / deadline+cancel settlement / owner panic / before IO / after IO。各生ログと復元SHAは `negative/*.log`。
- 初期 fixture は実 ControllerLink のない Source を使って 3 件失敗した。専用 Controller を生成し bind_scope / stop_now する fixture へ修正した。製品不具合や guard 陰性には計上しない。
- T1 は Source 対象と資源の所有まで。actual run / Hub / owner / HTTP / DOM の受入はまだ行っていない。未結線 module の一時的 unused/dead_code 警告は T2/T3 で実利用へ接続する。

## T2: Hub / actual owner / current 採用（R1前の検証）

- 復元後の通常ビルドで観測基盤 42 件（T1 21 + 新規 owner/Hub 21）、既存 pane/owner/render/Source 回帰 32 件、`cargo fmt -- --check` 成功。生出力は [t2-positive.log](t2-positive.log) / [t2-pane-regression.log](t2-pane-regression.log)。
- private native fixture（cat/bash を専用フォルダへコピーした名前、実モデル CLI 不使用）と owned PTY を使用。実プロセス識別→bounded active glyph/cursor→Codex idle evidence→strict reply を結線し、reply に生画面/PIDが無いことを確認した。
- 採用後連続 UUID / unknown state / 未識別と不存在の区別 / 同時1と250ms / HubとPTYの継続 / input-output・resize・前面交代 / 実IO後のlogout・PJ・削除・Source publication中 / stopと再起動 / observer abort / owner soft deadline / worker panic / physical完了後のTicketを検証した。
- Tracker 期限テストは5秒後、次のrequestを出す前に、この専用所有PIDのproc directory FDだけを数え、2→1へ減ることを確認した。自動 process read は増えていない。全/proc探索や実ユーザーのプロセス調査は行っていない。
- 13 論理 guard / 14 変異（expiry の遷移とタイマーは同一論理 guard の2分岐）。actual build→指定 FAILED / exit101→全バイト/SHA256復元。`negative/t2-*.log` に生出力。既知変更のstatus修正に関係する6変異は修正後再検証し、重複加算していない。
- 停止 drain の初期テストは変異しても成功したため不採用。実 ExitObserver を使う試験へ補強した後に FAILED を確認（decisions D4）。tool/compiler/test timeout は陰性件数へ入れていない。
- この段階は内部 actual runtime のみ。HTTP公開・Shared cleanup・正式外部smokeは T3/T4、実DOMは03-uiへ残す。

## T2 R1 must 修正後の検証

- 最終復元後: `runtime::agents::tests::` 45 件（T1 21 + owner/Hub 24）、`runtime::panes::` 33 件（既存32 + stop arbitration 1）、fmt check 成功。上記 t2-positive/t2-pane-regression ログはこの最終実行へ更新した。新機能の unique tests は46件、既存pane回帰32件。
- R1 must は Stop/retire が観測IOを待って shared Hubを塞いだ。実終了 watch の owned waiter / runごと1の上限 / global drain時join / STOPとACTIVE同一atomic / 削除の公開前Busy / queued Info-render先行closeとBusy fallbackで修正。decisions D5 / review taskcheck log参照。
- 実2paneで、first owned PTY の実 reap+IO drain 後も first observation IO だけを保留し、Info/render Busy・second Status継続・global stopによるsecond実終了・first stop応答は実観測settlement後、を確認。停止callerをabortしても同じstopの所有が残り、重複stopはBusy、削除/Closeも未終結を保存公開しない。
- 追加5論理/7変異（削除2経路、閉鎖consumer2経路を各同一不変条件の2variantと数える）。T2合計18論理/21variant。nonblocking stop dispatch / workspace removal / topology removal / atomic stop / bounded stop waiter / closed Info / closed render の実変異→指定FAILED→exact復元を確認。旧hub-run/stop-drain/not-runningも変更した構造で再実行し重複加算しない。
- 各ケースの private actor/IO は assertion の前に release/stop/drain する。待機の時間切れは「Hubが未応答だった」という観測値として受け取り、終了処理の後の明示 assertion で FAILED を確定する。Elapsed panicやtool timeoutを陰性として扱わない。
- 初期R1修正検証では、完了watch通知とJoinHandle完了判定の間で停止直後のobserveがCancelledとなり、二つのtestでは完了済みJoinHandleを二重pollした。finishedに実completionを含め、完了ownerだけagent Jobでrefreshし、testはtimeout結果を保持して再pollしないよう修正。通常再実行成功済み。
- 独立 taskcheck R2 は `CHECK: ok / FINDINGS: 0`。HTTP/Shared shutdown/外部正式smokeは未受入のまま。

## T3: strict HTTP / Shared / actual shutdown / permanent smoke

- 新規HTTP 10件 + HTTP/IO lifetime 4件が成功。actual Server/loopback port/HTTP login/Cookie、private native cat と owned PTY を使用。WebSocket・PJ無しの読み取り、401/404/405/400/409/429/413、method/media/duplicate Header/origin/query、strict Raw JSON/UUID/aliases/PID/path/state/kind、exact 2048/excess2049、no-store/Retry-After/4KiB/private DTOを検証。
- 実logout後のCookie無効化と新login、HTTP pane stop/restartと旧run拒否、native server再起動で保存workspaceを保ちrun/担当を復元しないことを確認。Node保存や旧認証を読む移行/互換処理は追加していない。
- 実HTTP abort / shutdown waiter取消でも StateFiles namespace が実worker終結まで保たれる。owner abort後にactual PTY leaderがreapされても、accepted blocking workerが残ればserver cleanupを完了しない。actual IO後のlogout/PJ epoch変更で401/409となり、worker panicは固定503/bodyだけでruntime faultとなる。
- `t3-http-positive.log` / `t3-lifetime-positive.log`。14件は後述396件にも含まれ、unique件数へ重複加算しない。
- 7論理/7変異: namespace / anonymous preflight / media / Raw duplicate保持 / request上限 / AgentFailure sanitizer / lost-owner後のglobal IO drain。実build→指定FAILED/exit101→全バイト/SHA256復元。`negative/t3-*.log`。media初回の変異はguard除去でなく常時拒否となっていたため不採用で、正しく除去した変異でFAILEDを確認した。
- 全変異の復元後、サーバlib全396件成功（97.77秒、0 ignored/0 failed）、fmt check成功。Nodeが必要な既存fixtureは明示したNode26絶対path、HOME/TMPDIR/PATH/stateすべてprivate。`t3-server-regression.log` / `t3-fmt.log`。
- release bin build成功、実別process smoke 1 scenario成功。実CLI ready/token→login→新規workspace→owned native fixture→PTY/VT glyph/cursor→Codex idle inference→strict HTTP→stop/current NotRunning→新run/new担当→normal server restart/保存workspace/旧run拒否→joined shutdown。`t3-release-build.log` / `t3-process-smoke.log`。実モデル/実アカウントは使っていない。
- 恒久 `./scripts/smoke --agent-observation-runtime` を追加し config は29コマンドへ。正式committed外部worktree/独立target smokeはT4/testへ残す。T3 taskcheck R1 `CHECK: ok / FINDINGS: 0`、実Vue/DOMは03-uiへ残す。

## cross R1 修正後
- local closing をactual completion分岐からSource採用まで渡し、actual external watch/Clientsがliveのままでも観測を取消す回帰を追加。実sample/実HTTPを使い、kernel早期closeだけへ依存しないようcfg-testの停止signalを遅らせて判定した（D7）。
- closing wireをfalseへ変異すると指定test FAILED / exit101、全バイト/SHA256復元。`negative/cross-internal-stop.log`。runtime累計42論理/46variant。
- 復元後の通常サーバlib全397件成功（97.77秒、0 failed/ignored）、fmt成功。`t3-server-regression.log` は最終397へ更新した。前396の実行はT3コミットの履歴に保存されており、合計件数へ加算しない。
- cross R2 `CHECK: ok / FINDINGS: 0`。この修正を含む正式committed外部release/process smokeはtest工程で実行する。
