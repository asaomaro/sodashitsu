# タスク · Vueで現在の会話を要約する

安全と状態に関わるT1、T2、T3は個別に独立点検する。T4は全体の横断点検に含める。各タスクの実装と検証をローカル履歴に残す。

- [x] T1 · 現在の会話の購読と要約要求の取消を管理WSに追加する。
      対象: `crates/protocol/src/agent_summary.rs`、`crates/server/src/runtime/ws.rs`、`crates/server/src/runtime/ws/conversation.rs`、`crates/server/src/runtime/panes/tests/`
      依存: なし
      AC: AC1, AC3, AC-I2
      既存のBindingScopeから現行報告を確認し、接続・認証・報告の失効を監視する。正式な購読だけを置換し、旧IDの解除は新規購読に届かない。同じ接続が開始した現行要求だけを取り消し、実子孫と枠を既存経路で回収する。通常管理WSと実ブリッジで、誤ったrun、未報告、報告交代、旧IDと別WSからの取消、実子プロセスを観測する。[調査 F2・F3](research.md)
      旧購読の解除後も、新しい購読が報告交代の通知を受けることを確認する。別WSからの取消では元の実子が生存し、元WSから取り消した後は実子孫が終了し枠が戻ることを確認する。
- [ ] T2 · 現在の機器から要約用のモデル候補を取得する。
      対象: `crates/server/src/runtime/agent_summary/`、`crates/server/src/runtime/ws/`、`crates/protocol/src/agent_summary.rs`
      依存: T1
      AC: AC2, AC3
      固定参照のClaude初期化、Codex既存ソケットとキャッシュの読み取りで、候補の出所と推論値を返す。実行と別の枠、出力と期限、所有者、隠し候補の検査を行う。プロンプトと会話作成が0件であることをフィクスチャで観測する。対象機器以外の保存キャッシュと旧接続の送出を拒否する。[調査 F4](research.md)
      Claude初期化のフィクスチャは `cli` と返された推論値を観測する。Codexのソケットが使えない時は、現行機器の正常なファイルだけを `local-cache` として表示する。別機器のキャッシュを使わず、上限超過、期限切れ、所有者不一致を取得失敗として識別する。
- [ ] T3 · Vueから購読、キャッシュ、要約生成、設定、取消を行う。
      対象: `web/src/{client.ts,protocol.ts,components/WorkspaceSession.vue}`、会話要約の状態とVueダイアログ、`web/tests/client.test.ts`
      依存: T1, T2
      AC: AC1, AC2, AC3, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      通常送信列の受付と生成待機を分け、長い生成中に端末とpingを許す。対象の購読世代、接続、機器、候補取得を相関させる。要約をテキストで表示し、初回・差分・再作成、失敗時の旧本文、古さ、部分、取消、キーボード・フォーカスを扱う。疑似WSで遅れた結果、世代変更、150秒と最後の回収の境界を確認する。[調査 F1–F4](research.md)
      仮想時刻で150秒の表示と取消を観測し、元応答が来る時と来ない時を分ける。後者は5秒後の元WS終了と保留IDの回収まで観測する。
- [ ] T4 · 配布Vueと実OpenSSHで要約パネルの操作を受け入れる。
      対象: `web/tests/` のChromiumシナリオ、`scripts/smoke_agent_conversation.py`、`scripts/smoke`
      依存: T1, T2, T3
      AC: AC1, AC2, AC3, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      異なるA/B会話の原文、キャッシュ、CLI出力と実子孫を観測し、要約の開閉、取消、入力と保存の分離を実リンクで検証する。Tab、Escape、復帰とclipboardをブラウザー上で操作する。クリーンな外部worktreeで固定候補を起動し、既存の会話スモークも再実行する。[設計](design.md)
      開いただけのCLI起動0件を確認する。初回と再作成の全文、追記差分の新規行と前回本文を別々に照合する。ダイアログのキー・ペースト・ホイールが端末に流れないことを端末の実出力で観測する。
