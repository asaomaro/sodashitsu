# タスク · グラフに必要な自動取得

- [ ] T1。確定した端末所有主の現在のrun・世代を内部だけの観測対象とし、Sourceと実行の照合、入力用の像を取得しない経路、共有Leaseの同時1枠、公開の返信を持たない内部取得を組み込む。取得前に失効した内部要求は既存観測を無効にしない。独立点検対象。
      対象 `runtime/agents{.rs,/binding.rs,/resources.rs}`、`runtime/panes/{owner.rs,owner/observation.rs,agent_jobs.rs,mod.rs}`。 [既存の取得](research.md#a2--現行rustの受付と物理所有)
      依存: なし
      AC: AC1, AC2, AC3
- [ ] T2。確定、再読取り、閉鎖、開始から稼働端点への取得を始める。Hubの期限を1本にし、順送り、250ms以上の開始試行間隔、対象0からの休止を保つ。単調時刻を指定した試験で、混雑に相当する失敗をまたいだ順序、集合の変更、再有効化時も間隔を縮めないことを確認する。独立点検対象。
      対象 `runtime/panes/hub.rs` と同じHubのスケジュールを記述する小モジュール。 [既存の設定](research.md#a3--構成稼働受け入れ)
      依存: T1
      AC: AC1, AC2, AC3
- [ ] T3。通常の認証・管理WSと実PTYで、有効な構成だけが観測されることを確認する。未接続、ログアウト、確定失敗・結果不明、再起動・再開、旧採取、期限後にも維持される物理枠を検証する。通常観測の応答と別PTYへの入力を並行させる。負の対照を含む独立作業ツリーの起動確認で、通常と自動双方の経路を確認する。
      対象 `runtime/ws/graph/tests.rs`、`runtime/agents/tests/owner_tests.rs`、検証記録。 [現行の実PTY](research.md#a3--構成稼働受け入れ)
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4
