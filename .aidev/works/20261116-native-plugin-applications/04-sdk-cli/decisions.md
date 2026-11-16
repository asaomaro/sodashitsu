# 決定記録

## D1: 凍結したSDK/CLI consumerを直列で現在runtimeへ接続する
- 背景: 親tasksの04境界はstrict AppCall/実Rust-Node例/network CLI。03 runtimeは独立review済み。
- 決定: Rust DTO consume、Node DTO consume、CLI純粋入力、CLI実networkと結果、確認/手順の5taskへ分解する。再分割しない。重要4taskは独立taskcheck、全cross/fresh final、各task local commit、途中push無し。
- 理由 / 代替案: Rustは既存pure appsを共有し新しい型の真実を重複させない。Nodeは現在exact JSON codecを使い同じstrict型を検査する。CLIは実session/TLS/有界bodyを既存clientと共有し、screen接続や別local管理を作らない。
- 影響: T5はtest/review工程で消化する確認task。作者例の単独stdio契約を子で確認、actual authority/API/CLI/servedVueの全結合と恒久入口は親で受入。親仕様のKEY/target/prefix/既知UUID/JSONのみ/no auto mutationを維持。
