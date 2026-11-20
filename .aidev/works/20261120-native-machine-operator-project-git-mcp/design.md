# 設計 — 担当MCPの固定Git情報

## 操作と出力（AC1・AC3）

remote_work のルートは現在の単一オブジェクト。operation に git、action に history、diff、show を加え、status はexecでもgitでも操作別に解釈する。git/status と git/history は追加引数なし。git/diff は staged 真偽値（省略と偽はいずれも未ステージ）とオプションの相対ファイル path。git/show は完全な commit_id とオプションの相対ファイル path。各操作でその組にないキーは拒否する。任意キーは省略できる。path があるなら空でない FilePath とし、引用符や先頭ハイフンも値として型で照合する。CLIのオプション構文としても解釈しない。git/show の commit_id は既存の GitObjectId による完全なSHA-1またはSHA-256。構文が正しくても、リポジトリの固定範囲内の現在の履歴にないIDは、未知と固定外のいずれも commit_not_found。Bの応答は同じ操作の照合型を使って検証し、CLIの一件JSONをMCPのテキスト結果へそのまま包む。CLIの成功データは isError が偽。commit_not_found、空patchを持つdiff、not_repositoryを、既存の結果型のまま返す。

ローカルのUnix socketと応答相関、8秒の交換期限は sodactl project_read の prepare/exchange と共有する。path などの任意項目は省略できる。指定時の null、型違い、ルート外と当該操作にない項目は invalid_arguments にする。送信したGit要求の拒否・通信エラーは既存CLIと同じ操作別の ProjectGitStatusError、ProjectGitHistoryError、ProjectGitDiffError、ProjectGitCommitDiffError と診断を、MCPの isError が真の応答で、元IDとテキストJSON {error:{name,message}} を返す。Git結果の既存一行上限3 MiBに対して、内側JSONを引用する時の最大増分を含め、MCP出力は 2 × 3 MiB + 64 KiB とする。入力上限、逐次処理・子プロセスの個数、ファイルやexecの既存入力は維持する。

## 応答を公開する時の認可（AC2）

いずれのGit結果とB由来の拒否も、ファイル観測と同じ Aの保持ログイン、物理B回線、担当PTY run の保持条件で、実ソケットの書き込みごとに確認する。一件の解析済みGit要求がBから戻った後、0バイトで失効した場合は期限内にローカルの stale_pane を返す。部分送信後は追加応答なしで閉じ、通信期限・別のI/Oエラーを認可失効として報告しない。部分応答を受け取ったstdio MCPは既存の応答パーサーで拒否し、元IDと操作別のエラーを返す。通常ペインは初期のペイン認可で拒否する。局所のGitコマンドやファイル読み取りを代替として呼ばない。

## 受け入れ（AC4）

同じ相対ファイルをAのprojectとMCP子のcwd、Bの固定先、Bのその外に作る。Aは異なるGitと履歴、Bは固定先と外側に異なる変更を持ち、一つのコミットが内外のファイルを変更する。通常の実Git結果と固定BのCLIを基準に、両SDKの実PTYでMCPの4操作と対象外の照会を確認する。切断後に同じPTYで四操作の拒否を確認する。別々の認可済みfixtureで、まず通常のBの結果またはB由来の拒否を得る。Aの事前認可が通った後、書き込みガードの直前で停止する同じクエリを用意し、ログアウト後に再開する。ペインからBのバイトが出ず、実stdioの要求IDに失効だけが返ることを確認する。別fixtureでは先頭1バイトを書いた後で停止してログアウトし、残りや別の行を送らずにEOFとし、実stdioは元IDと一般の不完全な応答エラーを返す。引用符、バックスラッシュ、改行を含む上限近くの有効なGit差分を既存のペイン型でエンコード・デコードしてから、一件のMCP応答に包む。上限とパッチ、結果の型を保つことを確認する。ファイル観測、コマンド開始・照会・停止、副作用一回、通知で処理を始めないことも再検証し、記録は隔離した配布ビルドから得る。

## 依拠する既存の事実

- AのCLI側ですでにGit状態・履歴・差分と対象を照合する。Git上限は現行のプロトコル定数を使う。 [CLI](../../../crates/sodactl/src/project_read.rs) [Gitの上限](../../../crates/protocol/src/git_history.rs)
- 保持ログイン・回線・PTY runの確認はファイルと実行結果の書き込みに使われる。既存のファイル競合試験はAの途中失効と部分応答を再現できる。 [公開処理](../../../crates/server/src/runtime/pane_invocation/project_read.rs) [既存の競合試験](../../../crates/server/src/runtime/machines/scope/tests/machine_launch/operator_file_publication.rs)
- 両エンジンが認識するツール入力は一つのobjectにする。 [実エンジンの検証](../20261120-native-machine-operator-engine-mcp/test-result.md)
