# レビュー記録

## タスク点検ログ
- T1 R1 should1: Node modified_nanosの-0はcodecで-0.0となりRust側拒否になる。report後、送信前のstrict拒否を追加し回帰試験／負対照で検証する。[conv:-]
- T2 R1 should1: nonce拒否の直後のiframe0だけではMessagePort受信前に通り得る。report後、後続error応答をDOMで観測してからiframe0を再検証する。[conv:-]
