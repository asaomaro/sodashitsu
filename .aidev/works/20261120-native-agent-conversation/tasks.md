# タスク · 現在のペインの会話記録

## 実装方針

本文の規則とページの型を決め、既存の記録探索とFDを接続してから、通常ログインとSSHの現行WSへ公開する。現在の利用状況と同じ元記録を使い、既存の呼出し結果と失効を各変更で確認する。各タスクを検証してローカルにコミットする。

## タスク

- [x] T1: 会話ページの要求と返信、安定したバイト位置、Claude/Codexの本文抽出を追加する。
      対象: `crates/protocol/src/agent_report.rs` の `Engine` / `SessionId`、新しい会話プロトコルと `crates/agent-usage/src` のページ抽出。 [固定版の抽出・105件・過大行の参照](research.md#判明した事実)
      依存: なし
      AC: AC1, AC2
      点検: プロトコルと読取り位置を独立点検。TypeScriptの `recordMessage`・`read` を基準に `質問0` から `質問104` を抽出後100件と5件で返し、ID、順序と二ページ目の最初の位置を照合する。模擬バイト入力で、壊れた行の次に進むこと、未完行の前で止まること、16MiB以内に改行があればその次へ進み、無ければ入力位置のまま `partial` を返すことを確認する。型・システムの除外、Unicode境界とエスケープ後のJSON上限を観測する。
- [x] T2: 元の記録の探索・検証済みFD・カーソル照合を利用量と会話で共有する。
      対象: `crates/agent-usage/src/source.rs` の `Sources` / `Search` / `open_record`、`source/claude.rs` の `latest`、`source/codex.rs` の `read_candidate`、`crates/persist/src/file.rs` の `read_window_stable`。
      依存: T1
      AC: AC1, AC2
      点検: ファイルの認可と同一性を独立点検。隔離したFDで同名のCodex候補と一致するID、Claudeの新しい記録、リンクの拒否を確認する。返したカーソルを実FDで再利用し、追記した行を一度だけ返すこと、置換で `agent_changed`、行途中で `invalid_request` を確認する。疎ファイルを2GiBちょうどまで読み、返した続きが再利用できることと1バイト超過の拒否を確認する。利用状況の既存試験も実行する。
- [x] T3: 通常ログインの実ペイン報告と接続ごとのWS要求を読取り所有処理に結ぶ。
      対象: `crates/server/src/runtime/agent_usage.rs` の `Broker::run`、`panes/work_binding.rs` の `BindingScope`、`ws.rs` の `Method` と受信イベント、`runtime/ws/questions.rs` の同期受付の使い方。
      依存: T2
      AC: AC3
      点検: 認可、所有、同期受付を独立点検。実ペインの目的の会話、処理中のWS ping応答、接続1件・共通2件を確認する。元run停止、同runの会話切替は `agent_changed`、期限は `agent_cancelled` を実WSで確認し、本文が無いことと回収後に現行の要求が通ることを照合する。WS切断・ログアウト・サーバー停止では接続終了まで本文が送られず、実I/Oを解放した後に枠が戻ることを観測する。停止ではサーバーが実処理を見届けて完了することを確認する。送信直前にも意図的に止める。ClaudeとCodexが同じ会話IDを使い、同じrunの報告が切り替わった後で旧エンジンの要求が届く場合も、本文なしで `agent_changed` を返す。
- [x] T4: 同じ `agent_conversation` を現在のSSHスコープで許可し、BとAの実送信を照合する。
      対象: `crates/server/src/runtime/machines/{proxy/websocket.rs,scope.rs}`、`runtime/bridge` のTerminalClient、隔離OpenSSHのfixture。 [WSとSSHの観測根拠](research.md#判明した事実)
      依存: T3
      AC: AC3
      点検: A/Bの権限境界を独立点検。現在のBで成功した同じworkspace・pane・run・会話IDを使い、Aの通常WSからは `agent_not_found` で本文が無いことを確認する。Bへの実SSHを読み取り中に切り、古いスコープの実WSが本文なしで閉じ、Bの実処理が終わることを観測する。Bを選び直した現行スコープだけがBの固有の文面を返すこと、Aの現在の実ペインではAの固有の文面を返すことを実通信で照合する。既存の端末中継と質問も回帰確認する。
- [x] T5: 現行APIの手順と隔離配布候補で検証した範囲を記録する。
      対象: APIと受け入れ記録、`scripts/smoke` の現行のサーバー起動と対象試験。
      依存: T1, T2, T3, T4
      AC: AC1, AC2, AC3
      点検: crossに集約。別作業ツリーの配布版で利用状況・会話の契約とサーバー、通常ログインと実SSH起動を確認し、実際に送信された返信と取消後の実処理回収を記録する。
