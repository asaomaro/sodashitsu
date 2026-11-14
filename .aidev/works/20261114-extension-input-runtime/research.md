# 調査: 拡張入力runtime

## 調査の問い
read時の課金/行pump/ログの順、文字と保存量、既存transportの所有権を確認する。

## 判明した事実
- F1: 原典ExtensionProcess.ts onStdout:288–311はread chunkごとmax(bytes,1024)をlocal/total DebtBucketへ課金、現在chunkをreaderへpush/pumpし、次readの再開を待機する。pump:314–351は行枠50/s burst100、16行/8msでyield。protocol/src/extension.ts:30–43と既存flow/mod.rsに定数一致。停止時はtimerを取消す。
- F2: 原典ExtensionProcess.ts onStderr:483–502はStringDecoderへ渡しcutCarry後にstderrのbyte課金を行う。cutCarry:511–523はまず改行の全行をpushLogへ渡す。その後残る無改行carryを4096 UTF16 unitsで区切る。pushLog:534–543は制御文字/DEL/bidiを?へ替え、4096unitsでtruncate、ring200行を超えた分を捨てる。log:546は未完成carryも表示。名前MAX_BYTESだがJS lengthはUTF16 units。protocol/src/extension.ts:72–73が定数の出所。
- F3: 原典の4memberをASTから無改変抽出/type消去しNode StringDecoderへ結線した45traceを実行。fixtures/extensions/stderr.jsonに出所hash/抽出hash/UTF16unitsを記録。UTF8分割/不正/EOF/BOM、surrogateを切る境界、改行前の長文truncate、ring205行、繰返しEOFを含む。初回の巨大snapshot fixture案はJSON.stringifyの文字列上限で失敗したため、同じ境界を短いringoverflowと長行の別traceへ分離した。製品処理を変更するものではない。
- F4: Rust process/io.rs stdoutは64KiB read→LineReader→64packet/8MiB、stderrは4096byte read→64packet/256KiB。取消watch/receiver.closedを待機へ組み込み、packetがbyte permitを持つ。defaultはrate無結線。linux.rs:104–125がIO task作成、managerはGRACE2s後にfinishでdrain/abortする。
- F5: flow/rate.rsのDebtBucket/TokenBucketはcallerのu64ms、時計逆行でrefillしない。shared bucketに異なるepochを渡すと意味が壊れるので共有epochが必要。既存std::str::from_utf8のvalid_up_to/error_lenを使えば未完suffix<=3byteだけ保留できる。実際のdecoder互換はF3 oracleで検証する（現時点では未検証）。

## 実装アンカー
- A1: crates/extension-host/src/process/mod.rs spawn/channels、linux.rs spawn、io.rs stdout/stderr — 既存bounded ownership/readと取消。
- A2: crates/extension-host/src/flow/{mod,rate}.rs — 既存rate APIと定数。
- A3: 原典packages/server/src/extensions/ExtensionProcess.ts cutCarry/flushCarry/pushLog/log/onStdout/pump/onStderr — F1–F3。
- A4: 新規crates/extension-host/src/logs.rs/tests/logs.rs、process/limits.rs、tests/input_runtime.rs、examples/input_smoke.rs、fixtures/process/input.mjs。
- A5: scripts/smoke、.aidev/config.yml、AGENTS/README/docs/compat.md、docs/migration/progress.md — 既存7起動確認。

## 影響範囲 / リスク / 実装時の注意
低level spawnの従来挙動を維持し、新しい明示policy APIで制限を選ぶ。未来のhostはstandard policyとshared totalを必ず使う必要があり、今回は登録済みhostの安全成立と呼ばない。既定std依存は維持。ログはStringでなくUTF16を保持し、孤立surrogateを黙って置換しない。直接pushは4096byte上限で拒否し、大入力でunbounded carryを作らない。

## designへの申し送り
rateは既存process内のread境界へ置き、行JSONより後へ遅らせない。時計はTokio Instant（paused testsも同じ）と共有epoch。待機中mutexを保持しない。shared/limit追加以外のprocess所有/killを変更しない。ログは独立std部品、将来のhost consumerがStderrPacketを保持したままpushしてからreleaseする。新しいservice/controllerを作らないためarchitectureはIO所有の差分をdesign内に明示して判断する。

## 追加原典確認（coding時）
std UTF8の未完判定だけではED A0の出力時点がNodeと異なった。rootがNode v26.13.1の一次実装 https://raw.githubusercontent.com/nodejs/node/v26.13.1/src/string_decoder.cc DecodeData/FlushData:52–236を確認。末尾はleadの上位bitで広告幅2/3/4を判定し、surrogate/overlong等の意味検証より先に未完suffixを保留する。EOFは保留列全体を通常のlossy decodeする。内部の完成列decodeはRust lossyを使い、保留判定だけを合わせる。45traceを再比較する。
