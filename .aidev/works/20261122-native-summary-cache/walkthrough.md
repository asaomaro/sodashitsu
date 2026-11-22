# レビューガイド · 要約用の会話読み取りと保存

1. `crates/agent-usage/src/source/summary.rs` の `summary_input_since` で、既存の会話Readerが開いたClaude/Codexの実記録を使う。観測サイズと既読Cursorを区別し、未読部分と既読範囲の欠落を別々に扱う。通常の会話表示の走査上限は従来どおり維持する。
2. `crates/server/src/runtime/agent_summary/jobs.rs` の `Service::prepare` で現在の接続・run・会話の権限を得て、同一会話1つ・全体2つの予約を確保する。予約は読み取りを所有するタスクか生成結果を受け取るタスクが保持する。枠解放まで待つ箇所は `read_summary_record` と `Service::drain` にある。
3. `Job::store` と `StateFiles::save_summary_record` で候補を置換する。実ログと既読Cursorを照合した後、保存先の親と準備済みファイルを再検査する。最後の権限ゲートで取消判定をする。置換後に同じ実ファイルと権限をもう一度照合してから成功応答を作る。認証が残っていて再照合が完了できない場合は `outcome_unknown` を返し、次の読取りで実ディスクを確認できる。
4. `panes/tests/summary_cache.rs` は物理FDを使い、一度しか進めない取消・置換の境界でレコードと応答を別々に確認する。再起動は `summary_cache_restart.rs` で両エンジンの実ログ形式と同じ状態ディレクトリを使う。
