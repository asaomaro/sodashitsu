# レビューガイド: 固定renderer producer

## 変更概要 / 目的
public固定pageをRustへ埋め込み、extension本文を公開HTMLや親認証realmへ載せずに描画する。実際のnativeAPIとVueの表示面consumerは04/親の次工程。

## 重要ポイント
- display-frame/protocol.tsとbridge.ts: strict budgets/duplicate/depth/node、標準reviver source→BigInt、source/origin/nonce/一port、一回renderとclosed世代。
- sanitize.ts/static.ts: Marked18.2.0→DOMPurify3.4.18のHTML profile→明示DOM/URL/CSS正許可。node10000/depth64、検査済みDOMだけを挿入、文字列form field/submitter/重複拒否/trusted preventDefault。
- script.ts: 作者より先のimmutable soda.action/trusted Escape、限定message、inline作者起動。親auth/terminal objectは渡さず、同realmを認可境界と呼ばない。
- host.ts: first loadとhelloを揃える一window/nonce/port owner。blank ready後にconsumerが一render。static0/script-1の初期tabIndex、閉鎖/旧port/二回load/visible ping/timeoutを回収。
- build-display.mjs/assets.rs/http.rs: 自己完結static JS/script inlineの3固定assetだけ、専用HTTP CSP sandbox/permissions。mainはframe-src selfのみ追加。

## 処理フロー
fixed page+fragment nonce→source/window/origin/nonce/first-load照合→一port→blank ready→consumerのrender→trusted action/exact data→close。native backend frame.ready ACKをこの間に置く接続は04。

## 検証 / リスク
46 unique/32保護負対照、修正の再review含む各独立点検0、committed外部4入口と修正2入口GO。test-result.md/decisions D1〜D7にrawと境界がある。正式testのstatic Tab不具合は先にFAILEDを保存し修正した。任意JSのhard CPU/heap・navigation事前全面遮断、他OS/正式性能、Vue/PTY/IME/設定dialog/SDK全結合は未受入。
