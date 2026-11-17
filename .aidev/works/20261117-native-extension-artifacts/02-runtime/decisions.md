# 判断記録

## D1: 凍結runtime producerを現在の実権限へ接続する
背景: 01-coreは3a7b532まで36unique／9負対照／committed release36／fresh final0で単独受入。FS選択と有限IOだけで製品許可ではない。
決定: 親凍結02のactual RunContext／Authority／Source／UUID binding／script gate、予約台帳と失効、HTTP／CSPとserver停止を実装する。scopeを再決定しない。
理由・代替案: publiccallerの文字列owner／pathを許可にせず、actual currentのproducerへ結線する。
影響: rootが一次照合／実装、3重要taskcheck＋cross／fresh final、各task local commit。T4はtest/reviewで消化。SDK／served browserは親へ未結合として渡す。

## D2: 中間失効をcurrent世代へ残す
背景: T1独立R1のmustで、watchが中間変更をまとめると現在値比較だけでは旧参照が復活することを確認。修正前project2＋script1がnamed FAILED。
決定: Sourceがinstance別に所有に関わる現在projectionのSHA256（32byte）と最後の変更revisionだけを導出保持し、publish時に変更／削除／再作成を記録する。Targetは同snapshotのinstance世代と実script設定document versionをcaptureしてRegistry→Source→Display→Artifact内で比較する。
理由・代替案: 全Source revisionを使うと無関係focus／label変更でも失効する。全project文字列を台帳へ複製せず、固定size fingerprintに留める。Sourceの派生indexは許可型ではなく実Authorityが必須。
影響: current main/view、project／cwd／key／decl／target／placementの往復を追跡、通常label／focus publicationは世代維持。Source／Hub21回帰もPASS。実保存schema／旧readerを変えない。

## D3: 非稼働時は監視を休止しCore終了までleaseを所有する
背景: 新規artifact ownerの無条件100ms tickは軽量化方針に合わず、Core caller timeout後の実IOは別ownerで継続し得る。
決定: entry／pendingが空なら定期tickを休止し、再開時はmissed tickをSkipする。artifact owner自身がCore.shutdownをjoinしてからStateFilesを放す。panic／abort時もguardがCore joinとleaseをowned cleanupへ渡す。
理由・代替案: 通常Shared drainだけに依存せず、abnormal owner終了でも開始済みIOのleaseを早期解放しない。
影響: 参照無しのidle poll無し、開始済みIOの絶対停止時間を保証せずincompleteを成功扱いしない。

## D4: bodyはFDを保持せず、実HTTPと段階検証する
背景: T2はactual server route／HEADとstreamのconsumerを必要とする。
決定: LeaseはWeakBroker＋UUIDのみ、EntryとCore IO jobだけがFDを保持する。初回stat後にGET／HEAD共通の現在検査、pread後にchunk確定の現在検査を行う。Body未pollでも4slot／5秒待ち／15秒寿命とowner sweepで回収する。
理由・代替案: 巨大本文を全量メモリへ載せず、read取消後のCore IOと論理streamの回収を区別する。
影響: private現Rust save/restartで実Serverを起動し、production ScreenPortsが採用した実contextをtest-only accessorで観測してbearer HTTPを検証。SDK NDJSON／実WebSocket-GUIの結合とは主張しない。

## D5: alltargets lintの既存test-only styleを整える
背景: T2 consumer接続後のserver alltargets clippyで、既存testのnested iflet／pause型複雑度／unused importを検出。
決定: 同じ条件のlet-chain、同一型alias、未使用import削除だけで修正し、抑制attributeを足さない。
理由・代替案: 完了チェックに警告を残さず、既存試験の意味と実装境界を変えない。
影響: apps/semantic/tests、apps/worker/tests、storageのcfg(test)型、extension_runtime import。製品動作差分無し、cross／finalの差分へ含める。追加探索1。

## D6: actual CSPとブラウザの非保証範囲を分ける
背景: T3で標準directiveの語義と現ChromiumのWebRTC実装を追加一次調査した（追加探索1、全体2）。
決定: Headerと通常HTTP／WebSocket／frame／DOM隔離を実装し、WebRTC全経路遮断は保証しない。親D6／requirements補足R2へ根拠と限界を記録、信頼済みscript-htmlの既存許可を維持。
理由・代替案: unsupported directiveを送るだけで遮断に成功したと主張せず、スクリプト機能を無断削除しない。
影響: Chrome153でdirective有り／controlともloopback STUN4packet、rawを保持。現在server201の試験成功とは別の未遮断限界として親／03へ引き継ぐ。
