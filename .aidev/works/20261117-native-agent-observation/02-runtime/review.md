# レビュー記録

## タスク点検ログ

- T1 R1: 別コンテキストによる正確性・規約適合点検、`CHECK: ok / FINDINGS: 0`。actual Source/caller/資源までを対象とし、T2/T3 の未結線は受入していない。
- T2 R1 [must]: Stop/削除の Slot.retire が観測IO drainを待ってHub全体を止めた。owned completion waiter・停止/acceptanceのatomic arbitration・削除前Busy・queued reply先行closeへ修正。2 pane実回帰/変異とR2再点検へ。根拠: panes/hub.rs / owner.rs / topology.rs [conv:-]
- T2 R2: 新しい停止/acceptance/retirement規則全体を再点検、`CHECK: ok / FINDINGS: 0`。R1 must は解消。
- T3 R1: actual HTTP/Shared/停止drain/恒久smokeの独立点検、`CHECK: ok / FINDINGS: 0`。
- cross R1 [must]: owner-local closingが最終採用に伝わらず同一周回のobservedを返し得た。actual closingをSource採用まで渡し、実HTTP/実sampleのfault injectionとwire除去変異で確認。根拠: panes/owner.rs / owner/observation.rs [conv:-]
- cross R2: Stopと最終採用の跨ぐ規則を再点検、`CHECK: ok / FINDINGS: 0`。内部closingのmust解消。

## 正式review R1
- 新しい独立contextで runtime全差分 `91e9073..991be44` を確認: `CHECK: ok / FINDINGS: 0`。
- Rootも要件/価値/正確性/規約/保守性を確認。owned current観測をactual session/Hub/runへ結び、状態推定をgrantやreadyにせず、consumer不在のpoll無し・bounded material/IO/保持・実settlementとnamespaceを維持する。親のAPI portionを満たし、UI portionを03-uiへ残すことはscope通り。
- 397 unit +actual process scenario1、正式外部release94unit+同scenario1、42logical46variant、生log/commit/env/SHA復元を照合。反復をunique件数へ加算していない。元repo/固定参照/実state/実modelには触れていない。
- coding内T2/crossの解消済mustは正式review件数へ再掲しない。正式review通算 must=0 / should=0 / nit=0。coverageは12/12・gap0で、AC6/interactionは次子に留保。
- 複数moduleのauthority/IO/stop境界があるためwalkthroughを作成する。途中push/PR無し、全migration完了時に履歴をそのままpush。
