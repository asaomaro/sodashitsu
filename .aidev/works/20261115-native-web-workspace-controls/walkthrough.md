# レビューガイド: Webタブ・ペイン操作

## 変更概要 / 目的
現在のRust構造APIへVueから接続し、tab/paneの追加・分割・選択・名称・順序・個別closeを行う。単一selected表示を維持するleafで、同時空間配置/比率/zoomは後続。

## 重要ポイント
- close_tabは必須nullable `expected_pane_ids`を持つ。Webは確認した集合を送り、Rust domain/既存Hubが現在集合を副作用前に照合する。通知未着でも409で止め、WS state_readで確認更新した後も再確定までcloseを再送しない。nullは明示global操作で、旧wireの救済ではない。
- `workspace.ts` と `Client.edit`: current tagged intent、exact outcome/UUID/true marker、単発HTTP、8KiB予算、epoch失効。mutationを再送しない。
- `App.vue`: dialog開始時の対象と確定時の入力をcaptureし、accepted promiseをRootが所有。dialogを閉じてもpendingは完了まで残る。
- user selection revision・全選択要求のtoken・DOM focus revisionを区別する。遅いreply/404で後からの選択を奪わず、削除済み成功対象からは残存paneへ修復する。古いitemsに新IDが無いだけでは拒否しない。
- Rootの後継focusだけでは足りず、`WorkspaceTabs.vue` はkeyed DOM移動でbodyへ落ちた同じ現存nodeのfocusを更新後に復帰する。他要素へ移動済みなら触らない。
- `TerminalPane.vue` の初回paint readinessを維持し、手動tab確定はtabへfocusを残す。dialog/pendingは入力を分離する。失敗後も開いたdialog内へfocusを維持する。

## 処理フロー
```mermaid
sequenceDiagram
  participant U as 利用者
  participant R as Root App
  participant C as Client
  participant S as Rust server
  U->>R: 対象を確認して確定
  R->>C: capture済みintent (pending)
  C->>S: current単発POST
  S-->>C: WS state_changed (HTTPより前後どちらも可)
  C-->>R: current document
  S-->>C: HTTP outcome
  C-->>R: 厳密に検証した結果
  R->>R: revision/focus/対象存在に応じて適用
```

## 主要な変更箇所
`web/src/workspace.ts` / `web/src/client.ts:309`、`web/src/App.vue:37`（選択）/`:71`（確定）、`web/src/components/WorkspaceTabs.vue:9`（DOM focus保持）、`web/src/components/TerminalPane.vue::apply`（初回paint）。実browser19件でDOM/PTY/ブラウザframe/要求を観測。9種類のfix-only負対照とexact復元の証拠はtest-result.md/research。390pxの見た目はresearch/mobile-controls.png。

## リスク / 確認したい点
Linux/Chromium fixtureでの受入。実機3OS/支援技術の組合せ/実OS IME/desktop/正式性能比較は親workの後続。Node版の形式・引継ぎ・互換処理は含まない。人間レビューなし、各task local commit、全親task完了までpush/PRなし。
