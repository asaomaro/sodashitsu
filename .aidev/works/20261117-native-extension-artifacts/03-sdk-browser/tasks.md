# タスク: 成果物SDKとbrowser consumer

## 実装方針
親で凍結した03の範囲を、同じcurrent契約のSDK、作者例、実結合試験の順で消費する。通常call transportを共有し、自動retryや旧stamp readerを追加しない。実server認可とCoreをmockで受入済みにしない。

## 作業順序と依存関係
下の依存に従う。全結合受入は親testへ残す。

## リスク / 留意点
bearer token/pathは診断へ出さない。NodeのmtimeNsは負値もEuclidean分割し整数を文字列で運ぶ。不明openは再送せず、表示破棄後の応答を再表示しない。opaque子のEscapeは親へ伝播せずTabで外へ戻る。WebRTCを含む通信完全遮断を保証しない。

## テスト方針
SDK strict shape／stamp／応答／redactionと実stdio、実current grant／HTTP／served Vueでnamed開閉、失効、入力所有、late応答とfocus、通常fetch/frame/WS拒否を確認する。重要保護の負対照は一保護／実実行／exact復元。恒久入口を外部committed worktreeで実行可能にする。taskcheckはT1,T2、試験とdocsのT3はcrossへ。crossとfresh finalは省略しない。

## タスク
- [x] T1: Rust／Nodeのcurrent artifact APIと正確stamp／秘密応答型を実装する
  対象: crates/extension-sdk/src/lib.rs／runtime.rs／新artifact.rs、packages/extension-sdk/src/index.mjs／新artifact.mjs／index.d.ts、crates/artifacts/src/request.rs、research A6
  依存: なし
  AC: AC1, AC3, AC5, AC7, AC-I2
  検証: exact整数／負mtime、strict path／UUID／shape、response token/path/TTL一致、redaction、不明no replay、両言語scoped test。protocol／秘密所有のtaskcheckを掛ける。
- [x] T2: 実bindingを使う両言語作者例とnamed成果物表示を接続する
  対象: crates/extension-sdk/examples/app.rsを参照した新artifact.rs、packages/extension-sdk/examples/app.mjsを参照した新artifact.mjs、server/runtime/panes/source.rs::scope_snapshot、research A6,A7
  依存: T1
  AC: AC1, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: 実current pane／instance／明示project、named開閉、opaque iframe、late結果／display version、focusとkeyboard、known参照close／unknown no retry。所有と表示状態のtaskcheckを掛ける。
- [x] T3: 実producer→consumerの試験入口／恒久smokeと現在docsを整える
  対象: scripts/smoke／新smoke_artifacts、packages/webの既存browser検証入口、docs/display.md／docs/extensions.md／SDK作者手順、research A7
  依存: T1, T2
  AC: AC1, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: 実Rust／Node／actual session grant／nativeHTTP／servedVueの結合。大きなfile、close／失効、opaque DOM／通常通信制約、Tab退出／入力非漏洩、既存回帰、負対照とexact復元。子は入口とscoped結果、親は全結合／外部committed受入を担当する。

- [x] T4: 正式回帰で見つかった既存browser試験の観測寿命を補正する
  対象: web/tests/browser.spec.ts:303 current welcome選択、web/tests/registrations-browser.spec.ts:167 応答本文の読取順
  依存: T3
  AC: AC7, AC-I5
  検証: full回帰116/118と無変更scoped2/2のrawを保持。再接続後の最新実welcomeを使い、UI遷移前に最初の実応答本文の完了を待つ。current grantをfake/retryで救済しない。テストのみなのでcross R2／fresh finalで独立点検する。
