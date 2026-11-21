# タスク · 受け取った会話の標準履歴登録

## 実装方針

固定TypeScript版が選ぶ履歴ルート、会話ID、cwdと引数を実装の根拠にする。アンカーに挙げた現行の共通マニフェスト、記録の検査、物理PJ、実I/Oと接続の公開境界を共有し、各差分の動作確認・独立点検の後にローカルへコミットする。

## タスク

- [x] T1: 受領済み記録の登録要求と結果・案内付きargvの型を追加する。
      対象: `crates/protocol/src/agent_transfer.rs` と `agent_transfer/tests.rs`。 [既存の契約](research.md#固定typescript版の実装と試験入力)
      依存: なし
      AC: AC1, AC2, AC3
      点検: プロトコルを独立点検。元の書き出しマニフェストをそのまま入力し、ID、量、digest、不正な追加キーを検証する。案内付きの固定argvで空白入りPJ・案内・会話IDが独立した引数に収まること、未登録時はパスとargvがnullになることを確かめる。
- [x] T2: 固定した受領原文の検証とcwdの有界な一行ずつの変換を行う。
      対象: `crates/agent-usage/src/source/export.rs` の `Transcript/scan`、新規の履歴変換処理。 [原文検証と出力境界](design.md#振る舞いの詳細)
      依存: T1
      AC: AC1, AC3
      点検: 原文・効果を独立点検。Claude「task」、Codex「remote task」、 `session_meta` と `turn_context` でcwdを確認する。元のSHA-256・サイズ・種類・IDの異常、64KiBのUTF-8境界、出力の64MiB上限、書換え対象外のフィールド、確定していない末尾を個別に観測する。
- [x] T3: エンジン別履歴パスと履歴全体の不在確認を追加する。
      対象: `crates/agent-usage/src/source.rs` のルート、新規の履歴領域、 `crates/persist/src/file/directory.rs::names`。 [探索と名前](design.md#振る舞いの詳細)
      依存: T1
      AC: AC1, AC3
      点検: ファイル範囲と上限を独立点検。既定／設定Claudeと過去・保管Codex、大小文字、打切り、不在の確証不能、列挙中の同一性とディレクトリーの変更、ライブなリンクを別々に検査する。UTC日付を固定し、空白・非ASCII・不正環境値・200バイトちょうどと201バイトで受理・拒否を観測する。既存パスのスキャンをアーカイブからのリンク拒否と区別する。
- [x] T4: エンジン履歴を非上書きで配置できるストリーム準備と公開受付を用意する。
      対象: `crates/persist/src/{atomic.rs,atomic/directory.rs,operation.rs}`、 `runtime/work_binding/memory/directory.rs` と新規の標準履歴登録実装。 [物理公開](architecture.md#状態競合)
      依存: T2, T3
      AC: AC1, AC3, AC4
      点検: 保存と所有を独立点検。引数の書換え済み内容と現行PJ・元記録を確認する。受付後に履歴ルートと親・準備名をそれぞれ交換したときの未配置、最初の不在判定の後に別の履歴パスで同じIDが生じた場合の再探索による未登録、先行ファイル保持、親同期だけ失敗したときの公開効果を実ファイルで観測する。
- [x] T5: 共有枠・接続・現行PJと通常/選択BのWSに結線する。
      対象: `runtime/work_transfer.rs` と `runtime/ws/{transfer.rs,../ws.rs}`、既存の `agent_resume` と実WS/PTY fixture。 [接続と登録の境界](architecture.md#実行経路)
      依存: T4
      AC: AC1, AC2, AC3, AC4
      点検: 権限と競合を独立点検。異なるPJから同じIDを要求しエンジン履歴全体で一件、公開受付前の接続失効と未配置、公開受付後の応答喪失と物理I/O回収まで戻らない共有枠・登録排他、案内付きの配列、登録後のrun不変、独立した実PTYの再開を確認する。配置後に結果不明と既存履歴の照合を分ける。
- [x] T6: 隔離実OpenSSHと配布版で全経路を確かめ、API手順を記載する。
      対象: `scripts/smoke_agent_import.py` と既存の `agent_resume` スモーク、 `docs/agent-reports.md`、 `test-result.md`。
      依存: T5
      AC: AC1, AC2, AC3, AC4
      点検: crossで扱う。別作業ツリーからreleaseを作り、Aの履歴維持、Bの両エンジンに一件ずつ作る正常系、受付前の実Peerの切断、独立したPJ変更、配置後に完了応答を失っても、再選択したBの履歴で会話IDとPJが一致する一件を確認する。受付前の切断では新規履歴が無く受領アーカイブが残ることを別に観測する。

- [x] T7: 同じタイムスタンプ内の履歴名の変化を不在の再確認で検出する。
      対象: `crates/agent-usage/src/source/native_history.rs` と実ファイル試験。
      依存: T3, T6
      AC: AC3, AC4
      点検: 履歴名の追加、件数・statが一致する名前の交換、同名のファイルからディレクトリー・リンクへの交換を個別に観測する。最初の列挙の件数・時間・名前の証拠の範囲を守り、再列挙に適用する。

- [x] T8: 変換後のCodexの先頭行を実際の標準履歴の読取り条件で検証する。
      対象: agent-usageの書換え、標準履歴登録、実WSと原文のテスト。
      依存: T2, T4
      AC: AC1, AC2, AC3
      点検: 元の先頭行はエンジン読取り可能とし、変換後が64KiBの境界を越える場合にはアーカイブだけが残る。境界ちょうどと原文の保持を確認する。

- [ ] T9: 設定PJの全パスをリンク非追跡で固定し、生成前と公開前に確認する。
      対象: persistの正確名、workspace-filesのPJポリシー、work_bindingの物理PJと登録WS。
      依存: T4, T5
      AC: AC1, AC3, AC4
      点検: 設定済みPJの末尾と途中のリンクを実ファイルで検証し、公開受付後に同じ物理PJへ向くリンクへ交換した場合も未公開を確認する。

- [ ] T10: 履歴だけが書込み不可のとき、受領アーカイブを使える応答にする。
      対象: 標準履歴登録のストリーム準備のエラー、配置前の実権限を使った試験。
      依存: T4, T8, T9
      AC: AC1, AC3, AC4
      点検: 読取り可能だが書き込めない履歴設定で、未登録の状態と受領場所、アーカイブの原文を照合する。
