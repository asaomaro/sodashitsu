# 決定記録

## D1: まずloopbackの実起動sliceを成立させる
- 背景: N0 cleanupは完了。基盤libraryだけの実装を優先せず、起動できるserver/CLI→PTY/Vueへ進むというuser方針。
- 決定: native auth/domain/persistをHTTP/WS/CLIへ直接接続する。remote/LANはTLSを先に実装する次sliceまでbind拒否。親T4をこのleafだけで閉じない。
- 理由: 使える実成果物を先に作り、非TLSのremote公開を初期実装に混ぜない。converter/旧client bridgeは作らない。
- 影響: full/autonomous研究/設計/構造設計、重要所有taskを独立点検、次のTLS/PTY/Vueまで継続。

## D2: worker完了をjoinし、HTTP応答が枠を保持し続けないようにする
- 背景: 実装時にAuthServiceがworker JoinHandleを保持せず、healthStoppedはGuard Drop中にも観測され得ると確認。process leaseの最終解放を保証するにはtask自体の完了が必要。response readerが止まる場合もHTTP connectionを有限にする必要がある。
- 決定: native AuthServiceに取消安全なwait_stoppedを追加し、JoinHandleをInnerに所有（workerはInnerを持たず循環なし）。終了後だけtakeし、cold/dropでも元のGuardを保持。runtimeのauth shutdownはjoin+pool0を待つ。HTTP接続全体は20秒期限、既存header/body/handler予算も維持する。
- 影響: T1にauth/state.rsを追加、unplanned_lookups=1。旧compatや一時bridgeではなく通常lifecycle API。重要taskcheck/実再起動試験で検証。

## D3: current persist poolの実上限2を使う
- 背景: 初回runtime6試験がstartup Internalで失敗。rootがwith_limit本文を開き直し、current APIは1..=2を受理することを確認。researchでsignatureだけを拾いlimit4を仮定したのが誤り。
- 決定: new runtimeのpoolを2に訂正し、既存primitivesの上限を広げない。Tokio blocking上限4は別の実行executor予算として維持。
- 影響: unplanned_lookups=2。designを実物へ訂正、startup回帰の正対照後にこの1行だけlimit4へ戻す負対照/復元を行う。初回失敗rawを保持。

## D4: CLI secretのcanonical検査とmanager失敗後のwaitを修正
- 背景: T2 R1で43文字alphabetだけでは非zero padding bitsを受理する点を指摘。rootはbinary結線中にServerHandle.waitがJoinError時にcompleted handleを残し、二度目waitでpanicする点も確認。
- 決定: clientはbase64url厳密decode32bytes/再encode一致を検査（既存base64 0.22.1を直接使用）。envは通信前exit2、Set-Cookieは不正responseとしてexit1。ServerHandleはawait前にtakeせず、completion後はJoinErrorでもtakeして二度目をClosedにする。
- 影響: T2のproducer runtime/mod.rsと専用unitを追加、unplanned_lookups=3。両方fix-only負対照101/exact復元/再build正対照0。重要T2再点検に修正差分を含める。
