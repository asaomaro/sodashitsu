# タスク · 過去のエージェント会話の検索と再開

## 実装方針

TypeScriptの一覧・見出し・再開引数を現行Rustの記録とPTYに結ぶ。一覧と起動が記録の検証を共有し、接続ごとのWebSocket運搬と既存の起動所有の境界を検証する。検証済みタスクごとにローカルにコミットする。

## タスク

- [x] T1: 履歴要求・一覧と再開の公開型、先頭行から見出しとcwdを求める抽出を追加する。
      対象: `crates/protocol/src/agent_conversation.rs` と `agent_report.rs`、新しい履歴型、`crates/agent-usage/src/conversation.rs::record`。 [固定TypeScriptのタイトルと型](research.md#判明した事実)
      依存: なし
      AC: AC1
      点検: プロトコルと抽出を独立確認。「動画を作る」「/WORK/TEST」、種類、二番目の発言、空白、Unicode境界、Codexのsession_meta、ID代替を照合する。201件の既定100と指定200、JSONの予算で区切る場合のpartial、任意パスや不正引数の拒否も確認する。
- [x] T2: Claude/Codexの既存探索で履歴の候補を走査し、再開と同じ実ファイル検証を行う。
      対象: `crates/agent-usage/src/source.rs::Search`、`Record`、`source/claude.rs::latest`、`source/codex.rs::visit` と `read_candidate`。
      依存: T1
      AC: AC1, AC2
      点検: 記録の同一性を独立点検。実ディレクトリーに日時違いと同名の候補を置く。更新順、重複解消、リンク、不一致のCodexヘッダー、メタデータ検査後の置換、計300候補と有界探索によるpartialを実ファイルで観測する。再開を許可する検証値の取得・照合と既存の利用状況・現在の会話の回帰も確認する。
- [x] T3: 共有I/O枠、5秒キャッシュ、通常WSの一覧をつなぐ。
      対象: `crates/server/src/runtime/agent_usage.rs::Broker`、`runtime/ws.rs`、`ws/conversation.rs`、`lifecycle.rs::ConnectionGrant`。 [既存の所有と同期受付](research.md#実装アンカー)
      依存: T2
      AC: AC1, AC2, AC4
      点検: キャッシュと同期送信を独立点検。単調時計を操作し、追加記録が5秒以内は見えず期限後に現れること、再構築中の容量を観測する。実WS・利用状況HTTPと共通の枠、読み取り中のping・切断時の実I/O回収、符号化後の失効で一覧を送らないことも確かめる。
- [x] T4: 通常ログインの会話再開を起動と状態確認に結ぶ。
      対象: `crates/tasks/src/file.rs::InitialLaunch`、`runtime/panes/operator_jobs.rs`、`runtime/panes/source.rs`、`runtime/panes/owner.rs` の起動所有、履歴の再検査。
      依存: T2, T3
      AC: AC2, AC3
      点検: 構造保存・起動の最終認可・実PTYを独立点検。実行ファイルにClaudeとCodexの固定argvを記録させ、起動したディレクトリーと元ペインの維持を観測する。構造を保存した後、起動許可より前に作業先と記録をそれぞれ入れ替える。新規実runの不在、保存済みペインの停止、元ペインに入力がないことを確認する。記録の欠落、実起動失敗、確定後の応答喪失と新しいrun一件の再照会も別々に行う。実WSで一覧と起動を合わせて一件までとし、再開で既存起動の共通枠を占有したとき、返信先の切断後も実処理の回収まで枠を返さないことを確認する。
- [x] T5: BのTerminalClientの一覧と起動を既存の選択中SSHへ公開する。
      対象: `crates/server/src/runtime/machines/{scope.rs,proxy/websocket.rs}`、`bridge::realm::Actor`、`ConnectionGrant::publish_with_attachment` と実OpenSSH fixture。
      依存: T3, T4
      AC: AC4
      点検: 接続先の権限と起動の所有を独立点検。同じ履歴IDに「履歴A」「履歴B」と別々のPJを置き、Aの通常ログインと選択中Bで一覧・起動を照合する。AではBの実識別子の再開を拒否する。Bで一覧を公開する直前、Bで再開を確定する直前、Aの復路で準備済みの一覧を送る直前にそれぞれ切断する。旧本文または新しい実runの不在を観測する。旧スコープでBの同じ識別子を再利用して拒否されることと、Bを選び直したスコープで同じ履歴が取れることを確認する。
- [x] T6: API手順と別作業ツリーでの配布版smokeを追加する。
      対象: `docs/agent-reports.md`、`scripts/smoke`、`.aidev/config.yml`、履歴の実起動fixture。
      依存: T1, T2, T3, T4, T5
      AC: AC1, AC2, AC3, AC4
      点検: crossに集約。別作業ツリーのコミットからreleaseを構築し、Rustの契約と現行WS、実PTY、実OpenSSHを検証して結果を記録する。搭載エンジンの実アカウントを使う場合は隔離有無と検証範囲を明記する。
