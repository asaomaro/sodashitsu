# レビューガイド: 現在パッケージの作成/検査

目的はRust/nativeとNodeの配布物を可搬な現在形式で作り、コードを実行せず内容と整合性を検査すること。install/台帳/有効化/削除・業務servicesは次workで、親T7は未完了。

1. `manifest.rs`: private wireからだけ検証済みManifestを作る。portable path/casefold/親子衝突/targetと現在Entryの制約を確認し、bindで無効Entryへ変換する。これは承認や登録ではない。
2. `bundle.rs`: 8byte magicとu32長、小さい厳密JSON header、raw payload。全体32MiB/個別8MiB/128files、順/hash/offset/過不足を確認。Packageは入力bodyを借用し、Builderは一つのpayload Vecへ最終headerを入れる。VM heap/RSS保証とは呼ばない。
3. `io.rs`: source根/各子と同じFDを固定、read_stableとroot再確認、outputはliteral leafとCreateOnly。sourceの末尾slash/dotとoutputの存在しないdirectory/.の回帰を修正前FAILEDで捕捉した。複数fileの同時snapshotとfsync durabilityは提供しない。
4. `sodactl/plugin.rs`: signal setupが受付前、所有はoperation→pending/settlementまで。取消/期限後もactual effectとcleanupを保持し、開始済commitが完了しても124/130/143を成功0へ丸めない。TokioのOS handlerはplugin process寿命へ残る。通常の認証/debug経路はこの初期化を実行しない。
5. 実IO/private gate/実CLIと実SIGINT/TERM、現在Rust SDK binaryとNode SDK一式のinert pack/inspectを検証。Pythonで全hash/byte/containerを独立照合する。既存20を保持し恒久21本目を追加、committed別worktree/別targetで検証する。

エラー/Debugは固定カテゴリと数値、自動診断へraw payload/OS本文を出さない。明示inspectのmetadataは利用者が読むために出す。verifiedは署名/コード安全ではなく形式とhashの整合性。テストfixtureのpaused-clock停止/分類ミスも証跡を保持し、負対照は単一保護のactual rebuildとbytes/SHA厳密復元後の再buildで確認した。test-result/reviewに独立点検と最終結果を残す。
