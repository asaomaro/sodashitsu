# 独立点検 · Webプレビューの表示先とヘルパー

## Requirements

R1 should 4。ブラウザーPCにおけるCLIの起動、別の有効な操舵室ログインの扱い、実ChromiumのOriginとB内部の違い、登録確定後かつ物理応答前にSSHを切ったときの元scopeと新scopeへの照会を明記した。

Requirements R2 の残指摘は0件。

## Design

R1 must 1・should 3。Bでは同じOSユーザーの専用通信と別realmの隔離を信頼境界として明記した。CLI出力と終了コードを初回前後で分け、33件目の表示先と使用中の枠の異なる拒否、Chromiumの更新で接続状態を確認する手順を記載した。

Design R2 should 1。Bを選んだ別ログインのrealmと共通物理SSHを仕様とAC3に明記した。

Design の修正箇所の再点検は残指摘0件。

## Architecture

R1 should 3。他の資格の回収を二者の確定ガードより前へ明記した。Bのキュー投入と物理送出の認証境界、失効後のCloseでも保留成功を送らない条件、物理切断後に観測する新旧scopeとIDを記載した。

Architecture R2 の残指摘は0件。

## Tasks

R1 should 4。T1の内部型はBの認証middlewareで観察し、運用の往復は結線後に置いた。T3に確定済みの独立観測と旧割当の失効、T4にCLIの出力と終了コード、T5に配布コマンド・画面の判定・Originの照合を追記した。

Tasks R2 should 1。Bの別WSで割当確定を観測する同期点を、物理書き手を止める同期点より前に置いた。

Tasks の修正箇所の再点検は残指摘0件。

## タスク点検

T1 R1 should 1。構文が正しいOriginでもAの許可リスト外ならB向け内部ヘッダーが付かない検証を追加した。B入口の隔離試験は、起動したfixtureにすでに固定されたbridge instanceの下で実Unix peerを検証するよう修正した。

T1 R2の残指摘は0件。Bの入口の試験は通常クライアントが追加する汎用ヘッダーを含めず、実リレーと同じ固定upgradeヘッダーを隔離HTTPへ送った。型と権限確認の3試験、既存プレビューと期限の回帰試験が成功した。
