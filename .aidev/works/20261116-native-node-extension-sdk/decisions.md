# 決定記録

## D1: 親T7のNode SDKを独立full/autonomous workで継続する
- 背景: Rust SDKのba12519着地後もnative全体は未完了。前work D2/親T7がNode SDKを独立sliceへ明示分割済みで、利用者は確認不要の間の継続とtaskごとのlocal commitを承認している。
- 決定: 新公開API/IO所有/取消/JSON値/実peerを扱うためfull、researchとarchitectureも実施する。humanGatesなし。既存featureブランチを維持し、root実装と独立点検で進める。
- 理由・代替案: 行動不変の小変更ではなくlight対象外。RustSDK/package/servicesを一つの巨大差分へ混ぜず、単独検証可能なNode側へ限定する。旧Node互換再現を追加する理由はない。
- 影響: 全工程の状態はCLIだけで更新し、実装単位はtasksで数十files以内か判定。途中push/PR無し、完了後もpackage/services/残UI等へ継続。charter/backlog出自は無い。

## D2: 組込みNode APIと明示所有のpure ESM SDKを採用する
- 背景: 現在hostの標準Value/方向別上限とNode24/26のJSON/stdio/逆圧を原典と実probeで確認。Rust Futureの未poll所有やstdioFDcloseはNodeへ同一視できない。
- 決定: Node>=24のpure ESM+型宣言、private Session state、strict標準JSON検査とBigInt表現、8要求/8MiB送信/event32・8MiB、単独reader/writer、Abort/期限のqueuedとwriting区別を採用。generic実closeとstdio占有解除をreportのmodeで分ける。
- 理由・代替案: Rust bridge/別JSONengineやnpm runtime依存を増やさない。JSON.parseだけではduplicate拒否/大整数保持が不足し、stdout.destroy closeイベントだけではFD解放を証明できない。SDKでprivate _handle/強制process.exitを使わない。
- 影響: design R1の2指摘は送信待ちqueueとevent queue、reason/件数集合の最小明記で対応。architectureでowner/終了順を具体化し、scopeはNode SDKだけで維持する。

## D3: 4実装taskと正式受入taskを分け、Node SDKを段階commitする
- 背景: strict codec・stream所有・stdio・実hostが相互依存し、16–21product filesで一つのNode SDKを構成する。正式committed外部test/review/deliverはコードcommit後に実施する必要がある。
- 決定: T1–T4を順に実装しlocal commit、T5はtest/review/deliverで消化してcoding承認時には未チェックで残す。task境界はJSON/wire、generic所有、stdio/型、実結合/手順。T1–T3重要点検、T4 tests/docsはcross、T5は実行記録だけなのでtaskcheckへ数えない。
- 理由・代替案: 正式受入をcode未commitの段階で完了扱いしない。独立package/servicesを混ぜてsubtaskや巨大workにしない。通常phaseは同じaidevのまま省略しない。
- 影響: tasks_planned5、coding時tasks_done4が正常。T5を終えて全AC/verifyを満たしてlocal deliverし親T7を同期する。stdio claimはprocess共通の同一ownerとして複数importでも排他し、worker/非対応stdioへ成功のふりをせず実型で拒否する。

## D4: 小さいreadとNodeの安全なAbort subscriptionへ具体化する
- 背景: Nodeのread(size)はsize未満のbufferを即返さず、短いhelloでhostと待合せる。通常のAbort eventは他listenerのstopImmediatePropagationで阻止され得るとNode原典が説明する。
- 決定: 読取はavailableと8KiBの小さい方、空ならread(0)+readable/end待ち。Abortは組込みaddAbortListenerとDisposableを所有する。受付中の例外でも既に作った同じ要求Promiseを返し、未観測のrejectionを増やさない。
- 理由・代替案: 定量windowの充足待ち/周期pollやユーザーreasonの診断転写を使わない。Node24/26のpublic APIのみで通常のcallback/listener所有を実現する。
- 影響: designの8KiB上限readを最小具体化、上流点検roundはresetせずT2重要点検と最終reviewへ渡す。scope/ACやstdio/ownedの分離は変更しない。

## D5: SDKの153試験/外部20smokeとfresh finalを通し、packageへ継続する
- 背景: 各task local commit後、e920eefのcommitted別worktree/別targetで全20smokeと153unique試験が通り、fresh final R1指摘0件。
- 決定: T5を正式工程で消化し、本SDK sliceをlocal deliver。親T7は未完了のまま、current packageの要件/調査へ直ちに進む。ユーザー確認を重ねず、途中push/PRや履歴の書換えはしない。
- 理由/影響: remote未登録、tracker noneで外部着地の比較は省略。base ba12519からの本work変更はfeature枝上にありdefault branchへ未着地。Nodeの初回引継ぎ/互換/旧manifest readerを実装する理由はない。正式OS/性能等は親へ残す。
