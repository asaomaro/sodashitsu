# 構造 — 固定Bメモの所有と処理

| 層 | 所有する情報 | 既存の入口 |
| --- | --- | --- |
| MCP / ローカルUnix | JSON-RPC ID、名前や版、読み取りと書き込みで異なる上限 | `work_mcp`、`pane_invocation` |
| Aの現在の起動 | 保持ログイン、OpenSSH上の物理回線、担当runとBの依頼・クレーム | `operator_requests::project_read::Access` とRelay |
| Bの依頼 | 元ペイン、workspace、固定した物理プロジェクト、現在の許可、二つのI/O枠 | `tasks::operator::machine::ProjectAccess` |
| メモ領域 | 安定した親ディレクトリ、テキスト・版、私用ステージのwrite直列化 | `work_binding::memory` の共通ファイル処理 |

通常バインドからは、既存の `memory_project` と状態ファイルを照合して、現在のバインド確認を共通処理のcommit gateに渡す。固定Bの入口では、元ペインと物理ルートをBのレコードから取得して、Bの現在の依頼・クレームをcommit gateに渡す。どちらでも私用メモ領域のwriteロックを取得した実I/O workerが、版と200件の容量を確認する。結果の公開権限やHTTP/Unix用の応答生成は入口に残す。

ルートの `ProjectInstance` はBで保持済みの値を使う。`workspace_files::with_scoped_project` は期待する `stat` と安定ハンドルでrootをpinして消失を識別する。Bはメモ読取り中の領域の置換と、ルートの実体の消失を分けて扱う。後者を観測したときには既存のプロジェクト失効処理に渡す。I/O deadlineや取消しだけでは登録を消さない。

Bの読み取りと書き込みの外形は同じ相関型を使うが、writeの物理commitが始まった場合は既存 `operation::Outcome` / `TargetEffect` によって結果不明を返せるようにする。Aは未送信・Bの確定拒否・送信後の不明を区別する。アクセスの照合は通常の認可順序を保ち、ファイルとlockの取得を端末Hubや依頼レコードのロック中に待たない。

## 所有の境界

- 一覧と読取りはAの既存観測経路を使う。writeはUnixとOpenSSH双方で有界の送信と応答を扱い、明確な送信前拒否を保持する。Bの致命的な効果不明と、相関への不一致・応答欠落は既存の `outcome_unknown` としてAから返す。
- Bの既存二つの作業枠は、応答の取消し後もメモの実I/Oが終わるまでworkerが所有する。本文が大きいwriteの受信は既存の担当編集と同じ最大二つの受信枠で制限する。JSONの表面引数からA/Bの所有者を選ばない。
- 開始時の対象束縛、更新前のファイル版、永続化のgate、効果のあとに再確認する公開を個別に記録する。主解析で新しい常時ポーリングや別の保存台帳は追加しない。

## 要求と応答

1. 同梱MCPが元のRPC IDを保持し、実担当が持つ資格でAのUnixソケットを開く。RPC IDはAのRelayやBへ送らない。
2. AのRelayが保持ログイン・回線・担当runからBのクレームとscopeを決め、要求ごとの操作IDを作る。短命のOpenSSHを通してBの専用HTTPへ送る。
3. Bは現在の依頼元ペインと物理ルートを確認して共通のメモ処理を実行する。応答エンコード後は、メモ領域の複数階層を依頼レコードのロック外で再確認する。公開直前の50 msの範囲では、保持済みのFDに対する最大3回のリンクをたどらない名前のstat、既存のroot確認と依頼認可に絞る。効果なしを確認した拒否も同じ操作IDと選択に結び付ける。
4. Aは四つの内部IDと操作を照合し、Unixへの実書き込みごとに保持ログイン・物理回線・runを確認する。0バイトの公開失効は読み取りと書き込みで定めた一般エラーを返す。部分公開の後はそのUnix接続を閉じる。MCPでは認可付きの結果か本文を含まないエラーを元のRPC IDに結び付ける。

## 枠とロック

- Bの大きいwriteのHTTP受信は、既存の担当edit/saveが使う `Shared.operator_edit_bodies` の二枠を拡張して共有する。受信から応答生成までの寿命を持つ。共用に伴いフィールド名を `operator_write_bodies` にする。 [現在の受信枠](../../../crates/server/src/runtime/bridge/dispatch/operator.rs)
- Bの実ファイル処理は担当プロジェクトの `ProjectIo` にある共通二枠を使う。取消しや期限の後もファイルI/Oを行うworkerが物理終了まで枠を所有する。 [物理枠](../../../crates/server/src/runtime/tasks/operator.rs)
- メモの保存同士の競合はペインごとの私用ステージの `LockLease` が制御する。ロックは版の確認前に取り、物理書き込みと読戻しが終わると解放する。 [永続化ロック](../../../crates/persist/src/lock.rs) [既存のメモ領域](../../../crates/server/src/runtime/work_binding/memory/directory.rs)

固定Bを選ぶ既存の型と実体・公開のアンカーを使う。 [Bの対象](../../../crates/server/src/runtime/tasks/targets.rs) [固定プロジェクト](../../../crates/workspace-files/src/fs.rs) [AのRelay](../../../crates/server/src/runtime/machines/proxy/operator.rs) [Unixの公開](../../../crates/server/src/runtime/pane_invocation/project_read.rs) [入出力・公開結果の設計](design.md)
