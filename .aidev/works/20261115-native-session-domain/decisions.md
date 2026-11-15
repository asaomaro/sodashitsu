# 決定記録

## D1: core保存モデルに限定し通常サービスの状態は各サービスで追加する

- 背景: 旧readerはNode専用の多機能な保存形式・救済を丸ごと再現していた。利用者の最新方針は新規利用のみ。
- 決定: core workspace/tab/pane/layout/group/focusだけをnative型へ置換し、assistant/view等は対応サービスの実装でcurrent型として追加する。
- 理由 / 代替案: 使うサービスがまだない時点で旧保存形式の全fieldを再現し続ける必要がない。製品機能は親計画で継続し、削減しない。
- 影響: full/autonomous、約十数fileで単独leaf。旧nodeとの比較試験を受入基準としない。コンバーターは作らない。

## D2: T3は後続工程で消化する

- 背景: committed外部起動確認と最終独立reviewはcoding後に実行する。
- 決定: T3はcoding時点で未チェック、test/review/deliver工程で実施後に完了する。
- 理由 / 代替案: 未実施の検証を先に完了として扱わない。
- 影響: coding承認はtasks_done=2、T3の証跡はtest-result/reviewへ記録。

## D3: domain exampleもT1で同時更新する

- 背景: tasks独立点検R1で旧API consumerをT2に残すとT1 commitでコンパイル不能となる指摘。
- 決定: session_smoke.rsはT1でnative APIへ直接置換し、T2はsmoke登録・資料同期を担当。
- 理由 / 代替案: 互換shimを置かず、各commitで全consumerのコンパイルを維持する。
- 影響: T1/T2の対象を最小修正、tasks再点検。

## D4: native比率の正確なroundtripとconsumer引数

- 背景: native layoutはf64比率を使用する。比較例の旧fixture引数は新exampleで不要。
- 決定: serde_jsonのfloat_roundtripはnative f64保存の精度のため使用し、JS値への正規化は削除。smokeから旧fixture引数をT1で同時削除する。
- 理由 / 代替案: 標準serdeの精度機能はNode互換処理ではない。旧引数を無視するshimは不要。
- 影響: T1対象のconsumer同期を追加。探索範囲はresearch A2で既知。
