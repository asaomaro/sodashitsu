# タスク — 担当から固定Bの規約・スキルを読む

- [x] T1: 固定範囲だけを使う既存スキャナと読み取りの入口を作る。
  依存: なし
  AC: AC1, AC2, AC3
  対象: crates/work-inspection/src/{sources,catalogue,read} と既存試験。
  点検: プロジェクト実体、親や別ソースの除外、ファイルの版と実体。
  検証: CodexとClaudeの正規の本体・規約・付属資料、同名の親/ユーザー、配置換えやリンク、通常ログインで取得する親・HOME・隔離したシステム出所を照合する。中間ディレクトリや資料のリンク、差替えと復帰も確認する。
- [x] T2: Bの依頼レコードの保有、専用経路と応答を接続する。
  依存: T1
  AC: AC1, AC2, AC3
  対象: crates/tasks/src/machine_operator、crates/server/src/runtime/tasks/operator、bridgeの専用入口。
  点検: Bの依頼・run・実体、権限、保有上限、一覧の差し替えと現行カタログ取得、旧catalogue_id拒否。
  検証: 同一Bの有効な依頼・回線の一覧/読取り、通常認証から専用経路へのアクセス拒否、別担当・期限・物理ルート差し替え、仮想時計で依頼・カタログ期限を進め、保有カウンタの4列（現行ID・件数・バイト・期限）を観測する。全体件数、全体の論理バイト、一件の上限を別々に観測する。容量不足では旧IDが残り、成功で置き換わる。古い一覧と古い読取りを別ケースで応答直前に止め、新しい一覧を確定して古い応答の抑止を確認する。他の担当プロジェクト操作と共有する二枠が、期限または呼出元の取消しの後も物理I/O回収まで保持されることを検証する。
- [x] T3: Aの既存ペイン・短命SSHとCLIを接続する。
  依存: T2
  AC: AC1, AC2, AC3, AC4
  対象: crates/server/src/runtime/{operator_requests,pane_invocation,machines/proxy}、crates/sodactl/src/project_read.rs。
  点検: 固定A/B、型制限、公開ガード、応答相関。
  検証: 対応するCLIから Bの候補・資料・版を取得し、操作・kind・catalogue_id・item_id・path・操作ごとの相関IDの合わない応答を拒否し、最後の公開前の実ログアウトと部分応答をソケットで観測する。
- [x] T4: 同梱MCPと両SDKの実PTYに接続し、全経路を照合する。
  依存: T3
  AC: AC1, AC2, AC3, AC4
  対象: crates/sodactl/src/work_mcp、scriptsの実OpenSSH治具、docs/operator-requests.md。
  点検: 全体の横断点検。
  検証: Aルートと実cwd、B固定内・親・隣接・HOMEに同名の異なる内容を置く。隔離したシステム用ソースと通常ログインの正例はT1で確認する。実CLIとMCPの結果・元ID、4実PTY、固定外に出ないこと、旧カタログ・通常ペイン・別担当の拒否を確認する。回線の切断後も同じ初期化済みの実PTYから要求し、元IDとデータなしの失効結果を照合する。公開前と部分送信後の競合は個別の実stdioで発生させ、元ID・本文なし・残りのフレームなしを確認する。既存file/git/edit/execの回帰を確認する。
