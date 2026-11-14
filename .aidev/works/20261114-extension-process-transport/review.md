# レビュー: process transport

## タスク点検ログ

- T1: 別context、指摘0件。
- [should][conv:-] T2: fault channelの正常閉鎖をOutputIoへ変換していた。閉鎖後はfault分岐を無効化し、leaderの自然終了を待つよう修正。negative-stdio-close.txtに修正前の失敗を保存。
- IO reader joinの二重poll不具合を主担当が修正し、negative-control.txtで修正前の失敗/復元後passを確認した。
- 受信receiverがidle時に閉じられた場合の検出を主担当が修正。negative-receiver-close.txtで旧コードtimeoutを確認後、read待ちにもtx.closedを追加した。
- [should][conv:-] cross: 保持packetでbudgetを使い切った後のreceiver閉鎖がpermit待ちに届かない。両readerのpermit待ちにもtx.closedを追加し、negative-held-packets.txtで修正前timeoutを確認した。
- [should][conv:-] cross: docs/compat.mdの「codecのみ」とprocess機能の説明を、既定featureとopt-in transportへ区別して整合させた。
- [should][conv:-] cross再点検: docs/compat.mdの旧「process制御は次のhost実装」を削り、transport実装済み範囲とcontroller後続範囲へ揃えた。機能修正ではない。最終reviewで再確認する。

## 全体レビュー

ラウンド1: 実装担当とは別contextで差分全体を要件/価値/正確性/規約/保守性の5観点から点検。
CHECK: ok / FINDINGS: 0（must0 / should0 / nit0）。
主担当も原典と全6ACの入力/実証範囲を確認した。上位controller/他OS/性能目標の達成とは読み替えない。

## 判定

本workの限定範囲で通過。人間の最終レビューは未実施。remoteなしのためfeature branchへcommitして着地する。
