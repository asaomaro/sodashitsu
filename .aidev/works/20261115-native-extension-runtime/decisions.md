# 判断記録

## D1: 親T7の実行・観測を最初のleafとする
- 背景: nativeホストは存在するが製品サーバには未接続。親T7全体を一度に扱うと設定編集・権限・配布・業務サービスを含み差分が大きくなる。
- 決定: full/autonomousで起動/観測/再読込/再起動/終了とread-only pane連携を先に接続する。設定編集・承認UI・配布・業務サービスは後続leafに残し、親T7をこのleafだけで完了にしない。
- 理由・代替案: pureライブラリをさらに増やす案より実サーバから使える価値を先に確かめる。全機能一括は点検範囲を広げる。
- 影響: 利用者のNode.js据置/Rust拡張対応・互換不要・最後にまとめてpushする指示を維持。leaf deliver後も次へ進む。

## D2: 同じstate leaseと専用受付ownerへ接続
- 背景: research F1/F5/F6/F8より、ホスト内部の停止完了だけではIO実完了を表せず、HTTP futureでの直接再起動は取消に弱い。
- 決定: private state_dirを全current拡張保存と省略cwd/HOMEに用い、管理要求を8件の専用queueで所有する。ownerが停止後もcontroller資源の実完了までStateFilesを保持する。NoServicesを使い、画面権限を生成しない。
- 理由・代替案: handler直接呼出は取消で処理を失う。実HOME推測や新config項目は不要。環境はPATH/LANG/LC_ALL/TZと隔離HOMEだけで開始し、一般資格情報を渡さない。
- 影響: 初期pane情報は開始前にpublish。後続はdomain watchからeventual追従。書込業務サービスを接続する時はこのwatchだけを副作用認可に使わず、effect owner内のAuthority確認を追加する。

## D3: 異常終了時にもleaseを回収taskへ移す
- 背景: architecture doccheck R1 should1。通常ownerのlease保持だけではpanic/abort時の所有が途切れる。
- 決定: guardにcontroller/clients/filesの回収bundleを保持し、異常Drop時は失効・fault後に独立cleanup taskへmoveする。正常時だけdisarm。
- 理由・代替案: stop要求だけではIO完了を待てない。同じdrain処理を再利用し、回収taskがleaseを所有する。
- 影響: runtime全体の強制終了は従来通りgraceful保証外と明記。T1にabort検証を追加する。

## D4: transport期限後の回収も所有taskへ移す
- 背景: T1実装でtransportの既存drainを読むと、extension待機の失敗でauth shutdownを飛ばし、10秒timeoutでdrain自体をdropする構造だった。拡張のIO待機が長い時にstate leaseが実完了後もauthに残る恐れがある。
- 決定: connections/Sharedを所有するdrain taskをspawnし、10秒はJoinHandleの待機期限とする。期限後も回収taskをabortせず、pane/extensionの結果にかかわらずauth shutdownを実行してから結果を返す。
- 理由・代替案: Workerからauthを先行終了すると他のaccepted pane操作を妨げる。全ownerの順序をtransportで維持する。
- 影響: 10秒を超えた公開結果はShutdownIncomplete、実回収後だけlease解放。T1の所有/期限試験を追加する。初回compileでは試験resolverの戻り型をPrepareErrorへ訂正した（製品挙動の回帰修正ではない）。

## D5: auth回収試験の負対照を厳しくする
- 背景: abort-leaseとaccepted-futureのfix-only負対照は失敗/正対照成功。一方auth-cleanup初版は早期returnへ戻しても通った（原ログauth-cleanup-negative.txt）。最後のAuthService senderがdropされることでもworkerが終了し、明示Shutdownの欠落を識別できなかった。
- 決定: auth observerを保持し、失敗経路でもHealth::Stoppedであることを確認してからleaseを検査する。初版の生ログを別名で残して再度負対照を行う。
- 理由・代替案: 単にsleep/timeoutを増やすより、明示回収の観測対象を直接保持する。
- 影響: 本体仕様は不変。所有の観測対象が明確になり、実完了と最終sender Dropを混同しない。

## D6: 実Rust/Node試験は明示test-supportと恒久smokeで実行
- 背景: native peer binaryはextension-hostのtest-supportでだけbuildされ、通常server製品へ同梱しない。
- 決定: serverの既存test-support feature時に実peerケースを有効化し、scripts/smoke --extensionsが試験用Rust binaryをbuildしてSODA_TEST_EXTENSION_BINを明示する。通常cargo testではHTTPケースを実行し、skip扱いで実peer成功を主張しない。test工程では明示feature/envで全case実行する。
- 理由・代替案: 製品defaultに試験binaryを混ぜる案やtest runnerの非JSON出力を拡張通信へ混ぜる案を避ける。
- 影響: 恒久smokeを18本目へ追加。全featuresでこの統合試験を実行する時もsmokeのbuild/envが必要。T3の最初のfixture JSON括弧compile errorは原ログに保存し訂正する。

## D7: 統合試験のstate入力を現在のenvelopeへ訂正
- 背景: T3初版はHTTP stateのworkspacesをトップレベルと誤認し、pane更新の待機がtimeoutした。原ログt3-initial-state-shape-failure.txtを保存。
- 決定: domain/lib.rs::SessionDocument::serializeのschema_version/snapshot envelopeを直読し、試験の参照をsnapshot.workspacesへ直す。workspace objectも待機前にassertする。
- 理由・代替案: 製品snapshotは正しく更新されており、timeout増量や製品API変更は不要。
- 影響: 修正後4統合case全て成功。T3までのunplanned lookupはT1 auth workerと本件の2箇所。

## D8: HTTP正常系試験でも明示Busyを受け止める
- 背景: T3追加caseとの並行実行で、既存HTTP正常系のreloadがcontroller maintenanceとの排他により429となった。これは設計で明示する未受付Busyであり、本体不具合ではない。原ログt3-busy-admission-failure.txtを保存。
- 決定: 正常系のreload/対象不存在検証は明示429だけを期限内で再試行する。timeout/503/切断等の受理済み不明を再実行しない。queue上限のunitは生のBusyを引き続き検査する。
- 理由・代替案: maintenanceを停止したり製品のbusy契約を変更せず、実際の受付境界に合った試験にする。
- 影響: HTTP拒否ケースやcaller取消検証は弱めない。T3の登録変更caseも他run不変と対象run置換を確認する。

## D9: 観測で設定再読込を起こさない
- 背景: cross R1 should1。すべてのJobでsnapshot publishし、Controllerがdirtyを立てるため、log取得だけで設定IOやrun置換が起き得た。
- 決定: Logはdomain publishを行わず、domain変更と明示Reload/Restartだけで更新する。実peerで設定変更後のlog pollingがrunを変えず、明示reloadでだけ置換する回帰試験/負対照を追加。
- 理由・代替案: read-only観測の副作用と無用なidle IOを除く。controller全体のpublish意味は変えない。
- 影響: T3は製品修正を含む重要taskへ変更し個別taskcheckを追加、cross R2とfinalで再検証する。

## D10: 非UTF8のOS pathを診断JSONで安全に表示
- 背景: root点検でConfig.state_dirは絶対OS Pathを受け付ける一方、Problem.pathのPathBufをjson!へ直接渡すと非UTF8時にserialize失敗でpanicすることを確認。実pathの読み書きではOS値を保持している。
- 決定: 診断pathだけto_string_lossyへ変換し、実サーバの非UTF8 state path＋不正current設定の回帰試験を追加する。
- 理由・代替案: 診断の表示可能性を確保し、正当なOS pathをConfigで新たに禁止しない。保存/認可のpathを変換しない。
- 影響: 本体移行/互換処理ではなく、現在OS入力の通常エラー診断。fix-only負対照とT3点検対象に含める。
