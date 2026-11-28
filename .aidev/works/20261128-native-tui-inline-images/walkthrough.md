# 独立 TUI の端末内画像：レビュー案内

文字と画像を同じ投影で確定し、外側 TTY への描画が完了してから ACK する変更です。まず [設計](design.md) と [構造設計](architecture.md)、判断 D12・D13 を含む [判断記録](decisions.md) を参照してください。

1. **受信と寿命** — [Projection](../../../crates/tui/src/projection.rs#L449) は `Target` に固定され、確定した snapshot が画像を所有します。[予算と資産](../../../crates/tui/src/graphics.rs#L26) は圧縮 8 MiB・メタデータ 16 MiB を共有し、元 PNG と正規化 PNG の両方を課金します。[組み立てと再利用](../../../crates/tui/src/graphics.rs#L235) は同じ投影の旧 snapshot で ID・元バイト・寸法が一致する資産だけを共有し、最後の参照で解放します。欠落した画像を旧 snapshot から持ち越さないことと、[可視範囲からの描画計画](../../../crates/tui/src/graphics.rs#L480) を確認してください。
2. **能力と購読** — [端末の候補選択](../../../crates/tui/src/tty.rs#L783) と [viewer の接続設定](../../../crates/tui/src/view.rs#L208) を追います。既定では Kitty を候補にし、Xterm Sixel は明示指定時のみです。画像フラグは能力確認後に決まり、[単一](../../../crates/tui/src/connection.rs#L387)・[タブ](../../../crates/tui/src/connection/tab.rs#L931) の購読に伝わります。
3. **TTY と ACK** — [begin / finish / abort](../../../crates/tui/src/tty.rs#L186) は書き込み途中も消去対象を保持し、失敗時の回収と [復元](../../../crates/tui/src/tty.rs#L714) につなげます。[writer lock](../../../crates/tui/src/tty.rs#L678) が描画とサイズ照会の出力を直列化します。[単一 viewer](../../../crates/tui/src/view.rs#L773) と [タブ viewer](../../../crates/tui/src/view/tab.rs#L1959) で全出力後に ACK する順序を確認してください。resize の [世代付き非同期照会](../../../crates/tui/src/tty.rs#L541) と応答後の再描画は内側の次の出力を待たず、[ACK 待機中の resize](../../../crates/tui/src/view.rs#L1126) でも同じ送信を一度だけ待ちます。

[検証記録](test-result.md) には固定 v5 の実端末 16 ケース、TUI 153 件、変更していない関連試験 11 件・3 件と既存 7 スクリプトの結果があります。画像欠落と早すぎる ACK の意図した負対照 2 件も記録されています。追加の実 Xterm キー検証は `xdotool` 不足で未実施です。Xterm 390 の明示 Sixel は長い反復描画で端末の共有保持枠から呼び出し元の画像が追い出され得ます（D12）。正式な RAM 比較は行っていません。全体点検（cross）と別コンテキストの独立最終レビューは指摘0件。コミット3548449dの別 worktree で、同じ固定バイナリの TTY画像・ACK起動ケースによる aidev smoke も成功しました。人間のPRレビューは未実施です。
