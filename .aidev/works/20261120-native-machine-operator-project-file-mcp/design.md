# 設計 — 担当ペインのMCPから固定プロジェクトのファイルを読む

- 既存の `remote_work` に `operation: "file"` と `action: "read" | "list" | "search"` を追加する。readは相対ファイルの `path` が必須。listの `path` は相対ディレクトリで、省略時はルート。searchはリテラルの `query` が必須で、`path` の既定はルート、`mode` は `name` または `text` で既定は `text`、`case_sensitive` は真偽値で既定は偽。受け付ける値はCLIと共通のファイル型とFilterで検証し、対象や資格の上書きは引数で拒否する。
- `sodactl project_read` が、Unix peerの検証、固定のペインからのRequest、短い期限、応答相関をCLIとMCPで共有する。CLIで照合済みのJSON結果を、MCPのテキスト結果一件へ入れる。成功応答は `isError: false` とし、CLIと同じ本文 `{path,text}`、一覧 `{path,entries,limited,skipped}`、検索 `{matches,limited,skipped}` の一件をテキスト結果に入れる。未知のメソッドや不正な呼び出し封筒は既存と同じJSON-RPCエラー。ファイル引数の不正は `isError: true` と `{error:"invalid_arguments"}`、ペインに送った要求の拒否と通信エラーは `isError: true` と `{error:{name,message}}` を返す。nameは `ProjectReadError`、messageは既存CLIの診断を使う。追加の読み取り・保存・A上のローカルファイル検索は行わない。
- 既存の検索応答上限は1,200 KiB。MCPテキストへネストするJSONで引用符とバックスラッシュが増えるため、出力予算は3 MiBに見直し、1,200 KiB付近の有効な検索応答を一回のフレームで包む試験を追加する。入力は一行128 KiB、逐次処理のまま。
- 実OpenSSHでは、同じ相対パスと異なる内容のA/Bを用意する。両SDKの担当からBの指示、一覧、検索結果を比較する。通常PTY、親ディレクトリを指定する入力、SSH切断後の初期化できる旧PTYの拒否も確認する。

## 公開時の認可

Aのペインからのファイル本文・一覧・検索について、解析済み要求に対するB由来のデータ、または拒否理由を出力する各書き込みに、実行結果と同じ保持ログイン・固定回線・runの確認を適用する。通信期限の前に、Bの結果または拒否のバイトを一つも書いていない状態で認可を失った場合は、B由来の情報を含まないローカルの `stale_pane` を返す。通信期限切れやI/Oの失敗を、認可失効として報告しない。一部を書き込んでいた場合はその接続を閉じ、追加の行を送らない。完結しない行はクライアントで拒否する。

## 受け入れ

- AC1 同一の入力でMCPとCLIの結果型・UTF-8本文を比較する。MCPのリクエストIDと結果が対応し、検索の上限と部分結果の印を包めることを確認する。
- AC2 不正な相対位置、対象・claimが混じった入力、通常ペイン、保持ログインや物理回線が失効したペインを拒否する。Bの正常応答と、通常のスコープで得られるB由来の拒否を別々に用意する。Aで事前確認が終わってから最初の書き込みをテストで停止し、ログアウト後に再開する。CLIのペイン応答は内容を含まない `stale_pane`、MCPは同じリクエストIDの拒否になることを確認する。
- AC3 両SDKで実PTYを動かし、Aの同名ファイルやBの隣接ディレクトリが結果に入らず、固定Bの本文・一覧・検索を得る。旧PTYの再初期化と応答ID付きの拒否、既存のMCPの開始・照会・停止と、`sodactl work file read/list/search` の動作を再検証する。

## 依拠する既存の事実

- Aは本文読み取り、一覧、検索を共通のペイン経路で扱い、各応答を元の問い合わせと照合する。 [ペイン通信](../../../crates/sodactl/src/project_read.rs)
- stdio MCPはJSON-RPC一件ごとに出力し、既存の担当ペインへ認可済みの要求を送る。 [既存のMCP設計](../20261120-native-machine-operator-project-exec-mcp/design.md)
