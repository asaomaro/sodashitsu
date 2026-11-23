# タスク · ローカル連携の発火判定

- [x] T1。現在の線から判定対象の型を取得し、単一線の完了・承認継続・待機・抑止を実装する。呼出し側のrun UUID、エージェントUUID、単調時刻、完了・承認番号、実行回数をfixtureから渡し、初回・古い番号・世代交代・1秒・30分・抑止の判定を確認する。独立点検対象。
      対象は `crates/domain/src/graph_links{.rs,/trigger.rs}` と関連テスト。[固定元の状態機械](research.md#a1--固定したtypescriptの状態機械)
      依存: なし
      AC: AC1, AC2, AC3
- [ ] T2。T1で読める型からトリガ設定を選び、呼出し側が渡した画面末尾と配送の上限から制御列を除いた文面を組み立てる。末尾の行・空と出力無効・複数挿入・バイト境界を検証する。画面取得やPTY入出力はここに含めない。独立点検対象。
      対象は `crates/domain/src/graph_links/message.rs` と関連テスト。[固定元の文面](research.md#a2--固定した文面)
      依存: T1
      AC: AC4
- [ ] T3。通常の `Document::parse` から現在の設定を取得し、送り元と先の固定観測を渡して候補の種類・世代・最大待機時間を照合する。選んだ行から組み立てた文字列・UTF-8バイト数・空文面のエラーを確認する。`cargo test --locked -p sodashitsu-domain` と、独立チェックアウトで同じコマンドを実行する `aidev smoke` の出力を `test-result.md` に記録する。
      対象は `crates/domain/tests/graph_trigger_rules.rs` と検証記録。[現在のドメイン](research.md#a3--現行のドメインと配送)
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4
