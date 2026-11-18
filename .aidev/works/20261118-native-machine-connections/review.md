# 点検記録

## Requirements R1
CHECK: ok
FINDINGS: 0
目的/US/全15ACとSSH実接続/current権限・世代/remote操作のscope、reverse/operator等の後続、private検証/所有/非互換の内部整合を独立contextで確認。方式/予算/中継inventory/分割はresearch/designへ。

## Design R1
CHECK: findings
FINDINGS: 1
- [should][conv:-] design.md registry方針/保存schema/operation節: 「version/既知operation IDを持つ」が保存台帳へIDを含むように読める一方、strict rootにはrecordがなく、再起動後の重複排除/照会範囲が不明。 / 対応: 修正前にreport1。catalog revisionは通常保存、receiptはruntime+owner配下memory/TTL15分と分離し、全operation refのruntime_idで旧boot再送を拒否する。

## Design R2
CHECK: ok
FINDINGS: 0
保存revision/現runtime receiptとoldboot拒否の修正を再点検し、追加指摘なし。coverage design15/15。認証/IO/consumerの境界が変わるためarchitectureで型・厳密wire・所有/分割を固定する。

## Architecture R1
CHECK: findings
FINDINGS: 1
- [should] roleのstrict wire値がdesignのterminal-clientとarchitectureのterminalで不一致。 — 根拠: design.md private endpoint/OS/auth節、architecture.md strict wire節 [conv:-]
修正前にreport1。designを正典にterminal-clientへ統一。RootもResume成功responseとclose reason enumを具体化した。

## Architecture R2
CHECK: ok
FINDINGS: 0
strict role/Resume/close enumの補足を含め再点検し追加指摘なし。Rootの一次調査・実装責任は維持する。

## Parent tasks R1
CHECK: ok
FINDINGS: 0
単層5子/producer順/全15ACと親統合の担当、actual入力の出所、重要taskcheckと独立点検・local commit方針を独立contextで点検した。coverage gaps0。

## 親の横断点検 R1
CHECK: findings
FINDINGS: 4
- [must] B に HTTP DATA を書く前のチャネル確認応答喪失を、利用者の変更が実行された可能性として返す。 — 根拠: crates/server/src/runtime/machines/link.rs:238, crates/server/src/runtime/machines/proxy.rs:190, crates/server/src/runtime/http/machines/relay.rs:233 [conv:-]
- [must] Vue の構造変更が、A の物理送信前の 503 と送信後の結果不明 502 を同じ結果不明として扱う。 — 根拠: crates/server/src/runtime/http/machines/relay.rs:172, web/src/client.ts:67, web/src/client.ts:169 [conv:-]
- [should] リモートのファイル・規約・担当情報の読み取りが、A の確定した世代変更・混雑・接続不能を B のプロトコルエラーとして表示する。 — 根拠: web/src/client.ts:648, web/src/client.ts:656, web/src/client.ts:677 [conv:-]
- [should] セッション確認と WebSocket upgrade の間に物理接続が変わると、旧 Vue binding の upgrade が新しい物理接続の WS lease を取得できる。 — 根拠: web/src/machine-scope.ts:132, web/src/machine-scope.ts:142, crates/server/src/runtime/http/machines/relay.rs:84, crates/server/src/runtime/machines/scope.rs:587 [conv:-]

## 親の横断再点検 R2
CHECK: findings
FINDINGS: 1
- [must] 503/502、正規の読み取り混雑/失効、旧物理接続のWebSocket拒否は修正済み。ただしその他のHTTPエラーで本文・メディア型が一致しなくてもVueが4xxのステータスだけから確定拒否に分類する。409の不正応答で破壊的な操作の再確認が進み得るため、確定には正規のエラー本文も必要。 — 根拠: web/src/client.ts:67, web/src/client.ts:198, web/src/client.ts:225, web/src/components/WorkspaceSession.vue:369 [conv:-]

親横断 R2 の1件は `1167b4e` で修正し、05-ui の独立 R5 と Vue 508件、実 A/B、二つの負対照を通過した。親の最終レビューで修正を含む結線を確認する。

## 親の独立最終 R1
CHECK: findings
FINDINGS: 2

- [should] A の停止・障害時の HTTP 入口の503は汎用の本文を返し、Vue の送信前の判定が適用されない。対象操作は中継へ入る前なので、確定した接続不能を返せる。 — 根拠: crates/server/src/runtime/http.rs:127, crates/server/src/runtime/machines/proxy.rs:266, web/src/client.ts:235 [conv:-]
- [should] B の成功ステータスに正規スキーマを満たさない JSON が付くと、Vue のエンドポイントの応答検査が結果不明の変換の外にあり、変更を照合する案内にならない。 — 根拠: crates/server/src/runtime/machines/proxy.rs:311, web/src/client.ts:850, web/src/components/WorkspaceSession.vue:79 [conv:-]

独立レビューは `f14ed14` を対象に行った。親横断 R1/R2 の修正と子の負対照、全15基準への接続、独立環境の824件、ログSHA、同一UIDの検証範囲を確認した。

## 親の独立最終 R2
CHECK: ok
FINDINGS: 0

`f14ed14..3b7e6a9` の限定差分で、停止中のAが中継前に定型の503を返し、送信後の不正な成功が結果不明になることを確認した。メディア型・重複キー・操作別応答と停止の四条件、子の負対照、独立環境の825件の再確認を照合した。
