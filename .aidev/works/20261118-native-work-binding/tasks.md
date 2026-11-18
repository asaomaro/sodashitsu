# 作業計画 — 固定先を保存し再確認する

通常ログインと実runに基づく照合を先に確立し、状態保存、HTTP、配布用の起動確認へ順に結線する。各タスクはローカルへ個別にコミットする。

- [x] T1: 有界なリクエストと応答の型、UUIDと状態の検証を定義する。
  対象: `crates/protocol/src/{lib,work_binding}.rs`。
  依存: なし
  AC: AC1, AC2, AC3, AC4
  点検: 厳密なJSON、UUID、そのactionに固有の必須項目、返答の状態と公開範囲。
  検証: setの明示nullと完全UUID、clearのCAS、無効・余分・重複・大き過ぎる入力、状態ごとの返答と1KiB上限、既存のJSON有効・無効ビルド。
- [x] T2: 現在のPTY・親会話・利用者の証明をHubで取得し、停止や会話変更で失効させる。
  対象: `crates/protocol/src/agent_report.rs`、`crates/server/src/runtime/panes/{hub,mod,owner,stop_jobs,work_binding,tests/agent_reports,tests/work_binding_scope}.rs`、`runtime/{http/agents,bridge/service_tests}.rs`。
  依存: T1
  AC: AC1, AC2, AC3, AC4
  点検: 別runtime・bridge拒否、同一runの生存と親世代が異なる条件で失効、並行する終了・認証失効と有界待機。
  検証: 実PTYと通常認証から生成、現在run・親未報告/終了、同じ親再開・子報告で世代維持、終了からの再開・別親・停止・自然終了・新runで旧証明を拒否し、全PTYの定期走査がないこと。
- [x] T3: 状態文書、物理PJ検査、所有するbounded IO、CAS付き保存と解除を実装する。
  対象: 新規 `crates/server/src/runtime/work_binding/{mod,document,storage,transaction,tests}.rs`、`runtime/{mod,transport,agents/binding}.rs`、`runtime/panes/{source,work_binding,tests/agent_reports}.rs`、`crates/workspace-files/src/fs.rs::project`。
  依存: T1、T2
  AC: AC2, AC3, AC4
  点検: 私用状態ファイル、64件と1MiB、現在の認証・run・PJ、採用と確定境界、切断と期限・保存の実効果、shutdown。
  検証: 読取時に保管領域を作らない。無効文書と競合、物理差し替え、構造消失・同じPJ、失効した資格、期限、同時CAS、確定失敗・不明の保存を観測する。記録の更新と解除・上限、実処理の回収まで枠を保持し、他PTYの応答が継続することを確認する。
- [x] T4: 通常ログイン向けHTTPを接続する。
  対象: `crates/server/src/runtime/http/{work,work/binding_tests}.rs`、必要な同 `runtime/{bridge/service_tests,panes/tests/agent_reports}.rs`。
  依存: T1、T2、T3
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 通常認証・実ブリッジ、HTTP入出力とエラー、同じ起動中の過去の許可や情報の漏れ。
  検証: 正常なCookie・実PTYと公式形式・実保存、二つのworkspace、bind/read/clear。未報告と終了、別runと別会話、物理実体差替え、認証失効、不正本文、実ブリッジ、競合を確認する。親報告、既存work照会、PTYを回帰確認する。
- [x] T5: 利用手順と外部worktreeの恒久起動確認を追加する。
  対象: `docs/work-binding.md`、`scripts/{smoke,smoke_pane_invocation.py,smoke_machine_bridge.py}`、`.aidev/config.yml`、受け入れの記録。
  依存: T1、T2、T3、T4
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 配布用バイナリ・正式smokeの入力と観測、全体横断点検と独立最終レビュー。
  検証: 状態ディレクトリを保持した正常再起動で旧run拒否、再報告前、同じプロジェクトの回答、解除後の再起動、実CLI・認証HTTP・PTYを検証する。正式な負対照、隔離した配布バイナリ、独立最終レビュー、ローカル着地まで行う。
- [x] T6: 通常のstat情報が再利用されても別のプロジェクトへ固定が流用されないようにする。
  対象: `crates/persist/src/{file,file/handle}.rs`、`crates/workspace-files/src/{fs,lib,ticket}.rs`、`crates/server/src/runtime/{http/work,http/work/binding_tests,work_binding/document,work_binding/transaction,work_binding/tests}.rs`、`docs/work-binding.md`。
  依存: T1、T2、T3、T4、T5
  AC: AC2, AC3, AC4, AC5
  点検: FDに結び付くカーネルの識別データ、その上限・保存・非公開、既存機能への影響と非対応ファイルシステム。
  検証: 同一inodeを再利用した再作成と同じプロジェクトの変更・通常再起動を区別する。非対応条件を拒否する。固定先の公開と保存前後の実体確認で同じ値を照合し、負対照と外部配布用バイナリを検証する。
- [x] T7: 最終レビューで指摘された物理I/Oの検証を補強する。
  対象: `crates/server/src/runtime/{work_binding/tests,http/work/binding_tests}.rs`、検証記録。
  依存: T2、T3、T4、T5、T6
  AC: AC2, AC4, AC5
  点検: 保留した仕事と実PTY・実HTTP・サーバーleaseの因果、非対応の判定の独立性。
  検証: 書込みの保留中に別PTYへ入力し描画を観測する。接続を切断し、枠と予定の効果を照合する。実renameの競合、停止中の確定済みI/Oの保持、保存済みパスが一致する非対応条件を検証する。独立再レビューと隔離した配布用起動を再確認する。
