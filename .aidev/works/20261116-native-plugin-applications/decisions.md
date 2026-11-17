# 決定記録

## D1: 表示family完了後もT7のapp/semantic operationへ自律継続する
- 背景: caa32efでnative-extension-displayをlocal deliverし、上位T7のartifact/app/task/desktop routing等は未完了。利用者はユーザー確認不要なら全taskをaidev/autonomousで完了まで継続し、taskごとlocal commit、最後に履歴維持pushする指示を繰り返している。
- 決定: current登録のapp/viewの実紐付けと公開操作を次のworkとし、requirements→researchから進める。旧互換/初回引継ぎを作らず、通常保存と現在のRust/Node契約だけを扱う。charter/backlog出自なし、tracker none。
- 理由/影響: artifactとtask/desktop操作も対象のapp/view所有が必要になるため、現在domain・Hub・scopeの真実を先に整える。researchで規模/境界を確定し、必要なら親tasksで単層分割する。残T7以降/他OS/正式性能は未完了のまま継続する。途中push/PRで停止しない。

## D2: current domainの内容種別/実project/永続bindingと、実runの公開宣言を分ける
- 決定: paneはterminal/appの明示内容、workspaceに明示project、tabにUUID追加viewを持つ。永続bindingはextension keyと宣言参照/配置/対象だけで、Entryのコピー/実run/操作登録を権威として保存しない。Source/Hubを唯一のdomain更新元に保つ。
- 理由/代替: appを空shell/補助PTYや任意displayの有無で表す案は所有と常駐資源を誤る。別apps台帳とdomainの二重commitも採らない。app.runと操作登録は現在のadmitted runだけに束縛し通常restart後は現在宣言へ収束する。
- 決定: hostのtyped OwnedEventへapp.callを追加し、最終transportで現在instance/操作定義/権限とonce送信を検査する。queue受付を作者完了と呼ばない。HTTP/CLIはcurrent sessionでsemantic操作を使い、UIのapp構成変更は実ConnectionGrantを要求する。CLIをscreenとして偽装しない。
- 影響: shared domain→Hub/host→API/SDK/CLI→Vueの高結合変更。architectureを挟み単層分割をtasksで確定する。旧current prototype shapeを救済せず現形式だけを扱う。基本7配置はbindingの明示配置として扱い、自由D&D/resizeやTUIの全完成は上位T13/T9へ残す。

## D3: 五つの高結合子へ境界を凍結し、親は結合を受け入れる
- 背景: 新pure values/host event、domain種別と全既存consumerの機械的追従、実broker/API、実SDK/CLI、Vue app選択/配置を一つの小leafへ収めると数十fileを超える。どれかだけでは新規利用者がappを利用できず、共同検証が必要。
- 決定: 01-contract→02-domain→03-runtime→04-sdk-cli→05-uiの単層subtaskを作る。01はcurrent domainのapp binding型をまだ使わない値/typed event契約、02がdomain/Hub/Sourceと既存consumerの機械的追従、03が現在権限/実call/保存API、04が作者/CLI、05が実Vue消費と親結合入口。rootが実装し独立contextは点検だけ。
- 影響: 子scopeは親tasksで凍結、再分割しない。各子は単独契約/必要baselineを受入し、外部全smoke/実Rust-Node/API/CLI/served Vue全結合は親T6のtest/review/deliverで消化する。親codingは作らず、子やlocal deliverで停止しない。自由D&D/TUI/残provider/他OS/正式資源は上位未完了。

## D4: 親全結合では受付後のHTTP失敗から効果noneを推定しないことを確認する
- 背景: 05のaccepted owner一次照合中、runtimeは構成/control.rs:84・semantic.rs:135で実queue受付後に同じCallerGrantを再検査してJournal.getすることを確認した。受付後の認証失効ならHTTP401も返り得る。04 CLI network.rs:187付近の明示4xx→none分類は受付前拒否の契約試験であり、この横断raceを受入済みにしていない。
- 決定: 05 UI ownerは一度transportへ渡したmutationの失敗をHTTP codeだけで未実行としない。親T6でCLI/UIと実runtimeの受付後失敗/ID保持/no replayを結合確認し、CLIの同じ分類も必要に応じ04 codingへ正式差し戻して修正・再reviewする。
- 理由 / 代替案: HTTP要求の拒否と、参照する操作の実効果を混同しない。未確定の許可や成功を固定値で作らず、実recordがnone/rejectedと返る場合だけその実効果を示す。
- 影響: 未解決の親結合項目としてT6へ明記し、現時点で親AC5/全家族を完了にしない。05T3はこの既存actual producerの契約へ保守的に接続する。

## D5: 親D4のCLI効果分類を04へ正式差し戻して修正する
- 背景: 実producerのqueue受付→caller再検査順とCLI4xx noneの不整合を、現在consumer期待の修正前FAILEDで確認した。
- 決定: 親test失敗raw→sent_back→04review/test/coding取消→coding startを記録し、HTTP codeだけではcall未実行を推定せずunknown/known IDを保持する修正を行った。実record/presend失敗/knownread区別を保つ。
- 理由 / 代替案: 05 ownerと同じ保証へcurrent CLIを合わせる。fake grantや新runtimehookを追加しない。
- 影響: CLI全52/修正前FAILED/単一保護negative・exact復元・対象positive/clippy/fmt、committed外部HTTP12/TLS1をGO。04のfresh修正review R3=0。上限をresetせず子reviewを再承認し、親全23smoke/全12AC統合を再開する。

## D6: 全smokeのSDK同梱fixtureだけを現在依存へ更新する
- 背景: full23入口R1の16 extensionsでpackaged Node SDKのapp.mjs欠落による2timeout。前D4 CLI効果修正とは独立の配布fixture不足。
- 決定: 親失敗raw→test sent_back→04review/test/coding取消→codingstartで修正し、明示bundle一覧へapp.mjsだけを追加した。本体SDK/hostにfallbackや互換readerを足さない。
- 理由 / 代替案: 旧fixtureのSDKファイル列挙が新しいindex import依存へ追従していなかった。rootが同梱リスト全検索とactual source importを照合した。
- 影響: 実packaged2/外部committed同2GO、fresh修正R4=0、strict後親へ復帰。製品不変更なので既にGOの恒久1〜15は再利用し、失敗した16から残23までを確認する。全23一括成功と偽らずraw/実行headと範囲を分けて最終記録する。

## デバッグ D1: test の原因究明を省いた（2026-11-17T02:12:05Z）
- 背景: test の差し戻しが 3 回（上限 3）。
- 決定: 原因究明（aidev debug start）の委譲を省いた。
- 理由: 実state_changedを遅延させた実SDK/native/served VueのDOM試験で再現済み。App.vue watch(items)がguarded app/view選択の消失時もchoose(next,true,false)で自動focusを要求し、既に移った外部controlのfocusを区別しないことを特定。直前2件はHTTP分類と同梱fixtureで独立した原因であり、未知原因の修正反復ではない。

## D5: 親統合の着地と残サービス継続
背景: 5子は局所reviewまででdeliverせず、親で全結合を受入した。
決定: 本家族の実装規模はcaa32efからの差分を親deliverで一度計測する。上位T7は開いたままartifactへ継続し、利用者指定どおり途中push/PRはしない。
理由・代替案: 子と親で実装規模を二重計上せず、現在実測と未検証範囲を分離する。
影響: 親test119/恒久23のhead別証跡とfresh final0を根拠にlocal commitする。
