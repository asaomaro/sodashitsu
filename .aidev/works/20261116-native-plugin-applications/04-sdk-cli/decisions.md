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

## D3: T2は同じnative AppCall値をexact Node codecで検査する
- 背景: Node generic eventにもcurrent app.callの個別検査と型付き作者導線が必要。
- 決定: app.mjsのstrict validatorをwireへ接続、公開appCall(event)はbounded exact JSON copyを再検査してdeep freezeする。型/全field/正規UUID/encoded70KiB/params64KiB-d8-n4096/target5120/key2048、u64 bigintをRustと揃える。作者例はactual key/run/version/current instanceと表示id/versionを確認し、visible/semantic increment共通処理・echo/返答を持つ。
- 理由 / 代替案: getter/proxy/toJSONを実行せず、JSON Numberへ丸めない。実Node24.22.2/26.13.1で各47試験＋同じprivate stdio契約1を確認、型strict成功。47+1=48unique、別Node版や復元再確認を水増ししない。4single-policy negativeは実Node起動/指定FAILED/bytes SHA exact復元。
- 影響: 初回全Node試験でSODA_NODE_CODEC_BINを渡さず既存fixture assertionが失敗したrawを保持。既存smokeの実codec peer指定を使って再pass、製品への回避code無し。型compiler/既存test harnessのアンカー補完探索1。Node例/DTOは完成server/CLI/Vue結合の証拠ではなく、親へ残す。

## D4: T3のstrict CLI入力を現在のnetwork入口へ直結する
- 背景: parserだけを未使用にすると実dispatchを点検できない。既存local package管理とnetwork semanticを分け、T4のresponse/故障確認へ接続する必要がある。
- 決定: T3で現在parser/分類/実dispatchと最小HTTP consumerを接続し、既存clientのURL/CA/HTTP builder/bounded bodyを共用する。操作別のstrict response確認・本文type/status/correlation・fault/TLS契約の全面確認は予定どおりT4。fake screen/preview成功/Unsupported仮実装は作らない。
- 理由 / 代替案: params native64KiB/d8/n4096、単一primary target＋optional instance、current key/name/UUID/prefix、重複/未知flag、現TLS/session/一回POSTを使用。生成call UUIDは入力確定後に一度保持しnetwork不明にもJSONで返す。既知の拒否4xx以外はcall効果をunknownとして保守的に扱う。
- 影響: CLI40unique pass（new parser6/旧unit5＋既存integration29）、3single-policy negative/指定FAILED/実build/exact SHA復元、復元11unitとclippy/fmt pass。初期テストのFailure Debug不足は本文を含めない手動Debug、clippy as_chunks指摘は実修正してraw保持。追加探索0。T4のstrict現在結果/実network故障確認は未完了。
