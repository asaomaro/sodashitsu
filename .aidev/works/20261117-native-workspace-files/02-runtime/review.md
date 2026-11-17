# 点検記録

## Tasks R1: workspace_runtime_tasks_doccheck
CHECK: ok
FINDINGS: 0

親scope/AC参照元・5task依存・actual認証/所有/親未結合・恒久smokeの内部整合を独立点検。

## タスク点検ログ
### T1 R1: workspace_runtime_scope_taskcheck
CHECK: ok
FINDINGS: 0

actual caller private共通化とexisting app意味維持、PJ-only epoch/同publication/ABA/無関係更新/失効の差分を独立点検。追加指摘無し。

### T2 R1: workspace_readonly_taskcheck
CHECK: findings
FINDINGS: 1
- [should] logout失効をactive readonlyへ取消intentとして通知する。元は結果の最終認証拒否だけでactive走査は終了/期限まで継続した — 根拠: runtime/files/owner.rsのSource/Clients監視、runtime/lifecycle.rsのRevocationSink [conv:-]

修正: Clientsに識別情報を保持しないcoalesced watch<()>を追加し、RevocationSinkは既存WS取消と同時にguard外で通知する。Files ownerは通知時にactual authを再検査して当該active Contextへcancelする。test barrierは実Context.ensure_liveの拒否を観測し、logout応答後release前の取消到達を確認。通知だけ除去するnegativeは新testでnamed FAILED、exact復元。T3のwrite current predicate/commit所有は別task。

### T2 R2: workspace_readonly_taskcheck
CHECK: ok
FINDINGS: 0

新しい失効通知規則全体とshared Clients接点を含め再点検。files15/lifecycle1 pass、clippy all-targets -D warnings/fmt pass。T2受理。T3以降は未完了。

### T3 R1: workspace_write_taskcheck
CHECK: findings
FINDINGS: 2
- [should] 失効通知でpending/まだchannel内の未実行jobも取消し、本文/queue枠を保持し続けない — 根拠: runtime/files/owner.rsのactive-only監視、architecture並行性/shutdown [conv:-]
- [should] writable=false ticketはqueue受理前に拒否しidleを消費しない — 根拠: runtime/files/write.rsの受付、design save API [conv:-]

修正: 同一queue許可を持つchannel/pendingをowner loopで回収し、現在のcaller/PJ失効を全pendingに適用。Busyは失効とせず保留する。idle ticketのwritableは予約前に検査。新test3件で実committed writerを止めたままPJ喪失/logoutを発生させ、有効な別workspace scope IO完了を順序境界としてpending Cancelled/枠解放を直接判定する。書込み不可はUnsupported/idle/枠非消費を確認。二つの修正を外して新testがnamed FAILEDになることも確認しexact復元。

### T3 R2: workspace_write_taskcheck
CHECK: ok
FINDINGS: 0

新しいpending失効規則全体とwritable非消費受付を再点検。files36pass、clippy/fmtpass。T3受理、HTTP/Shared/transportはT4へ。

### T4 R1: workspace_http_taskcheck
CHECK: ok
FINDINGS: 0

6endpoint/current auth/namespace上限/finite error再生成/mandatory Shared/startupとactual transport IO joinを独立点検。8新HTTP/HTTPS/stopとprovider36回帰、5有効負対照/復元、clippy/fmt通過。T4受理。

### cross R1: workspace_runtime_cross
CHECK: ok
FINDINGS: 0

actual caller/PJ epoch→有限queue/document→Core IO/commit→HTTP→mandatory Shared/transport終了のタスク横断を独立点検。T5恒久入口/利用文書と過剰pane wire fixtureも含め指摘無し。

## Review R1: workspace_runtime_fresh_final
CHECK: ok
FINDINGS: 0

fork無しの新contextで要件/価値/正確性/規約/保守性を独立最終点検。actual caller/Source publication→journal/queue→Core commit→HTTP→起動停止/恒久入口・利用文書を確認し追加指摘無し。rootによる一次実装/依存照合、taskchecks/cross、committed d365d0cの独立target releaseとproduction HTTP/WS/TLSを併せ02-runtimeを受理する。01-core再掲なし、served Vue/全結合/上位残機能は未受入として03/親へ引き継ぐ。review工程の通算must0/should0/nit0（taskcheckで解消した3件を混ぜない）。
