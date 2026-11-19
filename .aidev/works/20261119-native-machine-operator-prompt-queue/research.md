# 調査 — 接続先の追加指示の受付

- 元版の `docs/plugin-agents.md`「状態と追加指示」と `packages/server/src/work/WorkAgentRequests.ts` の `prompt` で、依頼済みの担当に対してBの相対ファイルを使うこと、同じファイルを再送しないこと、Aで待機が確認できた後に入力することを確認した。登録、Aへの受け渡し、実入力の結果は別々に検証できる。
- Rust版の `crates/server/src/runtime/tasks/operator.rs` は `Record` に起動結果を保持する。 `operator/machine.rs` の現在の物理Actorと終端結果の両方を確認することで、歴史として見える成功と現在操作できる成功を区別できる。
- `runtime/tasks/targets.rs::select/with_target` が現行拡張権限、元のアプリ・ペイン、ワークスペース、Source世代を検査する。 `operator.rs::read_instruction` と `operator_project` が実体照合と有界な文書読取りを提供する。IOの実終了は `operator_io` の既存枠が所有する。
- 公開拡張RPCは `crates/tasks/src/extension_operator.rs` と実Rust/Node SDKで検証する。起動結果と追加指示の受付は独立した応答にできる。RPCの発行主体は拡張プロセス。アプリの明示IDは指定された現在の対象と台帳の対象を照合するために使う。
- 現在の依頼の有効期間は受付から10分。起動後最長24時間使える完成時の機能には、Aで現在の担当runを認証し続ける寿命と停止回収を含める。今回の受付では現行期限を延ばさない。
