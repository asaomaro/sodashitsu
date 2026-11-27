# タスク · Linuxローカルの過去セッションを別ペインで再開する

## 実装方針

[要件](requirements.md)と[設計](design.md)を一つのworkで扱う。受入済みの過去会話のWSと起動処理を使い、画面から同じ会話を別ペインで操作できるようにする。接続・起動・入力所有の境界を独立点検し、タスクごとの検証をローカルコミットに残す。

## 作業順序と依存関係

下の `依存:` に従う。現行の要求・応答・結果不明の扱いを2つの入口で共有する。

## テスト方針

実Git等の別依存を追加せず、固定したLinux配布候補を作業フォルダ外から隔離起動する。生成記録・エンジンfixture、Chromiumと外側・内側の実PTYから、要求と実行の回数、子と元のrun・入力、接続喪失の前後を観測する。 [既存隔離試験](../../../scripts/smoke_agent_history.py) [ブラウザー観測](../../conventions/e2e-observe-browser.md) [負の対照](../../conventions/regression-negative-control.md)

## タスク

- [x] T1: 過去会話の現行WebSocket契約をVueとRust管理クライアントにつなぐ。
      対象: `crates/protocol/src/agent_history.rs`、`crates/server/src/runtime/ws/history.rs`、`crates/management-client/src/lib.rs`、`web/src/client.ts`。根拠 R2〜R4。
      依存: なし
      AC: AC1, AC2, AC3
      点検: 検索語は復号後200 UTF-16単位まで。JSONで1単位が最大6バイトになるため、現行WSの符号化済み要求全体に2 KiBの別枠を適用する。根拠は `crates/protocol/src/agent_history.rs:41`、`crates/server/src/runtime/ws/history.rs:16`、`runtime/ws.rs:1516`。実WSの `runtime/panes/tests/agent_history_ws.rs:55` でエスケープした200単位の受理と201単位の拒否を確認する。1 MiBの一覧応答、現行の種類と完全な記録ID、未送信・拒否・受領不明と旧接続、再開要求が一回であることも独立点検する。
- [ ] T2: 配布Vueに一覧・検索と別ペイン再開を結線する。
      対象: `web/src/components/WorkspaceSession.vue` と履歴の新規コンポーネント、`web/tests`。根拠 R1〜R4。
      依存: T1
      AC: AC1, AC2, AC3, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: 旧検索応答、画面寿命、基準run・PJ・認証の交代と子の確定位置、狭い画面、通常の端末入力とフォーカスを独立点検する。
- [ ] T3: 通常のLinux端末版に一覧・選択と別ペイン再開を結線する。
      対象: `crates/tui/src/view.rs`、`view/tab.rs`、`view/tab/agent_fork.rs` の既存復帰処理、`input.rs`、`connection.rs`。根拠 R1〜R4。
      依存: T1
      AC: AC1, AC2, AC3, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: 保留の開始とキー隔離、元の接続・runの監視、子の再購読、結果不明時の元の端末と通常入力を独立点検する。
- [ ] T4: 固定配布物で過去会話の再開を検証できるようにし、利用手順を記録する。
      対象: `scripts/smoke`、`scripts/smoke_agent_history.py` の隔離fixture、Webと端末版の新規の配布検証、`docs/tui.md` と `docs/server-runtime.md`。根拠 R1〜R5。
      依存: T1, T2, T3
      AC: AC1, AC2, AC3, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: 固定候補で両エンジン・両入口、設定PJと未設定、確定前失効、確定後応答喪失の追加要求と追加起動0、元と子の通常入力を観測する。成功応答受領後かつ子の構成反映前に世代または利用者の選択を変更し、構成復帰後の移動が0であることを確認する。送信後の画面閉鎖では追加起動が0であることを確認する。同じ接続で新検索を始めたときと接続の世代を切り替えたときに、旧一覧の解除と旧行からの再開要求0を確認する。既存の観測で応答受理後の移動失効を外した負の対照を取る。codingで配布スモークを登録し、testの証跡をworkの横断点検と独立最終レビューに渡す。
