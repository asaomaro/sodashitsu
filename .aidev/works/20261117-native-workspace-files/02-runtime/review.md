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
