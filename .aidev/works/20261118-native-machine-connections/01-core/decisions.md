# 決定記録

## D1: 親scopeを4taskで実装する
- 背景: 親T1は新規pure crateのschema/protocol/finite stateを担当し、OS/auth/SSHの実装とは分離されている。
- 決定: profile/catalog/入力→wire/control→flow/record→恒久検証の順でrootが実装する。public fieldsによる不正値注入を避け、既存bounded standard JSONを使う。
- 理由・代替案: serdeの通常Value readerだけではduplicate fieldを失い、hostのactual認証やIOをcoreで捏造するとproducer契約が壊れる。再分割やscope変更はしない。
- 影響: 重要T1–T3を各taskcheck/local commit、T4はcross。親統合/actual SSHは未受入のまま後続へ渡す。

## D2: T1のstrict現在入力と検証
- 背景: machine catalog/操作要求の入口を先に固定する必要がある。
- 決定: private validated型とbounded duplicate拒否JSON、target/remote absolute directoryを分離した。reserved local名はASCII case-insensitiveに拒否。kindはadd/replace/rename/enable/disable/remove/reconnectだけ。
- 理由・代替案: free args/program/old session fieldやaliasを受けず、directoryをremote shellへ渡すAPIを設けない。workspace dependency宣言は実consumer導入時まで保留しunused warningを残さない。
- 影響: normal9 tests、guard6件のactual compile/named failure/完全復元を記録。最初のtest fixtureで大文字UUID検査対象が数字のみで同一文字列となる誤りを修正した（製品不具合ではない）。Root一次読解追加探索0。
