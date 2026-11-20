# 設計案 — 接続先BのGit状態

- 端末Actorのoperatorチャネルの専用POSTに、元のworkspace、依頼、run、引受、照会IDを持つ現行文書だけを通す。相対パスも入力しない。応答は同じ識別子と、固定した元PJから得た変更を持つ。汎用ブリッジと既存Gitへの入力条件を維持する。
- Bは既存の固定PJ検証の後、保持したFDをそのままGitリポジトリの探索へ渡す。通常のGitと同じ `Repository`、メタデータ再確認、Gitコマンド構築・隔離・有界プロセス所有・結果の正規化を用いる。普通のGitのauthorityへの昇格を行わない。
- 稼働中の子の所有は既存のGit処理の枠と固定PJ処理の枠に結び付く。単独で実行を開始する上流内部APIは設けない。固定PJの失効や物理変化を観測したら応答を破棄する。
- 応答の容量、各行のパス・状態、要件の3状態は既存のGit出力に合わせ、専用の包絡にだけ追加の相関を持つ。
- 既存のGit状態・サブフォルダ範囲・絞り込みと並行に確認する。固定PJ/資格の途中変更、別Actor、応答期限、外部プロセスキャンセル、実Rust/Node.js依頼の端末チャネルを試験する。

## プロトコルと期限

- 要求には `workspace_id`、`request_id`、`run_id`、`claim`、`read_id` が入る。private JSONで、現行のoperator ID型と引受規則を使う。許可するパスは `/api/v1/internal/work/operator-project-git-status`。本文を4 KiB以内に制限し、通常と同じ形式の構造エラーを返す。
- 応答に引受の値は含めない。元識別子と `read_id` を完全に照合する。既存Git状態の閉じた `changes` と `not_repository`、正規化した相対パスと二桁の状態コードを使う。変更がない場合は `changes` で空配列とする。Gitコマンドのstdout 1 MiBと結果の3 MiBを上限とし、包絡を含めて既存プロトコルに合わせる。
- I/Oに現行固定PJの2秒を適用し、最終再照合に250 msを確保する。実Gitの出力・親と終了の所有は既存実装に従う。管理中のGit子と両処理枠は実回収まで保持する。
- Bは既存の元依頼の認証と固定PJの照合を先に行う。普通のGit入口と同じGit枠を待たずに取得し、枠が埋まっているとbusyを返す。観測済みの元PJ失効は同じレコードに反映する。Gitリポジトリ内部の差し替えも応答を破棄する。
- Git状態には、選択した `.git` の安定ハンドル、物理識別と、ルートから元プロジェクトまでの相対位置を内部で結び付ける。公開ワーカーは元PJのFDから同じリポジトリを再探索し、最後に論理名から開いたディレクトリと元PJの安定ハンドルを照合する。メタデータの変化は応答を拒否し、元プロジェクト自体の認証は失効させない。リポジトリがなかった場合も、公開時に同じ状態を確認する。

## 受け入れ

- AC1 実Gitでclean、未追跡、ステージと作業ツリー、リポジトリ外、PJがサブディレクトリの場合の接頭辞と隣接ファイルを確認する。
- AC2 端末Actor専用の固定ルートを通し、別Actor・run・引受・任意引数、汎用・公開HTTPを拒否する。
- AC3 ファイル記述子で固定したプロジェクトからの探索、終了後の確認、応答待ち終了後の子と枠の実回収を確認する。
- AC4 RustとNode.jsの元依頼による実OpenSSHの専用経路、既存Git状態、範囲・期限・ルート制限を隔離環境で確認する。

## 依拠する既存の事実

- 既存の固定PJの期限、元のActorとrun、資格、実体の照合。 [固定PJのI/Oと公開](../../../crates/server/src/runtime/tasks/operator/machine/project_read.rs)
- 既存のGitの二件枠、Gitメタデータの検査、子プロセスの隔離、status出力。 [Gitの所有](../../../crates/server/src/runtime/git_history/broker.rs) [物理探索](../../../crates/server/src/runtime/git_history/repository.rs) [子の実行](../../../crates/server/src/runtime/git_history/process.rs) [変更型](../../../crates/workspace-files/src/git_worktree.rs)
- 既存のGitの出力予算と端末チャネル。 [Gitプロトコル](../../../crates/protocol/src/git_history.rs) [端末の専用入口](../../../crates/server/src/runtime/bridge/dispatch/operator.rs)
