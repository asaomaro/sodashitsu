# 判断記録

## D1: 現在の成果物配信を独立full workにする
背景: 上位native移行T7でapp familyは2cf0e6fまで受入済み。大きい成果物のHTTP配信と所有失効は未提供。
決定: 利用者の全機能移行/autonomous指示に従いfullで要件→research→design以降へ進む。固定参照は機能調査だけに使い、現在Rust APIを定義する。
理由・代替案: FD/IO/期限/権限/CSP/ブラウザを跨ぐ振る舞い追加でありlightには該当しない。初回移行や旧stamp/JS数値の互換は作らない。
影響: rootが一次照合・実装、重要所有taskcheckとcross/fresh finalを行う。途中pushせず、家族完了後も残機能へ継続する。

## D2: current bindingと正確なstamp、限定HTTPを使う
背景: private Chromium spikeでopaque script内の限定origin/path frameを表示できた。現在appにはUUID instanceと明示projectがあり、Node版stampはJS Numberだった。
決定: current artifact.openはinstance UUIDを明示し、project-relative pathとdecimal stringの整数stampを使う。symlinkは各path成分で拒否する。streamは64KiB単位、owned IO managerでblocking仕事を追跡する。一般directory公開やsnapshot copyは行わない。
理由・代替案: 巨大本文のJSON化／全量保持／新旧stamp互換を避け、source currentとFD identityを一致させる。private persistのmode policyを一般成果物へ広げない。
影響: opaque子内のEscapeを外へbubbleさせる保証はしない。作者例はTabで外側操作に戻れてから既存Escapeを使えるよう実DOM確認する。IOの絶対時間上限や同inodeの瞬間的書換えのimmutable snapshotは保証しない。

## D3: bearer navigationとHEAD最終認可を明確化
背景: design独立R1でCSPが防ぐ通信とknown bearer自己navigationの境界、HEADのIO後再検査不足が指摘された。
決定: 他artifactのfetch／子frame／DOM拒否とknown bearer URLへの自己navigationを区別し後者の限界を明記。GET／HEAD header確定直前に同じ現在再検査を行う。既存transport20秒に合わせstream寿命15秒／進行待ち5秒とする。
理由・代替案: bearer所持者が直接読む権限をCSPで禁止できると誤説明しない。IO中の失効を成功にしない。
影響: browserは実際の拒否対象を観測し、HEAD遅いIO失効も負対照対象にする。

## D4: 3子の単層分割でproducerから共同検証する
背景: strict DTO／Linux FD／owned IO、actual認可／HTTP／CSP、両SDK／browserまで数十fileが見込まれ、単独ピースで製品利用が完結しない。
決定: 01-core→02-runtime→03-sdk-browserに凍結分割する。親coding無し、子は単独契約までreview、親で12ACの全結合とdeliverを行う。
理由・代替案: filesystemが開けることと製品権限を混ぜず、実装順に小さい差分で点検できる。過剰な細分化や多段子はしない。
影響: 各子tasksで凍結範囲内だけ分解。親T4はtest/review/deliverで消化しcoding/check件数に加えない。

## D5: T1の中間失効を世代で追跡
背景: 02-runtime T1独立点検でproject／scriptの往復変更により古い参照が復活するmustを修正前3caseで実再現。
決定: current TargetにSource instance別ownership世代と実script設定versionを含め、最後のguardで比較する。Source indexは固定32byte fingerprint＋revisionだけ、永続保存しない。
理由・代替案: watch coalescingを権限失効の履歴に使わず、全Source revisionで無関係focusまで失効させることも避ける。
影響: 親designの復活禁止を具体化。詳細は02-runtime/decisions D2と16runtime／Source21／6負対照、T1再点検R2=0。Core契約や保存schemaは変えない。

## D6: 通常通信のCSPとWebRTC限界を区別する
背景: T3の現Chromium実測でCSPのWebRTC指定付きでもloopback UDPを4件観測。固定参照の既存script-html仕様も同じ信頼境界／限界を明記していた。
決定: 承認済みで信頼するscript-htmlの二重許可を維持する。AC6の通信判定を通常HTTP／WebSocket／frame／DOMへ明確化し、全ネットワーク遮断保証は対象外へ明記。quoted標準directiveは将来対応向けに設定するが現ブラウザで効くと説明しない。
理由・代替案: 利用者が選んだ拡張のスクリプト実行を無断で静的HTMLへ変えず、既存の信頼境界を保つ。OS sandboxや通常CSP以上の隔離を承認済みと誤主張しない。
影響: 現在の実測rawを保持し、docs／設定説明／親testの未遮断限界へ引き継ぐ。利用者の新しい製品方針を必要とする変更は無い。

D6補足: requirements内部点検R2のshould1（機能要件だけ無限定の通信禁止が残存）はreport後、通常HTTP／WebSocketのCSP制限とWebRTC等の非保証へ統一。既存12個のAC ID／利用価値／承認済み信頼境界は変えない。最終親reviewで補足差分を照合する。

## D7: 親統合で三つのproducer/consumerと残穴を閉じる
全子review完了（01 3a7b532／02 3676a02／03 d309234）。子のCore36／server201／SDK-browser215は別scopeの証拠として保持し、単純加算やfiltered/再実行の水増しをしない。親は全子完了後のcommitted独立targetで恒久--artifactsを実施し、actual SDK/Authority/Source/CoreIO/HTTP/servedVueを再結合して12ACを受入する。CSPと秘密URL、通常通信/WebRTC/known bearerの境界、所有失効とshutdownを子の検証とrootのsource照合で一件ずつ閉じる。
設計冒頭にarchitecture確定前の「shared crateを増やさない」が残ったため、既承認のCore分離へ文言だけ同期。current API／limits／保存schemaは変更しない。上流doccheckの追加ラウンドは作らず親最終reviewで整合を確認する。

## D8: 親結合R1の失効待ちGETをHEADへ修正する
committed親smokeでclose直後にGETが200本文配信を開始し、その正常失効中断をPlaywrightがabortedとして返した。03のintegration fixtureの読出し待ちをHEADへ変え、返るstatusだけを明示的に確認する。私的fixtureのURL/sessionがPlaywright失敗詳細へ出たため原本はprivate600で保持し、repo rawは秘密のみ伏字にする。製品のclose/stream cancel/認可は変更しない。

## D9: local deliver後も上位残機能へ継続する
remote無し／tracker none、製品実装はmainへ未着地でfeature/rust-migration-implementationのtask commitへある。利用者指示に従いこのfamilyもlocal履歴で着地し、途中push/PR/人間reviewを実施済みとは扱わない。最終pushは全task完了後、履歴を維持する。上位T7は未完了のままtask/desktop routingを続け、他OS/正式性能も未受入として進捗へ同期する。
