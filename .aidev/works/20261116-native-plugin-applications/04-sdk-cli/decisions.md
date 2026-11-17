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

## D5: T4はcurrent応答相関と実CLIの故障・TLSを確認する
- 背景: T3の最小consumerにendpoint別のstrict応答確認が必要。また複数instanceの409時にCLIへ現在IDの手掛かりを返す必要があるがsemantic API自体は現在generic conflictを返す。
- 決定: network ownerを専用moduleへ移し、strict現在list/CallTarget/KEY-prefix照合/opaque schema、known recordのID/domain/status/effect/delivery/error/result_jsonを検査する。JSON content-type単一・expected200/202・native duplicate/depth/node/512KiB+4096byteを確認し、no proxy/redirect/retry・一度POST/生成ID保持を維持する。
- 理由 / 代替案: 呼出後のtransport/不正応答/5xxはunknown、明示拒否4xxはnoneを保持。409で範囲指定が曖昧になり得る場合のみ、実sessionで現在stateをread-onlyに取り、現在候補instance UUIDだけをJSON hintへ加える。別対象への自動再送/画面偽装/新author grantを作らず、hintを受付時点の権限保証にしない。
- 影響: CLI51unique（new11含む）、literal verified TLS1、no-screen/生成ID/最大native整数・strict不正返答/失われたreply→明示known read/10秒timeout/response cap/候補UUID/private TLSを確認。T4の6single-policy negativeは指定FAILED/実rebuild/exact SHA復元。全CLI/復元TLS/clippy/workspacealltarget/fmt成功、既存integration unused Duration warningはraw保持。初期fixtureのdomain constructor/layout/UUIDの誤記compile rawを残しcurrent型へ修正。現在domain/journal出力のアンカー補完探索1（累計2）。

## D6: T4 R1のknown読取失敗は参照先の実効果unknownを保持する
- 背景: 独立R1 must1。known読取の404/認証失効/通信断/不正応答でeffect:noneを返すと、期限を過ぎた実行済み操作まで未実行と誤認させる。
- 決定: 有効なknown IDの読取では送信前の認証/CA/runtime構築失敗、HTTP拒否、transport、不正応答、stdout書込失敗も参照先効果unknownを保持する。listのnone、call送信前のnone/送信後unknown/明示拒否は区別を維持する。
- 理由 / 代替案: read-only要求自身の効果と参照先の効果を同じnoneへ丸めない。実CLIの401/404/503/不正shape/type/別ID/切断/不正sessionでUUID維持とunknownを確認。修正前の実rebuildで指定FAILED、同じ二file修正を戻す再負対照でもFAILED/bytes SHA exact復元。
- 影響: CLI52unique（new known-read1）、T4selected negatives7（before-fix再実行は重複加算無し）。全CLI/復元TLS/clippy/fmtを修正後に再確認してR2へ。追加探索0。

## D7: crossのRust/Node再符号化によるbyte差を現在host wireで解消する
- 背景: cross R1 must1。Node exact codecは改行を6byte、Rust host serde_jsonは2byteへescapeする。同じ値をSDK側で別encodeして数えると、実hostで有効なAppCallをNodeが拒否する。短い浮動小数点表記でも同様の差がある。
- 決定: Node app decoderは既にnative grammar/duplicate検査済みの実受信byte列からroot/params/targetのvalue範囲だけを有限走査し、現在hostが送ったbyteを数える。形/UUID/key/content/depth/node検査を維持する。検査済みpayloadはfreezeしWeakSetで印を持ち、accessorで別再encodeせずimmutable DTOを返す。raw本文を別台帳へ保持しない。外部手作りeventは従来のexact codecでsafe copy/検査する。
- 理由 / 代替案: Rust浮動小数点やescapeをNodeで擬似再現する変換器、旧wireへの互換経路を作らない。実hostのcanonical出力をそのまま検査し、全体70KiB/params64KiB/target5120/depth/nodeの保護を維持する。Rust SDKでも改行11000と1e-6を3000＋本文46000の実encodeを受理する同じ回帰を確認し、Nodeはこのnative wireとexact70KiB/1byte超過を検証する。
- 影響: SDK35/Node48/CLI52＋stdio2＋TLS1=138unique。cross修正前相当二file→指定FAILED/exact復元、新しいparams/whole wire byte保護も各単独negativeでFAILED/exact復元、cross追加3（累計20valid）。全Node24/26＋実stdio、Rust AppCall5/既存合計35とclippy/fmtを再確認。cross R2は書き直したbyte規則全体も新規実装として再点検する。追加探索0。

## D8: 正式review R1のRust AppCall raw上限漏れを修正する
- 背景: fresh final R1 must1。SDK共通parseの約8MiB枠からfrom_valueへ渡すと、70KiB超の空白を含む受信行でも小さい値へ縮んで個別上限を通っていた。
- 決定: app.call branchで元のline長を共有CALL_BYTESへ直接検査する。既存native JSON/個別shape/params/depth/nodeと他eventの約8MiB枠を維持し、別のparserや互換readerを増やさない。
- 理由 / 代替案: 入力lineと再encode値の予算を混同しない。exact70KiBはpass、1byte超過はObservationLimitを実SDK decoderで確認。修正前コードの実buildで指定FAILED、そのguardだけの再負対照もFAILED/bytes SHA exact復元。
- 影響: 正式review→codingへsent_back/承認取消を正順で記録。Rust SDK全36＋実stdio、clippy/fmtを再確認。固有139、selected negative21。Node48/CLI52/他stdio/TLSは変更無しで前回結果を再利用し、committed外部はRust decoder/実作者例だけ再smokeする。修正差分のみ正式review R2へ。追加探索0、累計2。

## D9: SDK/CLI単独受入後05へ自動継続する
- 背景: 正式review R1のRust raw上限修正をR2指摘0で受入。
- 決定: SDK/CLIの139unique/21selected negativesとtaskcheck/cross/fresh final、外部6入口＋修正2入口GOを子scopeとして受入し05へ進む。
- 理由 / 代替案: 現在手順と未結合scopeをtest-result/walkthrough/docsへ記録し、親のactual SDK/native Authority/API/CLI/served Vue全結合を単独fixtureで代替しない。
- 影響: 恒久22設定exact維持、途中push無し、UI/残provider/全体移行・他OS・正式資源は引き続き未完了。

## D10: 親D4の受付後HTTP失敗をCLIでもunknownとして保持する
- 背景: 親統合で、native queue受付後のJournal.getがCallerGrant失効によりHTTP401を返し得る一方、CLIの明示4xx分類がnoneとなる不整合を再現した。親testに修正前の実FAILEDを記録しsent_back→本子review/test/coding取消→coding startで戻った。
- 決定: callを試行した後のnon-success HTTPは4xxを含めunknownとし、known IDを保持する。参照済み実recordのeffectは変更しない。presend入力/CA/session作成失敗とknown readの既存区別、409のread-only候補ヒントとno replay/no proxy/redirectは維持する。
- 理由 / 代替案: HTTP statusは受付前/後の証拠にならない。actual producer control.rs/semantic.rsのsubmit→Journal.get順をrootが照合し、既存literal HTTP consumer試験を全9 statusのunknown期待へ更新した。新たなfake grantや許可を作らない。
- 影響: CLI全52pass、単一HTTP効果保護の除去で指定Rust FAILED/exact SHA復元→対象再pass。既存T4/crossは上限2をリセットせず、新しいfake taskも追加しない。正式reviewの修正差分R3へ渡す。固有139件の内訳は変わらず、selectednegativeは22へ更新。上流SDK/Node/stdio/CAはcode不変更で再全体実行せず、committed CLI差分だけ外部smokeする。追加探索0、累計2。

## D11: 配布SDKの既存結合fixtureへ現在のapp moduleを同梱する
- 背景: 親全23smokeの16番extensionsでpackaged SDK2件がtimeout。Node SDK indexがapp.mjsをimport/exportするが、既存bundle fixtureの明示ファイル一覧に新moduleが含まれていなかった。前ラウンドのHTTP効果修正とは独立であり、元のT2 SDK公開面と既存配布consumerの割れ目の見落とし。
- 決定: 親に修正前raw→test sent_back→04review/test/coding取消→coding start。既存extension_packages.rs::bundleの一覧へsrc/app.mjsだけを追加する。SDKやruntimeのfallback/互換処理を作らず、実同梱物を現在の依存関係へ揃える。
- 理由 / 代替案: src/index.mjsのactual importと、SDK同梱リストの全探索をrootが照合。明示リストはこの1箇所だけで、package-format helperは別途全ファイルを扱う。テストfixtureの不足を製品のlegacy回避で隠さない。
- 影響: 実Rust/Nodeのuser/project配布・enable/承認・通常restart/更新/失効2ケースpass。139＋当該2=141uniqueとし、negative22は増やさない（fixtureを壊すだけの不要なnegativeは足さず、修正前rawを保持）。test-only修正でtaskcheckは増やさず、正式修正review R4へ。committed外部で同じ2ケースを起動確認後、親smokeは既にGOの1〜15を再実行せず16〜23へ再開する。追加探索1、累計3。
