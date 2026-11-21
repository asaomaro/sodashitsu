# タスク · 通知の先送りと対応済み

## 実装と検証の進め方

固定TypeScript版の共有判断と現行Rustのペイン所有に沿う。型・保持、Hubの通知ID、保存と認証済みWSをそれぞれ独立に点検する。配布CLI・実PTY・通常WSを使う隔離起動で結合し、各タスクの結果をローカルにコミットする。参照と実入力は[調査のアンカー](research.md#実装と検証のアンカー)に記した。

## タスク

- [ ] T1 · 通常WSの通知プロトコルと保存状態の保持則を実装する。
      対象は `crates/protocol/src/notifications.rs`。固定版の通知行と決定の順序を使う。 [A1・A2](research.md#実装と検証のアンカー)
      依存: なし
      AC: AC2, AC3
      独立点検で余分な欄・nil UUID・未知の状態・重複保存行の拒否、遅延先送りで対応済みを維持、受理した再送で更新番号と確定時刻の更新、512/513件、7日前後の両判断と最大保存およびWS応答のバイト数を確認する。
- [ ] T2 · ペインと認定されたClaude Codeの通知を結ぶ。
      対象は `runtime/panes/hub.rs` と既存の報告・入力・実行所有を使う通知用Job。 [A1](research.md#実装と検証のアンカー)
      依存: T1
      AC: AC1, AC2
      独立点検では実ペインからの同じ待機の再報告にHubが同じIDを返し、受理された入力後は空、次の待機と新runは新IDと確認する。別ペイン・旧run・会話交代・別会話の報告・無効な接続の拒否、実PTY終了だけで完了通知を増やさないことを確認する。更新の受理点を現在のSource・run・認証・通知IDの照合内に置く。
- [ ] T3 · 認証済み通常WSと単一ライター・確定済み購読を実装する。
      対象は `runtime/notifications`、`runtime/storage.rs`、`runtime/ws.rs` の通常接続。 [A2・A3](research.md#実装と検証のアンカー)
      依存: T1, T2
      AC: AC1, AC2, AC3
      独立点検で2本の通常WSの現行IDの一致、接続あたり購読一つ、更新キュー8件、同時更新と後着先送りの順、保存成功後の更新応答とイベント、置換前失敗のエラーと旧版を確認する。Hubの受理直前に切断した要求は保存も配信も発生せず、受理直後に元WSを閉じてから保存を解放すると、別の接続と保存ファイルで元IDだけが1件確定する。保持境界と再接続で確定版を受け、購読中の遅い受信者を確定済みの最新値に合流させる。
- [ ] T4 · 隔離配布版で実PTY・CLI・2本の通常WSと復元を受け入れる。
      対象は `scripts/smoke --notification-state`、`scripts/machine_question_fixture.py::workspace`、`scripts/smoke_web_preview_registration.py::cli_in_pane` の実PTY内コマンドと `scripts/smoke_agent_extra_detection.py::with_socket` の通常WSを参照する隔離試験、利用文書。 [A1・A3](research.md#実装と検証のアンカー)
      依存: T2, T3
      AC: AC1, AC2, AC3
      2接続の取得・購読の現行ID、別接続での先送りの確定時刻の一致、その後の対応済み、同じIDの二度目の報告、実入力前後、旧run拒否、新runと再起動後の同じ確定レコード、リリース版起動を照合する。実IOの失敗と同期した切断、保持期限と容量は結合試験とモデル試験の観測を合わせて検証する。T4は全体のcrossで独立点検する。
