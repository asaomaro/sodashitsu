# タスク · 会話の引き継ぎCLI

## 実装方針

固定TypeScript版の順序と、Rustの現行API・型・TLS・機器選択・実OpenSSHのfixtureを再利用する。各タスクをローカルにコミットする。T1〜T4を独立点検し、表示と検証を担当するT5は全体のcrossで点検する。

## タスク

- [x] T1: 現行の書き出し、受領、片、確定と履歴登録の応答検証を追加する。
      対象: `crates/protocol/src/agent_transfer.rs` と関連する型・試験。 [転送と効果](design.md#転送と効果の扱い)
      依存: なし
      AC: AC1, AC2, AC3, AC4
      点検: 厳密なUUID、片長・残量・完了・offset、各メモの空や最大値、相対受領名と、現行の登録状態・配列長、エンジンとPJの一致を確認する。
- [ ] T2: 現行の認証付きWSをCLI用に開き、フレームIOと期限を実装する。
      対象: `crates/sodactl/src/handoff/socket.rs`、既存の `client.rs`、crate依存。 [接続と権限](design.md#現行接続権限)
      依存: T1
      AC: AC1, AC3, AC4
      点検: TLSと現在の認証を共有し、欠けたサブプロトコル・応答ID・welcome、他の通知、サイズ・タイムアウトの境界を試験する。終端フレームを受けたソケットが要求の確定応答を取得できないことを確認する。
- [ ] T3: 現在の送信元run・報告と、選択したBのワークスペース・PJを固定する。
      対象: `crates/sodactl/src/machines.rs` のscope照合、`handoff/target.rs`、現行の報告・状態API。 [接続と権限](design.md#現行接続権限)
      依存: T1, T2
      AC: AC1, AC2, AC3
      点検: 機器の世代と物理接続、Bの選択済みscopeに属する設定済みPJ、Aの現在run・種類・会話IDを照合する。未報告、同じIDの別workspace、Aの最初の報告の直後・Bのscopeを開いた直後の世代更新を個別に拒否する。Aの書き出しを確定できない段階ではBの受領開始を0回とする。
- [ ] T4: 配布CLIの通常入口に片転送、受領、登録、効果の出力を結ぶ。
      対象: `crates/sodactl/src/{main.rs,handoff.rs,handoff/}`。 [実行経路](architecture.md#実行経路)
      依存: T1, T2, T3
      AC: AC1, AC2, AC3, AC4
      点検: 一回のSHA-256ストリーム、メモの宣言順と両側の毎秒上限を確認する。最後の照合でAの報告かrunが変わっていれば受領確定0回、Bが公開受付前のPJ変更で受領確定を拒否したら登録0回。公開要求の送信前後に応じた受領・登録各状態と終了コード、応答喪失・sync_unknown・JSON形式を別々に観測する。
- [ ] T5: 実OpenSSHで配布CLIを通し、利用方法と出力を記す。
      対象: `scripts/smoke_agent_install.py` と計測用B、`docs/agent-reports.md` または現行CLI手順。 [検証の対応](architecture.md#検証の対応)
      依存: T4
      AC: AC1, AC2, AC3, AC4
      点検: crossで扱う。 `smoke_agent_import.py::session_pair`、 `smoke_agent_export.py::report`、 `smoke_agent_install.py::read_history` を再利用する。両エンジンの64KiB境界をまたぐ原文、Claudeの宣言順に64KiBと短い2件のバイト列、既存ID・未登録、CLIの固定出力を観測する。計測Bで、受領の公開受付前切断は再選択後にアーカイブ0・履歴0件、受領公開後喪失は1・0件、履歴配置後喪失は1・1件になることと、各ケースの確定・登録の要求回数を確認する。
