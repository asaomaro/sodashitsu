# 調査 — 操作元へのエージェント起動依頼

## 製品の既存経路

- Node版の `packages/server/src/work/WorkAgentRequests.ts` が、操作元へ渡す揮発性の依頼を保持する。依頼はpendingから一回だけclaimedまたはrejectedへ進み、claimedからlaunchedまたはfailedへ進む。作成と引受で現行のペイン、設定済みPJ、物理の識別を確認する。最大100件、引受まで10分。launchedの観測期限は24時間。claimsは依頼ごと。
- Node版の `packages/server/src/surface/methods/work.ts` は利用者が依頼を作成・一覧・引受・拒否・完了する入口を持つ。実際に別PCのエージェントを起動する側の実装は `packages/server/src/work/WorkAgentLauncher.ts`。依頼台帳へ登録したことや、操作元で引き受けたことだけでエージェントを起動しない。
- 拡張の `task.prompt` はローカルの既存ペインに無条件で入力する機能ではない。`packages/server/src/extensions/ExtensionHost.ts` と `WorkAgentRequests.ts::prompt` が、拡張runと許可を確認し、操作元で起動した依頼に追加指示を結び付ける。今工程では実行・プロンプトを送る前の依頼状態を揃える。

## Rust版で使う境界

- `crates/server/src/runtime/caller.rs` が実ログインのCallerGrant、その発行元、セッション所有者を保持する。 `runtime/lifecycle.rs` のConnectionGrantと `CallerGrant::check_connection` で、実WebSocketと同じログインを確認できる。別のログインや、ブリッジから持ち込んだ証明を通常ログインと扱う必要はない。
- `runtime/panes/work_binding.rs` のBindingScopeが、Sourceの世代、ペイン、実際のrunをHubから確認する。親会話を確定させる用途以外に使うときは、会話の値とrunの生存判定を区別する。
- `runtime/files/inspection.rs` が現在のPJ設定と世代を固定する。 `sodashitsu_workspace_files::project_instance` はLinuxのファイルハンドルによって、同じinode番号が再利用された場合も物理の差し替えを区別する。作業先固定でもこの組み合わせを試験済み。
- `runtime/tasks/targets.rs` は現在の拡張RunContextと許可、PJとアプリの実体を結び付け、Sourceの小さい検査とアプリの操作を直列にする。今回の通常ログインが持つ依頼を、後の拡張担当に別の依頼として結び付けるときも、viewと拡張runを別々に検査する。
- `sodashitsu_tasks` は共通のエージェントKindとUUID、strict JSONの道具を持つ。別プロセスで起動する時に使う既存のTaskStateには、操作者が引き受ける前の状態は無い。所有者の異なる前段として管理する。

## 検証の方針

同一の通常ログイン接続と別の接続、異なるrunとPJ、引受直後の応答が失われた場合、経過時間、通常再起動を独立に観測する。操作の採用前に生存と設定を再確認し、実I/OはSourceや台帳のロック外で行う。テストは実サーバーの専用状態を使い、操作元の本物のエージェントやネットワーク起動には触れない。
