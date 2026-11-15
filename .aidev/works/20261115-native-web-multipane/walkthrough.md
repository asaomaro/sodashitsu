# レビューガイド: 複数ペイン

## 変更概要 / 目的
同じtabの端末を同時に見て、入力先だけをローカルに選べるようにした。native Layoutのright/down/ratio/zoomをVueへ反映する。常駐NodeやpaneごとのWS/ブラウザprocessを追加しない。

## 重要ポイント
- serverは最大64購読と接続全体1transactionのACK待ち、round-robin。初回subscribe replyとdisplayを分離し、64件分のpaint期限を積み重ねない（runtime/ws.rs:295）。
- Clientはvisible集合とactive入力先、pane/runごとのmodelを分離。paint/readの不要待ちはentry cancellationで外し、transaction ownerを先にunsubscribeする（web/src/client.ts:283/308）。
- selected削除直後の一瞬の空viewを送らず、後継選択へ集約する。生存paneのmodel/widgetを不要に作り直さない（web/src/App.vue:79）。
- recursive座標projectionと同じ親のUUID keyed leafで、split collapse/zoomでも生存widgetを維持する。write完了した同pane/runだけACKする（PaneLayout.vue:19 / PaneView.vue:8）。
- 未送信input/resizeだけを捨て、送信済みresizeの失敗はcaptured pane/runで通知する（web/src/resize.ts:29）。新しい入力先へ結果やbytesを付け替えない。

## 処理フロー
```mermaid
sequenceDiagram
 participant App
 participant Client
 participant WS as Rust WS
 participant View as PaneView
 App->>Client: visible panes / active pane
 Client->>WS: subscribe(pane, run)
 WS-->>Client: subscribed
 WS-->>Client: begin / rows / commit (one pane)
 Client->>View: semantic snapshot
 View-->>Client: same component/run painted
 Client->>WS: exact ACK
 WS-->>Client: next ready pane
 App->>Client: tab/zoom changes visible set
 Client->>Client: cancel obsolete waits / discard unsent input
 Client->>WS: unsubscribe transaction owner first
```

## 検証と制約
current182unique（server62/frontend93/browser27）、全target/feature clippy/fmt/build、committed b400c18専用targetの外部17smoke、fresh final R2ゼロ。実9/32/64pane・held tail解除・HTTP取消・入力/IME/clipboard/VT・ratio pointer/keyboard/zoom・390px・close/focus/accepted resizeを確認。各回帰修正はfix-only負対照とsource/assets exact復元を記録した。正式PSS/CPU/latencyや3OS実機を代替しない。親T6の画像/フォーム/display/全設定などは未完了。
