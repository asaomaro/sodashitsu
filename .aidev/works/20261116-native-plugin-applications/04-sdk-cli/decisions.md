# 決定記録

## D1: 凍結したSDK/CLI consumerを直列で現在runtimeへ接続する
- 背景: 親tasksの04境界はstrict AppCall/実Rust-Node例/network CLI。03 runtimeは独立review済み。
- 決定: Rust DTO consume、Node DTO consume、CLI純粋入力、CLI実networkと結果、確認/手順の5taskへ分解する。再分割しない。重要4taskは独立taskcheck、全cross/fresh final、各task local commit、途中push無し。
- 理由 / 代替案: Rustは既存pure appsを共有し新しい型の真実を重複させない。Nodeは現在exact JSON codecを使い同じstrict型を検査する。CLIは実session/TLS/有界bodyを既存clientと共有し、screen接続や別local管理を作らない。
- 影響: T5はtest/review工程で消化する確認task。作者例の単独stdio契約を子で確認、actual authority/API/CLI/servedVueの全結合と恒久入口は親で受入。親仕様のKEY/target/prefix/既知UUID/JSONのみ/no auto mutationを維持。

## D2: T1はpure DTO共有とliteral stdioの実作者例で検証する
- 背景: generic SDK eventはapp.callを未検査で公開していた。親のactual server結合とは別に実SDK作者processの確認が必要。
- 決定: Rust SDK decoderはpure AppCallをconsumeしtyped accessor/reexportを追加。例はcurrent ext.panes/actual register key-versionからmain/UUID viewのdisplayを作り、visible/semantic incrementを共通更新、echoはu64を保持。scripts/smoke_app_sdk.pyを単独stdio契約として追加する（T1対象のテスト入口補足、探索追加無し）。
- 理由 / 代替案: 別SDK DTOの真実や推測targetを増やさない。実sampleはrun/key/version/current instanceと表示のid/versionを確認、入力異常を作者errorで返す。初回face-version局所negativeはfixtureがdisplay.set更新でidも替えていたためgreenになった。実display更新のstable id/new version契約へfixtureを揃え、同一保護の再negativeで指定FAILED/実rebuild/exact復元を確認。初回green/raw/restorationは保持し成功数へ入れない。
- 影響: SDK34unique＋stdio1、3selected negatives。strict型の範囲とactual authorityの許可を混同せず親結合を残す。Node/CLIは後続。
