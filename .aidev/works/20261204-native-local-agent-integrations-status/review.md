# 点検記録

## タスク点検ログ

- T1 R1 Terra medium: should1。正しいSessionStartに未解釈matcherがあり他の必須eventが欠落している場合、matcherで解消し得ない確定不足でもunknownにしてしまう。確定不足と未解釈に依存する不足を別集約して、設計どおりneeds_updateを返すよう修正し、該当ケースを既存matcher試験へ追加する。実装中の新機能判定なので一律の変異試験は追加しない。
- T1 R2 Terra medium: findings0。確定不足と未解釈に依存する不足の集約修正だけを再点検。rootはその後に既存matcher試験へNative手順のCodex全4event/Stop固定suffix・Copilot version1の正例を追加。試験追加のみはcross/最終で確認する。

- cross R1 Terra medium: should1。正式fixtureのダミー3CLIに加え、フックが呼ぶ私有PATHの `sodactl` にも起動マーカーを用意する。実際の管理CLIは絶対パスで起動するため、このダミーとは区別できる。fixtureの列挙へ追加した。

- cross R2 Terra medium: findings0。私有PATHのsodactlダミー追加と絶対パスでの実管理CLI呼出しの区別を再点検。
