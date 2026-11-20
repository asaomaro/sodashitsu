# タスク — 担当MCPから固定Bの作業メモを残す

- [x] T1: メモの実ファイル処理を通常バインドの資格検査から分ける。
  依存: なし
  AC: AC1, AC3, AC4
  対象: crates/server/src/runtime/work_binding/{mod,memory} と既存のメモ保存試験。終了時にロックを回収する crates/persist/src/lock.rs。
  点検: バインドの認可・HTTP結果の回帰、同じ物理領域での書き込み排他、片方の切断後も物理完了まで維持するロック。
  検証: 通常バインドで版不一致、権限失効、領域の差し替え、シンボリックリンク、200件の上限を再実行する。同じメモ領域に向けた独立の物理workerの先行がペイン別ロックを取得して永続化のcommit gateに入り、本文を配置する前に止め、先行の呼出側を切断してから後続を試す。実I/Oが完了するまで後続が進まず、効果が決着した後に旧版が拒否されることを、勝者の本文・版と照合する。ロックなしの負対照を実行し、元に復元する。
- [x] T2: Bの依頼元ペインに結び付けた専用メモ処理を実装する。
  依存: T1
  AC: AC1, AC2, AC3
  対象: crates/{protocol,tasks} のメモ型と、crates/server/src/runtime/{bridge,tasks/operator} の専用入口。
  点検: 依頼、run、回線、クレーム、元ペイン、物理ルートと対象の固定、入出力上限、確定前後の効果の扱い。
  検証: 実Bの専用HTTP、通常や別依頼からの拒否、同じ元ペインの別担当、固定ルートやメモ領域の差し替えを観測する。同名作成と異なる本文の同版更新を競合させ、本文と版、勝者と敗者を照合する。確定前に失効させたときは元と差し替え先の内容を確認する。実ファイル配置後の失効でBが旧資格へ本文を返さないことを確認する。実専用HTTPで本文上限と1バイト超過を検証する。担当編集と共有する大きい本文の受信枠、他の物理処理と共有するI/O枠の占有・回復を独立に観測する。199件の領域に異なる名前を並行作成し、200件と一勝に留まることを確認する。
- [x] T3: Aの短命OpenSSHとUnixペインの専用操作へ接続する。
  依存: T2
  AC: AC1, AC2, AC3
  対象: crates/server/src/runtime/{machines/proxy,operator_requests,pane_invocation} とUnixの型。
  点検: 要求と応答の相関、送信済みの判定、公開の完全性、既存プロジェクト操作との枠。
  検証: A/Bの相関ID、選んだ名前と版、書き込みの未送信・確定済みの結果喪失を別の実経路で検証する。未送信時のBの本文と版、結果喪失時の実B確定回数と同じ担当での読み直しを確かめる。相関するBの確定拒否は型付きの理由とBの無変更で確認する。実ソケットでは公開前のログアウトで読み取りをstale_pane、Bへ送った未確認の保存をoutcome_unknownにする。部分公開では先頭1バイトの後にログアウトさせ、残りと後続フレームを受け取らずEOFになることを確認する。
- [x] T4: 同梱MCPと両SDKの実OpenSSH検証を結線する。
  依存: T3
  AC: AC1, AC2, AC3, AC4
  対象: crates/sodactl/src/{project_read,work_mcp}、scriptsの実OpenSSH治具、docs/operator-requests.md。
  点検: 横断点検で同じ所有・相関・入力境界の契約を点検する。
  検証: RustとNode.js SDKの実PTYで、各担当のB元ペイン、B別ペイン、Aのルートと実cwdに異なる同名メモを置く。各SDKから一覧・読取り・書込みを行い、同じ元ペインの別担当から更新が見えること、別の元ペインと通常ペインではその内容を取得できないことを確認する。対象の上書き入力は拒否し、Bの各保存先とAのデコイの実内容を照合する。空本文、256 KiBの全エスケープ本文の保存と版、1バイト超過の拒否と本文不変を確かめる。切断後に同じライブMCP子が元RPC IDで本文なしの拒否を返すこと、送信前とB確定後の各結果が実stdioで適切なエラーになることを確かめる。既存の通常バインド、edit/saveの大きいフレーム、非書き込み・空白行・未完EOFの128 KiB境界、元RPC IDの回帰を含める。

- [x] T5: MCPが明確な本文超過を型付きの上限エラーで返す。
  対象: crates/sodactl/src/work_mcp/toolと実MCP試験。
  依存: T4
  AC: AC1, AC4
  点検: 入力上限とJSON-RPC公開を独立点検する。
  検証: 256 KiBは通過し、1バイト超過は同じRPC IDのresource_limitになる。超過時はUnixの送信関数を呼ばない。
- [x] T6: 最後のメモ実体照合と応答公開を修正する。
  対象: crates/server/src/runtime/work_binding/memory.rs、crates/persist/src/atomic.rs、crates/server/src/runtime/tasks/operator/machine/project_memory.rs。
  依存: T4
  AC: AC2, AC3, AC4
  点検: 作用直前の名前・実体、依頼レコードの保有中のI/O、同時更新と失効を独立点検する。
  検証: 最終認可後・配置前のリンク置換を観測し、外の本文もリンク自身も保持する。公開時はメモ領域の複数照合をレコードロックの外へ出し、最終の認可、root、期限は維持する。外部のファイルシステム操作に対する範囲を明記する。
- [x] T7: 実OpenSSHの作業メモ検証でAC4に残る境界を観測する。
  対象: scripts/smoke_machine_operator_project_memory.py、実OpenSSHの試験治具。
  依存: T5, T6
  AC: AC3, AC4
  点検: 配布用差分の独立再レビュー。
  検証: 同じ元ペインの二担当の版と作成の競合、領域の差し替え、送信前拒否、保存後の応答喪失、保持ログインの失効をそれぞれ観測し、元RPC IDと実際のBファイルの状態を照合する。

- [x] T8: 最終公開で、予備照合以降にメモ領域が変わった場合の応答を拒否する。
  対象: crates/server/src/runtime/tasks/operator.rs、tasks/operator/machine/project_memory.rs、work_binding/memory/directory.rs、実BのHTTP試験。
  依存: T6
  AC: AC2, AC3, AC4
  点検: ロックの前後と有界な最終応答を独立点検する。
  検証: 予備照合の後で領域を差し替え、作成中の応答に旧本文が出ず、次の要求で新領域を読める。既存の領域検査中に依頼レコードのロックを取得できる試験も維持する。
- [x] T9: 実OpenSSH競合試験で両要求の同時進行を観測する。
  対象: scripts/smoke_machine_operator_project_memory.py。
  依存: T7
  AC: AC3, AC4
  点検: 配布用差分の独立再レビュー。
  検証: 書き込みロックを保持し、二つのSSHチャネル、Bの物理ディレクトリFD、応答未完了の三つを観測してから解放する。作成と更新をSDKごとに確認する。

- [x] T10: 4件の実OpenSSH競合で、別ペインの読み取りを使ってBの物理I/O二枠の占有を検証する。
  対象: scripts/smoke_machine_operator_project_memory.py
  依存: T9
  AC: AC4
  検証: リースを保持し、独立した実OpenSSHクライアントの同じ読み取りで、保存を1件だけ開始したときのBのHTTP 200、両方のSSH送信後で解放前のHTTP 503、解放後のHTTP 200を観測する。1件だけの負対照で503を要求すると失敗する。
