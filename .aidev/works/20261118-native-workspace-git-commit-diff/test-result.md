# 検証記録 — コミット差分

## T1 入出力

共通プロトコル40件とワークスペースファイル35件が通過した。完全SHA-1とSHA-256、重複/余分欄、明示nullと単一相対パス、厳密なGit分類行、LF/Tabと他の制御文字、rawとJSONの別上限、空差分を照合した。

## T2 実Gitの型とパッチ

Git関連20件が通過した。実Gitで実root、通常、空、第一親、SHA-256、短縮の扱い、blob・tree・tag、部分PJと単一ファイル、外の変更、Git管理のリンクと外部diff処理の不使用、gitlink、バイナリと削除、index/HEAD不変を確認した。照会対象は封印した有限の標準入力で渡し、物理Gitを固定して再照合した。デバッグの増分コンパイル時にrustc内部エラーが出たため、増分を無効にした実行で通過を確認した。

## T3 共通実行枠

Git関連のRust21件が通過した。型照会、パッチ、履歴に対応する実プロセスを動かし、履歴・差分の混在中に3件目をどちらの種類でも拒否した。型照会の実リーダーが回収された後にパッチのリーダーを起動し、取得前に決めた期限で終了した。履歴側も切断で回収され、既存の実PTY応答・認証・PJ世代の試験を通過した。

## T4 実HTTP

Git関連のRust23件が通過した。通常のCookieと実Gitで全体と部分PJ、単一ファイル、誤型、存在しないコミットとディレクトリを確認した。16KiB上限、余分・重複欄、匿名・失効、実ブリッジの内部Callerの拒否、および既存の履歴・ファイル操作を照合した。

## T5 実起動と負対照

デバッグ用の実sodaから、通常ログイン、PJ切替、第一親の差分、空とルート、個別のファイル、作業ツリーの未コミット内容が入らないことを観測した。取得前後で作業ツリーとGitの内容が一致し、Gitが停止までに回収された。実ブリッジは差分に404を返した。負対照では、オブジェクトのないgitlinkを見逃すと空の差分になり、全体要求で部分PJの相対設定とpathspecを両方外すと外側の内容が現れて失敗した。検証用worktreeは復元済み。[gitlink](negative-gitlink.log) [範囲](negative-scope.log) [実行情報](negative-diff.json)

## 隔離した配布用バイナリ

コミット `2a29b8f` の外部worktree、専用HOME、専用ビルド先で `aidev smoke 20261118-native-workspace-git-commit-diff` が終了コード0だった。Rust796件と実起動2本を確認した。実サーバーとGitでは履歴・コミット差分を確認し、別プロセスのstdio CLIとUnix接続では通常ログイン専用の差分APIが404だった。恒久の41件の起動設定を元のバイト列に戻し、外部worktreeの追跡ファイルに変更なし。[生出力](external-git-commit-diff.log) [検証情報](external-git-commit-diff.json)

## T6 記録された第一親とgitlink

通常の浅いclone、grafts、ignoreSubmodulesを実Gitで作る回帰を3件追加した。修正前は新規追加を返す、異なる比較元を使う、全体パッチが空になるという3件の失敗を観測した。修正後はGit関連のRust26件が通過した。浅いcloneでは存在するパス、存在しないパス、全体のすべてで定形エラーになり、通常のリポジトリでは実第一親と記録されたgitlinkを返した。[修正前ログ](r1-negative-committed-ancestry.log) [検証情報](r1-negative-committed-ancestry.json)

## 隔離した配布用バイナリ R2

修正した `3571a77` の外部worktreeと専用HOME・ビルド先でRust799件と実起動2本が成功し、起動コマンドは終了コード0だった。T6の3件は配布用のRust試験に含めた。通常のGit履歴と差分の実HTTP、実ブリッジの拒否、ownerの停止とGitの回収を再確認した。追跡ファイルに変更はなく、恒久設定41本を復元した。[生出力](external-git-commit-diff-r2.log) [検証情報](external-git-commit-diff-r2.json)
