# 調査 — 操作元から接続先のディレクトリを一覧する

- 使用するCLIの導線は、参照リポジトリの `docs/remote-work.md` の `sodactl work file list`。プロトコルの参照 `packages/protocol/src/workAgent.ts` はファイルの一覧とルートを示す空の相対位置を扱う。
- 現在のRustの一覧は、ファイルの種類、名前の並び、上限、部分結果を返す。1ディレクトリで2000項目、名前合計128 KiB。制御文字・予約名・ symlink・複数リンクの通常ファイルなどを除く。 [一覧](../../../crates/workspace-files/src/fs.rs) [結果の型](../../../crates/workspace-files/src/replies.rs) [上限](../../../crates/workspace-files/src/limits.rs)
- 現在の通常用一覧・検索は `ProjectSpec` のstatを基にルートを開き直す。接続先の依頼に保存した過去の物理PJとの照合には、現在の `read_scoped_bounded` にある安定ハンドルと同じルートFDを使う必要がある。既存一覧の列挙に渡して、ファイルの消失とルートを見失った状態を区別できる。 [同一FDの既存読み取り](../../../crates/workspace-files/src/fs.rs) [固定ディレクトリの型](../../../crates/persist/src/file.rs)
- 既存の保護境界は、Aの予約済みrunと発行済みcapability、起動の確定、Bの元のActor・引受・アプリ・物理PJ。操作受付から最大8秒、Bで最大2秒、同時二件と回収まで枠を保持する。同じ資格を一覧で共有できる。 [受け入れ済みの本文読み取り](../20261119-native-machine-operator-project-read/design.md) [Aの受付と枠](../../../crates/server/src/runtime/operator_requests/project_read.rs) [Bの処理](../../../crates/server/src/runtime/tasks/operator/machine/project_read.rs)
- 名前は制御文字とバックスラッシュを含まない。引用符のエスケープで名前の総量が最大256 KiBになる。項目とJSON構造の固定部分、最長の相対位置、内部の識別子を加えても416 KiBの既存枠に収まる。実際の結果コーデックに限界の試験を加える。
- 内容検索はファイル訪問ごとに通常のルートを開き直すため、FDの保持と移動時の扱いを別の作業で確認する。既存のローカルファイル一覧を扱う通常HTTPの権限は今回と独立している。 [検索の列挙](../../../crates/workspace-files/src/fs/search.rs) [通常HTTP](../../../crates/server/src/runtime/http/files.rs)
