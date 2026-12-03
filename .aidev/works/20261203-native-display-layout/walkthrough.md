# レビューガイド: 表示面の配置と端末の併用

## 変更の目的と範囲

ローカルLinuxの通常paneで、CLI・通常拡張が出すパネルと帯の位置・大きさ・開閉を利用者が変更し、同じ現在runの端末へ戻る。Vueは通常ブラウザーと既存GTK/Wry hostで共有する。独立TUIの文書窓、遠隔への表示配信、他OS、host再起動後の設定保存は対象外。

## 責務と処理

```mermaid
flowchart LR
  A[実CLI / Rust・Node SDK] --> B[型検査 / 現在作者 / 発行順]
  B --> C[管理metadata]
  C --> D[現在runの配置設定と幾何計算]
  D --> E[PaneView / 同じTerminalPane]
  E --> F[DisplayClientのvisibleとrenderer資格]
  F --> G[本文取得 / closed → ready]
```

- `crates/display/src/types.rs:156` と `wire.rs:168`: dock/edgeの現在契約。kind違い・null・未知値を拒否。CLIは本文のファイルを読む前に指定を検査する。
- serverのdisplay broker: 作者・現在runの資格は既存経路を共用。管理metadataは上限64の発行順IDリスト、CLIの名前順一覧とは別責務。
- `web/src/display-layout-preferences.ts:24`: 現行専用version1。面はpane/作者run/kind/name、側はpane/作者run/side。既定はブラウザー全体。256/128行・192KiBと厳密な値検査、保存失敗時はそのページだけに有効な状態を明示する。
- `web/src/display-pane-layout.ts:17`: 実セルとchromeを含む端末予約、四辺・帯・floatと420pxのcompact。作者初期指定・利用者設定・幾何による一時非表示を分ける。D4はrootが一次照合したTSの計算を現在型へ適応した記録。
- D8・D10: 帯の明示選択はpanelの選択と分離する。上下合計は両モードとも1/3以内、wideだけ端末同時予約を引く。compactとfloat fallbackは共通配分を使い、辺ごとの実割当を既存内部scrollへ渡す。初期に希望高が入らない帯は一時非表示を認め、トレイで選べば部分割当で本文へ到達する。
- `web/src/components/PaneView.vue:29`: 面の移動先を選択に渡し、無関係な側の本文・未送信入力を作り直さない（D7）。同側選択はpane内の一時状態。位置・開閉・寸法の保存と区別する。
- 同 `:41`: 操作の現在instance/版/作者run/接続lease/可視性を確認する。操作開始直後からキーと実pasteを遮断し、終了直後の所有キー解放も回収する。Tab/blurは有効な操作の確定、Escape・版交代・失効は取消。
- 同 `:78` とDisplayFrame: 実iframe除去前の焦点所有を受け、現在paneの生存する入口へ戻す。別の場所に移った焦点やmodalを奪わない。
- `web/src/display-client.ts:195`: 通常面からappに移ったときの通常面資格を解除する。本文非表示で旧rendererとreadを失効し、同版再表示でもclosedの後に新readyを登録する。

## 確認の入口と制限

[T4検証](test-result.md)と[evidence](evidence/t4-validation.json)に、型・Rust・unit、実CLI/SDKとブラウザー、GTK、修正前負対照の範囲を区別して記録した。部品fixtureは実Vite構築と実Chromiumを使うがfake transportであり、実サーバー経路の代わりにはしない。正式smokeはコミット済みの外部worktreeから固定した通常配布物を使う。初回crossとT5のfocused crossは指摘0。最終R1の帯2件をT5で修正し、修正後の正式スモークと最終R2（残指摘0）を通過した。
