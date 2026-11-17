# レビュー記録

## タスク点検ログ
- T1 R1 should1: Node modified_nanosの-0はcodecで-0.0となりRust側拒否になる。report後、送信前のstrict拒否を追加し回帰試験／負対照で検証する。[conv:-]
- T2 R1 should1: nonce拒否の直後のiframe0だけではMessagePort受信前に通り得る。report後、後続error応答をDOMで観測してからiframe0を再検証する。[conv:-]

## cross
CHECK: ok
FINDINGS: 0
SDK→作者例→stdio→actual Source/Authority→HTTP→served Vueと同梱fixture／恒久入口を横断する独立点検を通過。

正式test R1は118中2失敗をraw記録後に差戻し。T4として既存fixtureの実current connectionとresponse bodyの観測寿命を補正した。変更前独立targetにも401を確認。プロダクト認可変更なし。T4はテストのみのためcross R2／fresh finalで確認する。

## cross R2
CHECK: ok
FINDINGS: 0
T4の実最新connectionとHTTP本文awaitの補正がcurrent grant／UI lifetimeを壊さないことを独立再点検。
