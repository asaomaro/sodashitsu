
## タスク点検ログ

### T1

CHECK: ok
FINDINGS: 0

専用Open、現在の能力広告、実ブリッジの未実装時拒否と通常HTTPを確認した。Rustのマシン47件、実ブリッジ1件が成功した。

### T2

CHECK: ok
FINDINGS: 0

要求と応答の相関、上限、厳密JSON、一覧と引受の分離、診断への秘密の露出、既存公開DTOを独立点検した。型の試験6件が通過した。

### cross

CHECK: ok
FINDINGS: 0

通常HTTPの許可範囲と専用Openの分離、実能力の広告を受け口の有効化まで保留すること、通信契約、配布確認の入口を横断して確認した。

## R1 — 独立最終レビュー

CHECK: findings
FINDINGS: 2

- [must] AC4の外側のヘッダー、OpenとDataの上限、フレームをまたぐUTF-8とJSONの扱いの引継ぎが欠けている。根拠 design.md の「ブリッジと固定の入口」、crates/machines/src/limits.rs:7 [conv:-]
- [should] 通常HTTPが通ると記録したが、実ブリッジ試験は通常HTTPのOpenだけを確認した。実際の要求と応答、可能なら実Hello能力を検査する。根拠 test-result.md のAC3、crates/server/src/runtime/bridge/service_tests.rs:647 [conv:-]

### T4

CHECK: ok
FINDINGS: 0

同じ実リンクでHello、専用Openの拒否、その後の通常HTTP応答を確認する試験を通過した。外枠の上限とUTF-8がフレームをまたぐ場合の読取りを確認した。

## R2 — 独立最終再レビュー

CHECK: ok
FINDINGS: 0

製品 a05c5df のフレーム上限と本文の再構成の責務、実Hello、専用Open拒否、同一の物理リンクで通常HTTPが200になることを確認した。配布用の全60件と検証範囲を確認した。
