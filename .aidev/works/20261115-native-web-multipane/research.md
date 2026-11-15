# 調査: 複数端末の表示と入力

変更前5efd4e7の索引付きスナップショット。設計案は最後に分離する。

## 調査の問い
- Q1: 64 paneを現在の通信予算で表示できるか。
- Q2: 入力・描画・mount・解放の所有はどこにあるか。
- Q3: 分割線・タブ・端末間の操作規範は何か。

## 判明した事実
- F1: `crates/server/src/runtime/ws.rs::run` は接続ごと8購読、各購読1in-flight/3秒ACK。subscribeは初回display後にreply。query20/秒、入力240/秒、ACKはrate除外。`changed` は購読順のselect_allで、継続出力の公平性を明示しない。
- F2: 同 `Subscription.last` は `Arc<Observation>`。`panes/render.rs::Observation` のdisplayもArc。displayのknown row集合は送信中だけ。native current64paneの許可を8接続に分割する必要はないが、64件同時in-flightは順次browser描画との相性が悪い。
- F3: `web/src/client.ts::open/receive/select` は1model/1selected/1status、ordered consumerがpaint待ち後ACK。受信128frame/20MiB、pending32、control80ms間隔、paint2.5秒、query5秒。64controlを一斉enqueueするとbusyになる。
- F4: `web/src/protocol.ts::TerminalModel` はpane/run照合、transaction16MiB、snapshot保持と差分参照を所有。`TerminalPane.vue::apply` はmount後write完了を待つ。現在Appはoptional component参照でapplyを呼ぶため、複数化では参照の存在と破棄世代を明示する必要がある。
- F5: `TerminalPane.vue::allowed/fit/onMounted` はenable/paint/modal/activeElementを照合、IME/clipboard/mouse/端末modeを扱う。fitは単一Client.resizeへ通知し、初回paintでautoFocusする。`App.vue::choose` は1選択の購読を切替える。
- F6: domain `Layout` はpaneまたはright/down split（UUID、ratio、first/second）。Tabのzoomed_pane_idはnullable。`crates/domain/src/operations.rs::Edit::{ResizeSplit,ZoomPane}` がcurrent契約（zoomの入力fieldはenabled）。`web/src/workspace.ts` はまだ両variantを定義しておらず、このleafでtyped variantを追加する。ratioは0と1の間、zoomは全client共通の通常保存。focusは別clientから更新されうる。

## UI規範の比較（root一次資料直読）
| 規範 | 開く/確定/取消 | キー・focus | 採用判断 |
|---|---|---|---|
| [APG Window Splitter](https://www.w3.org/WAI/ARIA/apg/patterns/windowsplitter/) | 可変separator、primary pane比率 | 向きに応じ矢印、Home/End、focusable separator/value/name/controls | 比率調整へ採用。ページ自身が機能例未完成・review未完了と明記。0/1を禁止するdomainではcollapse Enterを実装せず専用zoomに分離 |
| [WAI-ARIA 1.2 separator](https://www.w3.org/TR/wai-aria-1.2/#separator) | 範囲の値を持つ分割widget | aria orientation/value/name | focusable splitterの意味を付与。矢印だけで保存せずEnterで確定、Escapeで未確定preview取消 |
| [APG Tabs](https://www.w3.org/WAI/ARIA/apg/patterns/tabs/) | manual activationを含む例 | 矢印はfocus、Space/Enterで選択、Tabで外へ | 既存WorkspaceTabsを維持。paneは同時表示なのでtab roleを流用しない。見出しbuttonとselectorで選び、端末TabはPTYに残す |

## 影響範囲 / 実装アンカー
- A1: server `runtime/ws.rs::{Subscription,changed,run,transmit}`: 購読上限と配信公平性。
- A2: frontend `client.ts::{Hooks,select,receive,input,resize,clear}`: visible購読群とactive入力先の分離。
- A3: `protocol.ts::TerminalModel` と `terminal.ts::NativeDisplay`: semantic modelと再描画。共有budgetの新規管理箇所は現状なし。
- A4: `App.vue` のclient hooks/choose/watch/terminal template、`TerminalPane.vue` のmount/input/fit: 個別refとfocus intent。
- A5: 新規recursive layout component（既存なし）、`style.css`、`web/tests/{client.test.ts,browser.spec.ts}`、server live integration tests。

## 実現性 / リスク
single WSで可能。単に8を64へ上げるだけではACK待ち積み重ね・受信量・公平性・mount前ACK・resize集中・遅いfocus奪取を解決しない。perPane upper boundのほかaggregate cache予算が必要。functional32/64確認はformal軽量比較を代替しない。

## 実装時の注意
原repo/固定参照/実state不変更。external worktreeのtarget共有禁止。TerminalPaneをdiscardしたcallbackでACKしない。close_tab expected_pane_idsの再確認とnative dialog queued-close修正を維持する。testsのgeneric input/output locatorはactive paneへscopeする。

## designへの申し送り
接続全体1transaction in-flightとround-robin、64subscriptions、1browser model/paneとaggregate budget、visible集合を先にmountして順次subscribeする。hidden購読をunsubscribeしPTYは保持。DOM resizeは全体2並列/各pane最新coalesce。focus intentはstatus/paint後のユーザー移動を照合する。0/1 collapseではなくzoomを使う。未確定のユーザー方針なし。
