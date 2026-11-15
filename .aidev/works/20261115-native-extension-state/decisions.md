# 決定記録

## D1: 無効化状態を独立leafで切り替える
- 背景: config/承認/起動すべてを同時に変更すると多数fileへ広がるが、state keyは独立の境界。
- 決定: stateとその全consumer/Storeを直接native化し、残るconfig/approval/launchは次へ分ける。
- 理由 / 代替案: 互換bridgeを作らず、小さい差分で所有とfail-closedを検証。
- 影響: parentT2未完了。raw_json全体の削除を宣言しない。

## D2: corrupt/未知schemaを変更操作で自動修復しない
- 背景: 旧処理では不正/未知版記録から空状態を再生成していた。
- 決定: missingだけ空で初期化し、既存の不正記録は固定errorで上書き拒否。独立converterや自動旧版救済を本体に足さない。
- 理由 / 代替案: 単一current shapeを明確にし、無効化の意図を復元不能にしない。
- 影響: schema問題は利用者によるcurrent記録の修正等が必要。新たなreset/converterはこのworkでは作らない。

## D3: T3を後続工程で消化
- 決定: coding承認tasks_done=2、外部smoke/fresh final/local deliverはtest/review/deliverで実施。

## D4: cross指摘によりJSON core概要も同期
- 背景: T2対象のcurrent資料に加え、docs/native-json.mdの残存consumer記述が旧stateを含んでいた。
- 決定: source scopeは増やさず資料の残存consumerと旧fixture一覧だけを正確化。
- 影響: core紹介の文書1fileをT2へ追加、cross再点検する。
