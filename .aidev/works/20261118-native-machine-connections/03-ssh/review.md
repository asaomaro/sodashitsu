# レビュー記録

## タスク点検ログ

### T1 R1
CHECK: findings
FINDINGS: 1
- [must] CreateOnlyの実rename前に外部machines.jsonが出現するとatomicはConditionChangedを返すが、caller/intent失効と同扱いでknown=trueの旧empty catalogを公開し続ける。原因を区別して実disk衝突はsealする。 — 根拠: runtime/machines/catalog.rs::execute、persist/atomic.rs::commit_with_check(CreateOnly) [conv:-]
修正前report1。actual grant/intentの拒否だけをworker自身が記録し、他のatomic ConditionChangedをunsafe扱いにする。最終チェック直後の実CreateOnly衝突を制御して回帰/旧guard陰性/復元後通常検証を行い、R2へ渡す。

### T1 R2
CHECK: ok
FINDINGS: 0
worker自身のactual grant/intent拒否とatomic ConditionChangedを区別し、実CreateOnly衝突はsealed。追加回帰と書き直したチェック3陰性/復元後12通常試験が成功し、独立再点検で追加指摘なし。計17有効guard/1無効試験（件数外）。fmt/check/diffcheck成功。T2以降/startup/外部formal未受入。

### T2 R1
CHECK: ok
FINDINGS: 0
fixed remote argv/Connect stdin、actual authenticated SSH/Hello/caps/seq、unreaped leaderとgroup signal/reap/FD実join、waiter取消とactual budget2/4保持を独立点検し追加指摘なし。復元後19関連試験（catalog12/SSH7）成功、T2重要guard9はcompile/namedFAILED/exact SHA復元。子累計26有効guard。Root一次Tokio/OpenSSH/既存kernel所有pattern照合済、新unsafe無し。actualRust Bとの共同受入/公開サービス/正式外部/全移行完了をここで代替しない。
