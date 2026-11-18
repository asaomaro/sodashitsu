# レビューガイド: 現在の担当情報

## 目的と境界
現在のterminal/runの担当・根拠・鮮度を、Rustのactual観測APIからVueのreadonly dialogへ直接表示する。Node互換reader/初回引継ぎ/架空readyやinput grantを追加しない。入力制御・hooks・会話等は上位へ残す。

## 非自明な処理
```mermaid
flowchart LR
  raw[raw state/status/phase と同期selection/page] --> invalidate[対象変更でclose/cancel/世代失効]
  open[明示open/refresh] --> slot[actual promise 1 + latest intent 1]
  slot --> http[Cookie-only current HTTP]
  http --> strict[strict DTO / 3UUID / epoch / generation照合]
  strict --> view[readonly推定表示]
  view --> ttl[要求開始とserver期限のminで失効のみ]
  invalidate --> settle[実promise終結までslot所有]
  settle --> slot
```

- `web/src/agent-observation.ts:22`: request/replyのshape/UUID/enum/有限time/状態と根拠・相関。raw duplicateやUTF8上限も受信前に検証。
- `web/src/client.ts:547`: existing bounded HTTPを利用し、epoch/ready/cancelを応答後にも照合。入力connection grantは送らない。
- `web/src/agent-client.ts:29`: visibleはこのowner一箇所。updateはclose/失効だけ。cancel通知でactual slotを空けず、finallyでのみ返す。再openには最新intent一つだけ。
- `web/src/agent-client.ts:74`: relative one-shot期限はデータ破棄のみ。serverの未来時計/遅延でlocal開始+5秒を超えて延長しない。
- `web/src/App.vue:52`: raw publicationでsyncし、Vue coalesce前にPJ/status ABAを失効。selected/pageは同期watch。既存managementOpen/input/PaneView blockedへ接続し端末を再生成しない。
- `web/src/components/AgentObservation.vue:33`: native dialogのopen/closeだけでfocusを移す。受信結果をwatchしてfocusしない。見出しfocusability/Tab/IME/cancel/current opener fallbackとイベント境界。

## 検証と制限
unit475/actual served13/related8成功。新機能64unit+12browserをcommitted独立targetの恒久smokeで再確認。38論理45variantのguard陰性は実変異/build/named failure/exact復元。`test-result.md`が原文logと正式環境SHAを参照する。Linux専用fixtureであり、実モデル・他OS・正式PSS/CPUを受入したものではない。親の全結線reviewと残移行は継続する。

## R1修正
期限切れでも結果textareaを同一DOMとして維持し、本文だけ空にする。stale時にそこを読んでいた利用者のfocus/Tab経路を保つ。過去のsnapshotは保持しない。
