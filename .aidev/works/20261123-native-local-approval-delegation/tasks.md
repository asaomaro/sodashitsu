# タスク · 現在のローカル承認へ返答する

- [x] T1。既存の厳密なCodex/Claudeの選択画面を返答の証拠として公開し、追加ルールや不一致の画面と区別する。依頼の完全UUID、承認・取消の列挙、一バイト受理・未書込み・結果不明の返信の型を追加する。通常管理のキー型と分離し、未知・余分・重複・部分UUIDと異なる返信IDを検証する。独立点検対象。
      対象 `crates/agent-observation/src/{detect.rs,detect/tests.rs,lib.rs}`、`crates/protocol/src/pane_invocation/{approval_reply.rs,approval_reply/tests.rs}` とそのモジュール入口。 `cargo test --locked -p sodashitsu-agent-observation detect` と `cargo test --locked -p sodashitsu-protocol --features json approval_reply`。 [画面と既存の境界](research.md#実装アンカー)
      依存: なし
      AC: AC1, AC2, AC3
- [x] T2。現行の線・待機と回数・保存を使って委任の案内を出す。既知の画面の依頼を元のrun、instance、承認回と出力stamp・owner世代に結び付ける。通知全体の実バイト数とEnterを照合した場合だけ、現在の規則に期限60秒の依頼を登録する。手動停止、切替、別の回、部分、不明、未書込みの拒否を確認し、既存の通知・トリガ・配信回数と履歴を維持する。同じ配送の自動上限と履歴のID除去も確認する。独立点検対象。
      対象 `crates/domain/src/graph_links/{trigger.rs,message.rs,tests.rs}` と関連単体試験、`crates/server/src/runtime/panes/{graph_jobs.rs,graph_delivery.rs,graph_delivery/authority.rs,hub.rs,mod.rs,owner.rs,owner/observation.rs}`、案内の実サイズが必要な `crates/pty/src/linux/mod.rs`、既存グラフ実PTY試験。 `cargo test --locked -p sodashitsu-domain graph_links`、`cargo test --locked -p sodashitsu-server --lib approval_delegation`。 [配送と受領](architecture.md#関係する実装)
      依存: T1
      AC: AC1, AC2, AC3
- [x] T3。通常のpane socketの同一UIDとcapabilityを宛先ペイン・runと照合し、現在の両端と承認回・規則・期限を確かめ、元の所有者の入力キューへ一回だけ受理する。ソケットの切断と期限ではこの入力だけを失効させる。元のowner世代・実画像・出力stampを既存InputGateに乗せ、writerの出力ロックとFIONREADで未読0を確認してから確定0x0dか取消0x1bを書き込む。停止・別ペイン・同run内の交代、古い承認と未読出力、二重要求と接続切断、実結果不明の再呼出しを確認する。実イメージ確認の直前で書込みを止め、(1) ownerのキューの受理後にソケットを閉じる場合、(2) 元の読取りを一時止めて画面を変える出力をカーネルに入れ、所有者が未適用のままFIONREADへ到達する場合を個別に実行し、元の実PTYへの入力が各0バイトと確認する。独立点検対象。
      対象 `crates/protocol/src/pane_invocation.rs`、`crates/server/src/runtime/{pane_invocation.rs,pane_invocation/approval_reply.rs,panes.rs,panes/hub.rs,panes/owner.rs,panes/graph_delivery/authority.rs,panes/approval_reply.rs,agents/resources.rs,agents/binding.rs,ws/graph/tests/approval_reply_tests.rs}`、出力世代に関する `crates/pty/src/linux/{mod.rs,io.rs}`、既存の実PTY・pane socket試験。 `cargo test --locked -p sodashitsu-server --lib approval_reply`、`cargo test --locked -p sodashitsu-pty --features process --lib output_stamp`。 [物理入口と照合](architecture.md#応答経路と物理確認)
      依存: T1, T2
      AC: AC2, AC3
- [x] T4。配布CLIの `sodactl agent reply-approval REQUEST approve|cancel` に既存の有界ペインソケット送受信と一回の結果・終了コードを結線する。配布Vueの既存設定で選択の意味を表示し、既存の通知・履歴・線の表示を使う。利用手順にコマンドと有効時間、結果の追跡を記載する。CLIの公開入口は独立点検対象。
      対象 `crates/sodactl/src/{main.rs,pane_invocation.rs,approval_reply.rs}`、`docs/sodactl.md`、`web/src/components/GraphLinksPanel.vue` と配布ファイル。 `cargo test --locked -p sodactl approval_reply`、`pnpm --dir web build` と関連Vitest。 [CLIと設定](design.md#受領後と返答)
      依存: T3
      AC: AC1, AC2, AC3
- [ ] T5。配布Linuxサーバー・CLI・Vueを別作業ツリーの固定コミットから生成する。実PTY二端で現在のグラフ・履歴を確かめる。通知のみの線と、委任を選んでも選択画面を証明できない線で、人向けの通常通知と案内を確認し、返答IDがなく返答を利用できないことを観測する。確定と取消の正確な一バイト、完全配送後の一回、他の端末・旧run・失効・切断・未読の無書込みを実行する。現在の版で一般管理キーには通常認証が要ることを観測する。部分・不明の案内では返答できないこと、答えた後の結果不明でも再送されないことを確認する。実Chromiumで設定、通知、履歴を観測する。負の対照と独立最終レビューを行う。
      対象 `scripts/{smoke,smoke_cli_approval_reply.py}` と `web/tests/{graph-links,graph-local}.spec.ts`。固定ツリーで `pnpm --dir web build` と `git diff --exit-code -- web/dist` を実行し、同じツリーで配布Vueを取り込んで `cargo build --locked --release -p sodashitsu-server --bin soda -p sodactl --bin sodactl`。次に`python3 scripts/smoke_cli_approval_reply.py /absolute/path/to/soda /absolute/path/to/sodactl`、`SODA_SERVER_BIN=/absolute/path/to/soda pnpm --dir web exec playwright test tests/graph-links.spec.ts tests/graph-local.spec.ts`、外部の `aidev smoke`。 [実機の受入](design.md#受入)
      依存: T4
      AC: AC1, AC2, AC3
