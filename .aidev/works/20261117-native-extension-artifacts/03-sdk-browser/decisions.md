# 決定記録

## D1: 同じcurrent DTOと通常callを公開する
SDK RustはCoreのstrict Open/Stampを再利用しtyped Referenceを追加、Nodeは同じshapeとexact BigIntStats helperを追加する。Referenceは通常診断でtoken/pathを出さず明示pathだけをUIへ渡す。未知結果の自動retry無し。

## D2: SDK module依存をパッケージ試験fixtureへ含める
index.mjsの追加exportに伴い既存の二つのSDK module列挙fixtureも更新する。アンカー外の探索1件。通常パッケージ動作の検証であり互換処理ではない。

## D3: 作者例は一つの現在mainまたは非band viewを選択する
明示project内report.htmlを通常metadataで選択し、serverのactual権限／FSチェックを省略しない。表示HTMLは両言語で同一素材を共有し、frame nonce＋操作epochでlate結果を破棄する。iframe内へ自動focusしない。close不明を成功とせずunknownを表示。consumer timing試験は既存display-frame.spec.tsへ追加（アンカー補足の探索1件）、実SDK結合と混同しない。

## D4: current文書を接続し、既存の信頼境界を設定文へ示す
旧repo docs/extensions.mdはnative repoに存在しないため、実在docs/display.md／extension-sdk.md／node-extension-sdk.mdに現在契約を記録する（アンカー外探索1件）。既存の許可ダイアログに信頼する拡張だけを対象としWebRTC含む完全遮断を保証しない短文を加える。新しい承認フローは作らない。

## D5: 正式test R1の既存fixtureの二つの観測raceを補正する
raw記録→test sent_back→coding unapprove/startを実行済み。全118回帰の2失敗は、初回welcomeをcurrentとするHTTP試験と、全responseのbodyをfloating promiseで読む試験にある。無変更の該当2件の限定再実行は2/2成功（既存fixtureの間欠性）。base0a0a8feの独立targetでも限定確認し、切分けは各最大2回に留める。製品の認可失敗をretry/偽grantで隠さず、試験に実接続更新を明示し最新welcomeを取得、実readの本文完了をUI遷移より先に待つ。公開機能の追加はなく、T4はtest観測寿命の補正。新taskのACを対応しcross R2/fresh finalを受ける。追加アンカー探索2件、coding全体unplannedは5。

## D6: 親統合R1から失効待ちのHEAD観測へ戻す
親raw→test sent_back→03 review/test/codingを逆順unapproveしてcodingへ戻した。本文の取消を検証失敗と誤解しないよう、実HTTPで状態だけを待つpollをHEADへ修正。実際の大きいGETと中断は02/実browserで確認を維持する。crossは既に2回で上限なので追加roundやtaskを捏造せず、修正は最終独立review R2と親cross再点検で確認する。

D6補足: test helperはHEAD transport失敗を固定診断で再throwし、Playwrightのrequest URL/cookie入り例外をrepoへ出さない。statusのassertや実HTTPをstubせず、network失敗も成功に変えない。
