# 要件: native拡張無効化状態

## 背景 / 課題
利用者は移行・互換処理不要、完全新規利用者向けと指定した。JSON/RPCと旧値正規化撤去が完了し、拡張無効化状態にRawJson/UTF16/旧version読取が残る。charterなし。親native-sodashitsu T2の継続。

## 目的 / ゴール
画面から無効化した拡張がRust版自身の単一current状態として保存・復元され、古い/不正な記録は実行許可や自動変換へ利用されない状態。

## ユーザーストーリー
- US1: 新規利用者として無効化を再起動後も保持したい。意図しない拡張起動を避けられるから。（AC1, AC2）
- US2: 利用者として読めない状態を勝手に書き換えず保持してほしい。原因の確認や修復の判断を失わないから。（AC2）

## 対象範囲
state model/Storeと全String key consumer、現行状態schema、標準JSONのnative試験、production smoke/current資料。設定/承認/起動とraw_json全体、terminal、全製品serverは次のwork。Node/native通常拡張は継続する。

## 機能 / 非機能要件
- F1: UTF8 Stringと標準JSONの単一current schemaで無効化keyを保存。旧形/alias/重複key/不正値を推測・変換せず拒否。
- F2: missing状態は通常の空初期化。読込失敗は全拡張を無効とし、不正/未知版/読込不能な既存記録を変更操作で上書きしない。正常状態の無効化/解除/再読込と有限retentionを提供。
- F3: 保存のsingle writer/取消/timeout/commit状態と受理済worker所有、screen権限/失効を保持。診断へpayloadを出さない。
- F4: full/autonomous aidev、重要taskcheck/cross/fresh final/外部committed smoke、task別local commit、途中pushなし、実state/稼働環境不変更。

## 完了条件
- [x] AC1: stateとconsumerからRawJson/UTF16/旧readerがなく、標準JSON/current shapeの正負・key・重複・予算・retention試験が通る。
- [x] AC2: missing/正常保存復元/不正と未知版のfail-closedかつ非上書き、取消/単一writer、controller無効化とread再検査が通る。
- [x] AC3: production state入口、全consumer/staticと隔離process、外部native smoke、独立review/local着地を通し次config等へ継続する。

## 調査事項
key/known集合の実際の上限、全consumer、BOM除去のshared helper、corrupt自動修復の削除範囲をrootで確認する。UI変更なし。
