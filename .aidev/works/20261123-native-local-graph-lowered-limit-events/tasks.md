# タスク · Linuxの保存済み上限変更を現在の画面に配る

- [x] T1。Domainの確定文書と候補で、両端点を持つ既存の線、旧上限と新上限、個別停止と全体停止、使用世代を比較する。同じ保留枠を差し引いた確定回数で、保存で上限に達した線と、保留中の書込みに依存する線を得る。バッチで最後に確定した設定だけを扱う。通常の配送枠・永続化・公開する設定形式を維持する。Domainで実際の予約と返金、別の予約、停止と再開、増分・不変・削除、確定済みの上限、および既存の規則世代を確認する。独立点検対象。
      対象 `crates/domain/src/graph_links.rs`、その `trigger.rs` と `tests.rs`。[設定と枠の一次資料](research.md#a2-rustの確定した使用回数と未決の使用枠)。`cargo test --locked -p sodashitsu-domain graph_links`。
      依存: なし
      AC: AC1
- [x] T2。Linux Hubが保存成功後に現在の通知を配る。編集起因の通知は受理した物理接続を除外し、現在の未決枠に依存するケースでは後からの書込みの確定時に自動通知として一回配る。完全な未書込み・返金、設定世代・接続と端点の失効で旧通知を止める。履歴と既存の自動通知を維持する。通常の実WSと実PTYで、同じ認証の別接続の受信と保存元の抑止、応答前後、保存失敗と成否不明、競合、上限済み・不変・増加・個別停止・起動時、全体停止での保存通知、同一保存の個別停止、実行待ちの枠が返金または確定した後の配信を検証する。送出を保留し、同じ線の規則変更・端点変更では通知が消え、別の線の編集では維持されることを確かめる。購読と資格の失効も検証する。独立点検対象。
      対象 `crates/server/src/runtime/panes/{hub,graph_delivery,graph_jobs,mod}.rs` と `runtime/ws/graph/{runs,tests}.rs`。物理結果の保留は試験ビルドだけの `panes/owner.rs` と `panes/owner/observation.rs` のfixtureを使う。[永続化と通常接続](research.md#a3-物理接続と配信後の画面)。`cargo test --locked -p sodashitsu-server --lib runtime::ws::graph::tests` と `cargo test --locked -p sodashitsu-server --lib approval_limit`。物理接続除外と未決枠の扱いを外す負の対照を実行する。
      依存: T1
      AC: AC1, AC2, AC3
- [ ] T3。配布Linuxサーバー・Vueと二つのChromiumで、一度配送した同じ線の上限を下げる。実PTYの本文とEnter、保存元は停止表示になり通知はなく、他画面は通知が一件と現在の管理欄になることを観測する。別画面でグラフを閉じた状態でも通知は一件で、追加の設定取得がないことを観測する。既存の自動到達、配送履歴、配送と描画の世代、フォーカスも入った既存の試験を実行する。固定候補を外部作業ツリーで再生成し、別のコンテキストで証跡と製品差分を独立最終レビューする。
      対象 `web/tests/{graph-links,graph-local}.spec.ts`。[実ブラウザの入口](research.md#a3-物理接続と配信後の画面)。別作業ツリーの固定候補で `pnpm --dir web build` と `git diff --exit-code -- web/dist`、`cargo build --locked --release -p sodashitsu-server --bin soda` を行い、生成した `target/release/soda` を渡す。`SODA_SERVER_BIN=/absolute/path/to/soda pnpm --dir web exec playwright test tests/graph-links.spec.ts tests/graph-local.spec.ts` と外部作業ツリーの `aidev smoke`。
      依存: T2
      AC: AC2, AC3
