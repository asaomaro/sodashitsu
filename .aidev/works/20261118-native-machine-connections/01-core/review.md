# 点検記録

## Tasks R1
CHECK: ok
FINDINGS: 0
pure sliceの4task/依存/重要点検とhost実認証・親共同受入の境界を点検。coverage gaps0。

## タスク点検ログ
### T1 R1
CHECK: ok
FINDINGS: 0
公開schema/strict catalog/操作入力/target/UUIDの独立点検。9 normal tests成功。6 guardを個別compile→named FAILED→exact SHA復元後、9件を再検証。

### T2 R1
CHECK: ok
FINDINGS: 0
finite incremental wire/control/秘密型の独立点検。normal18 tests成功。重要guard9件を個別compile→named FAILED→exact復元後にnormal再検証。token canonical再encode検査だけの変異はbase64 decoderも同条件を拒否し成功のため、negative合格件数へ含めない（raw t2-token-canonical.log保持）。token一致比較の変異は別途実build/指定FAILED/復元した。

### T3 R1
CHECK: findings
FINDINGS: 1
- [must] Close実送信後のClosedがwriter完了通知より先にreaderへ届くと正当なACKを拒否する。 — 根拠: crates/machines/src/flow.rs::peer_closed [conv:-]
report1後、Close送信開始/pending ACK/実write完了を分離して修正する。

### T3 R2
CHECK: findings
FINDINGS: 1
- [must] 同時Closeでclose_startedに対する実write完了/対応ACK前にpeer起点の条件だけでreleaseできる。 — 根拠: crates/machines/src/flow.rs::Channel::ready_to_release [conv:-]
report1後、開始済みCloseの実write完了＋対応ACKをrelease条件へ追加する。taskcheck上限2巡のため第3巡は作らず、修正の再点検をcross/fresh finalへ引き継ぐ。

T3修正後: normal40 tests成功、guard14件のactual compile/named failure/exact復元（内2件は点検指摘の回帰修正）を確認。R2修正の独立再点検はcross/fresh finalへ継続。

## Cross R1
CHECK: ok
FINDINGS: 0
T1 schema→T2 wire→T3 flow/record→T4 codec-only smoke/docsの横断契約と、T3 R2同時Close修正を別contextで再点検し追加指摘なし。実SSH/Auth/remote操作は未結線の後続子/親担当。

## Fresh final R1
CHECK: ok
FINDINGS: 0
実装contextを継承しない独立contextでpure子scopeの要件/価値/正確性/規約/保守性と全差分を点検し追加指摘なし。Rootは既存bounded JSON/source/Cargo依存とactual実行を一次照合済み。cross/finalは外部原典照合を委譲したものではない。nontrivial state/責務横断のためwalkthroughを作成。人間レビュー/PR/途中pushは未実施。
