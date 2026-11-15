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
