# レビューガイド: native拡張アプリと公開操作

## 目的と境界
現在登録され実行中のRust／Node拡張からmain app／追加viewを開き、同じ処理を画面とsemantic CLIから使う。Domainが保存するUUID bindingと、現在のRunContext／宣言／Sourceを結び付ける。旧保存形式のreaderや初回引継ぎは持たない。

## 重要ポイント
- Registry→Source Doc→AppModel→Journalの順に照合し、IO／通知をguard外で所有する。受付、実stdin enqueue、作者完了を区別する。
- GUIは同sessionの実ConnectionGrant、CLIは実sessionを使用する。semantic CLIのために画面接続を偽装しない。
- main paneはPTYを持たず、追加viewは既存DisplayClient／FrameHostを使う。通常端末と隠れたview anchorの購読を区別する。
- attempted後のHTTP4xxを含む失敗から未実行を推定しない。known IDを読むだけでmutationを再送しない。
- app閉鎖の遅いSource通知が新しい利用者focusを奪わない。確認のrevision／epochと結果ownerはdialogの寿命から独立する。

```mermaid
flowchart LR
  SDK[Rust / Node SDK] --> Host[実Controller / Authority]
  Host --> Broker[App Broker / Journal]
  GUI[Vue / 実ConnectionGrant] --> API[認証API]
  CLI[sodactl / session] --> API
  API --> Broker
  Broker --> Hub[Hub / Domain / 通常保存]
  Hub --> Source[現在Source / UUID binding]
  Source --> Broker
  Broker --> Host
  Host --> SDK
  SDK --> Display[Display owner / FrameHost]
  Display --> GUI
```

## 主な実装箇所
- `crates/apps/src/`、`crates/extension-host/src/controller/ports.rs`: strict値と実runから採用した宣言、最終送信接点。
- `crates/server/src/runtime/apps/`: catalog、固定target、admission、保存／回収worker、有限journalと結果。
- `crates/server/src/runtime/http/apps.rs`: GUI／semanticの認証境界と本文予算。
- `crates/sodactl/src/operations/network.rs`: 一送信とHTTP失敗時のunknown分類。
- `web/src/app-client.ts`、`web/src/app-operations.ts`: 現在catalogと受付済み操作の所有。
- `web/src/App.vue`、`web/src/components/AppManager.vue`: 構成、確認、view表示、focusの現在性。

## 検証と限界
親test-resultの12AC対応表、各子の負対照／再review、全恒久23入口の実行head別証跡を参照。現在画面の117件＋実Rust／Node matrix2件はGO。未変更入口の無意味な再実行や子件数の加算はしない。OS実機／正式性能、artifact／task／desktopと上位移行の残機能は別workで継続する。
