# 検証記録: Node SDK

## T1
- Node24.22.2/26.13.1で各12試験、計24実行/12uniqueがpassed、failed0/skip0（t1-node24-test.txt / t1-node26-test-first.txt）。native現在parse_request/reply producerとのi64/u64/f64/negative-zero/Unicode/None-null/UUID往復と4MiB exact要求・8MiB−1応答を確認。
- private JSON/wire testsでduplicate decoded keys/UTF8/BOM/surrogate/不正syntax/depth/nodes/cycle/hole/customhook/Proxy・framer分割/CRLF/空白/部分EOF/poison/行境界・自動diagnostic非漏洩を確認。native peer build/workspace all-targets/test-support clippy・fmt/JS syntax check通過。
- Proxy guard/duplicate拒否/integer sourceの単一変異を各fresh Node processへ実importして負対照が失敗（t1-negative-*.txt）。pure ESMなので別生成build成果物は無く、node --check後に同sourceを新processで実行。元bytes/SHA256 `cbc510192deafa7801f6a74c9bb542a1c053fc8ade97081bf8168e31fbbe2fae`一致へ厳密復元しfresh import正対照通過（t1-positive-*.txt）。
- T2 Session / T3 stdioと型 / T4実server / T5正式受入は未検証。public入口は実装済みSdkErrorだけで、未実装factoryのstubは公開していない。
