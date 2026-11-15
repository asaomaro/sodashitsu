# 要件: native拡張登録model

## 背景 / 課題
利用者の互換処理全面不要方針に従い、JSON/RPC/disabled stateと旧ECMA正規化撤去が完了した。残る設定/承認/起動の型は相互依存し、一括変更すると数十fileを超える。まず恒久的に使う新規登録modelを独立の小leafとして検証し、次のnative承認modelとconsumer結線で旧readerを削除する。charterなし、親native-sodashitsu T2を継続。

## 目的 / ゴール
Nodeとnative Rust拡張の実行先・権限・表示定義を、旧コマンド解釈やUTF16へ依存せず表せる単一current登録modelがある状態。

## ユーザーストーリー
- US1: 拡張作者としてJSはNode、Rustはnative argvで明示登録したい。不要なshell解釈や実行基盤の推測を避けられるから。（AC1）
- US2: 利用者として表示/許可/作業フォルダを登録し、異常な設定を有界に拒否したい。通常機能と承認の境界を単純に保てるから。（AC1, AC2）

## 対象範囲
標準JSONとUTF8型のnative registration core、typed Node/native実行設定、主画面/追加ビュー/権限の通常機能、手製正負試験、production core smoke/資料。旧config/approval/launchの全consumer切替と物理削除は後続work（未完了として明記）。新旧の変換・alias・旧型へのadapterは作らない。IO/起動・package install・server/UI結線は対象外。

## 機能 / 非機能要件
- F1: version付きcurrent schemaだけを読む。Node scriptとnative program/argvを区別し、旧command形式や未知項目/不正値を拒否。通常のoptional/defaultは認める。
- F2: 登録id/説明/有効化/許可/応答停止policy/user cwd/主画面と追加ビューの機能をnative型で表す。project cwd指定は拒否。
- F3: 入出力・depth/node・登録/引数/ビュー/文字列を有界に検証し、重複を拒否。診断に本文を含めず、parse成功を承認/起動許可と扱わない。
- F4: full/autonomous aidev、root実装、重要taskcheck/cross/fresh final/外部committed smoke、task別local commit、途中pushなし、実state/稼働環境不変更。

## 完了条件
- [ ] AC1: native registrationでNode/nativeと通常の表示/権限/作業フォルダを表現し、旧shape/alias/UTF16/旧module依存がない。
- [ ] AC2: strict shape/重複/標準JSON/limits/scope/immutable型の手製正負と全consumer compiler/staticが通る。
- [ ] AC3: production登録core入口・外部native smoke/独立レビュー/local着地を通し、旧consumer残存と次の承認・結線workを明記する。

## 調査事項
実行設定/主画面と追加ビューの通常機能、上限とnative型の不変条件、feature/全consumer結線の分割をrootで確認する。UI変更なし。
