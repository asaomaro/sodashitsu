# 判断記録

## D1: 認証状態だけを先行する独立work
親T1のdomain/auth両方をまとめると数十fileになるため、このworkは認証状態のnative化に限定し、domain readerは次workで削除する。利用者指示済みで確認不要。本体へconverterや互換shimを入れない。

## D2: コンバーターも現時点では追加しない

- 背景: 利用者が互換性処理も不要で、必要時に別途コンバートプログラムを流せば済むと明示した。
- 決定: 本体・現行テストから旧形式対応を撤去する。コンバーターは必要となるまで作らない。
- 理由 / 代替案: 新規利用開始だけが対象であり、旧形式の判別・自動救済・旧API shimを残す必要がない。
- 影響: 認証だけでなく親workのdomain/protocol/extension/terminal整理にも適用。過去コミットと検証記録は履歴として保持する。

## D3: T3はtest/review/deliver工程で完了させる

- 背景: T3は成果物の外部起動確認と独立最終レビューであり、coding完了後の工程に属する。
- 決定: T1/T2の完了とcross後にcodingを承認し、T3はtest/reviewを通した時点でチェックする。
- 理由 / 代替案: 未実施の外部smokeや最終レビューをcoding時点で完了扱いにしない。
- 影響: coding承認のtasks_doneは2。現行smokeはnative authだけに再構成し、旧比較smokeの成功を代用しない。
