# レビューガイド: 表示coreとhost接点

## 変更概要 / 目的
表示を有限な現在状態として扱う純粋crateと、実hostから呼べる同期接点を追加した。作者の本文・操作dataは通常のmetadataやDebugへ出さない。実Broker/HTTP/WS/renderer/Vueは後続子で結線する。

## 重要ポイント
- `crates/display/src/types.rs` / `wire.rs`: privateな検査済み値を公開し、unknown/旧shape/unchecked Deserializeを受け入れない。Dataはi64/u64を正確に保持する。consumerのdata_json/標準reviver source契約は親designとdecisions D2。
- `crates/display/src/model.rs`: 実runの固定owner枠と面を分け、面の更新はID維持/version更新、close後の新setは新ID。現在容量はheld snapshotとは別。TTLはmonotonic、UTCは表示metadataだけ。
- `crates/display/src/rate.rs`: 整数token bucket。close/新版/同じ登録の確認でrun rateをresetしない。ActionRateは実接続leaseが所有するための型で、viewごとに作り直さない。
- `crates/extension-host/src/controller/model.rs`: 期待Workspaceのid/cwd/project_dir、scope、allowを一つのRegistry lockで照合し、callbackまで保持する。callbackの再入/awaitは禁止。
- `crates/extension-host/src/controller/runtime.rs`: 弱いControllerLinkと本体はSharedの同じpublish/event実装を使う。初期bootstrapは許すが、Controller停止後の公開と最後のuser解放後のlinkは拒否する。
- `crates/extension-host/src/controller/ports.rs` / `pump.rs`: displayId/versionとoperationIdの現在event。actionだけをcurrent provider guardへ渡し、閉鎖は有限metadataで再構成する。default providerはstale。実transport callbackの初回結果だけが受付結果で、複数回呼出しを一回に抑える。

## 処理フロー
検査済みCommand → 現在Authority/binding（実consumerで接続）→ Modelのowner/version/容量/TTL/policy/rate → metadataまたはPrepared値。action配送はRegistry guard → providerの現在document/Model lock → 実transport受付。application queueで古くなった値は破棄する。既にOS pipeへ受け付けたbytesを取り消す保証はしない。

## 確認した範囲と残る範囲
各taskの独立点検とcross、単独契約・実host runtime・負対照、独立targetの外部release smokeを証拠とする。core fixtureは実serviceの成功を表さない。actual Hub publication、Broker/Preferences/ConnectionGrant、prepared recipients/ACK/IO owner、固定asset、served Vue/実SDK全結合、全21smoke、正式資源測定は後続02〜04と親/全体へ残る。
