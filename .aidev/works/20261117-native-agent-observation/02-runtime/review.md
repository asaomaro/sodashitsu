# レビュー記録

## タスク点検ログ

- T1 R1: 別コンテキストによる正確性・規約適合点検、`CHECK: ok / FINDINGS: 0`。actual Source/caller/資源までを対象とし、T2/T3 の未結線は受入していない。
- T2 R1 [must]: Stop/削除の Slot.retire が観測IO drainを待ってHub全体を止めた。owned completion waiter・停止/acceptanceのatomic arbitration・削除前Busy・queued reply先行closeへ修正。2 pane実回帰/変異とR2再点検へ。根拠: panes/hub.rs / owner.rs / topology.rs [conv:-]
- T2 R2: 新しい停止/acceptance/retirement規則全体を再点検、`CHECK: ok / FINDINGS: 0`。R1 must は解消。
- T3 R1: actual HTTP/Shared/停止drain/恒久smokeの独立点検、`CHECK: ok / FINDINGS: 0`。
- cross R1 [must]: owner-local closingが最終採用に伝わらず同一周回のobservedを返し得た。actual closingをSource採用まで渡し、実HTTP/実sampleのfault injectionとwire除去変異で確認。根拠: panes/owner.rs / owner/observation.rs [conv:-]
- cross R2: Stopと最終採用の跨ぐ規則を再点検、`CHECK: ok / FINDINGS: 0`。内部closingのmust解消。
