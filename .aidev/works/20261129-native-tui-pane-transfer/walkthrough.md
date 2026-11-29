# レビューガイド：通常TUIで端末を別のタブへ移す

## 変更概要 / 目的

Linuxの通常TUIの `Ctrl+B M` から、同じUUID・run・PIDの端末を既存または新しいタブへ移す。空の元タブ／ワークスペースを保存時に整理し、移動先の実描画・ACK・最終照合が終わってから入力を戻す。利用者の一連の操作をT1サーバー、T2 TUI、T3実TTYの3タスクで扱う。[要件](requirements.md)・[仕様](design.md)

## 重要ポイント

- 内部構築専用のEditは公開JSONからデシリアライズできない。移動先を先に作り、元の空の親を整理した後にUUIDで検索し直す。`Change.added/removed` は空で、PTYを作り直さない。元と先の全関連slotと保存focusを照合する。D12の保守的なworkspace全体digestは未表示runの変化も拒否する。
- 直列Hubが一件の保存を所有する。保存効果が `Replaced` の場合だけ、Source公開直前の同期callbackで旧通知・返信権限と所属依存状態を切り替える。未置換では元の権限を保持し、置換後の後片付け失敗でも切替後に既存fault規則を使う。D11の判断により、既存の保存入口へcallbackを足して共有する。
- 完了証拠の有効性と旧noticeの返信権限は別に扱う。既存run/reportを保ち、消費済み通知を復活させない。遅い旧scopeのgraph観測は現在のTarget検査で捨て、新しい観測をNoneで消さない。
- TUIは元のgrantでBegin/Prepare/Applyを一度だけ送り、候補grantで2回Verifyする。期待値のownerは発行元のまま保持する。操作別の具体的なExpectedを単一の `layout_pending` と共有復帰処理へ渡し、停止選択のinputはnullに保つ。結果不明では予定Afterだけを照合する。
- 小画面の取消はサイズ検査より先に処理し、必要なIDを描けない場合は確定を止める。最終描画後の新しいFrameWitnessまでpendingを解除しない。D15/D16のタスク点検上限後の小差分もcrossへ渡し、指摘0で通過した。

## 処理フロー

```mermaid
flowchart TD
    A[元画面と全関連runを観測] --> B[候補と予定結果を確認]
    B --> C[Applyを一度送信]
    C --> D[保存が置換済みなら所属切替と公開]
    D --> E[予定Afterを候補接続でVerify]
    E --> F[実描画とACK]
    F --> G[最終Verifyと新しい描画証明]
    G --> H[入力再開 または 停止ペインの明示選択待ち]
```

## 主要な変更箇所

- `crates/domain/src/operations.rs:666` — 移動の木編集と親の整理。
- `crates/server/src/runtime/panes/pane_transfer.rs:146` — private操作の観測・計画・適用・照合。
- `crates/server/src/runtime/panes/hub.rs:909,1334` — 所属切替と保存後・公開前の境界。
- `crates/server/src/runtime/panes/notifications.rs:446` — notice／replyの失効と有効な証拠の投影。
- `crates/server/src/runtime/panes/graph_delivery.rs:367` — 遅い旧Targetの観測拒否。
- `crates/tui/src/view/tab/pane_transfer.rs:296`、`crates/tui/src/connection/pane_transfer.rs:123` — 物理入力、候補・確認と単一送信の通信。
- `crates/tui/src/view/tab/layout_restore.rs:41,179` — 既存配置と共有する候補復帰、実描画・最終証明。
- `scripts/smoke_terminal_pane_transfer.py` — 固定製品を使った実TTYの20シナリオ。

## 確認した範囲と制限

固定バイナリによるRust関連316件、実TTY20シナリオ、既存経路8件と、5種類の実ビルド負対照を実施。途中の失敗と修正前の出力は[test-result](test-result.md)に保持する。正式smokeと最後の独立レビューの結果は同ファイルと[review](review.md)へ記録する。受入対象はLinuxのローカル通常TUIで、固定tab／paneと実SSHでは拒否と既存入力の継続だけを扱う。移行／互換コードは追加していない。
