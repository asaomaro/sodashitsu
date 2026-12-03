# レビューガイド: Linuxの外見とCORE音声のネイティブ設定

## 変更概要と目的

通常の `soda-desktop-assistant settings` から外見・ローカル音声を選び、草稿で試し聞きし、明示保存した値を次の通常窓へ適用する。新規利用者向けの現行Rust設定で、旧TSの移行・互換経路は作らない。[仕様](design.md) [利用手順](../../../docs/desktop-assistant.md)

## 重要ポイント

- 保存は文書全体CAS。URL・外見・音声の別項目でも他窓を黙って上書きしない。受付後の編集は項目の世代で保持し、競合/不明結果は明示再読込みで照合する。
- 保存と音声は独立した所有者を持つ。閉鎖では窓を隠して新規操作を閉じ、受付済み保存の確定と音声の回収を待ってGTKを終了する。
- 音声の終了receiptはID/世代が一致するACKまで保持する。閉じたwatchでも最後の結果を読み、古い世代は表示せずACKして所有を解放する。watch参照のclone/解放をACKより前に行う。[D9](decisions.md#d9-音声処理の終了結果を受領確認まで保持する)
- 話者取得と試聴だけがPython/CLIを起動する。共有するのはプロファイルと話者契約で、設定窓と新着告知の実行所有は混ぜない。GTKにserverをリンクしない。
- CLIは指定した外見項目だけ保存値に優先する。明示の音声プロファイルは保存した話者上書きと一組で置き換える。既存窓は起動時の値を継続する。

## 処理フロー

```mermaid
flowchart LR
  UI["GTK: 草稿と世代"] -->|"明示保存のsnapshot"| Store["全設定のCAS保存"]
  Store --> File["desktop.json"]
  Store -->|"結果と受付時の世代"| UI
  File -->|"次の起動: CLI指定が優先"| Window["静的・連動立ち絵 / リマインダー"]
  UI -->|"一覧取得・固定文の試聴"| Owner["音声所有者: 1操作"]
  Owner --> CLI["同梱soda voice"]
  CLI --> Python["既存Python CORE"]
  CLI --> ALSA["aplay"]
  Owner -->|"終了receipt"| UI
  UI -->|"同じIDと世代のACK"| Owner
```

## 主要な変更箇所

- [preferences.rs:194](../../../crates/desktop-assistant/src/preferences.rs#L194) — 現行形式の読込み、全項目の比較保存、置換済み/不明の区別。
- [draft.rs:216](../../../crates/desktop-assistant/src/linux/settings_window/draft.rs#L216) — 保存後の編集保持と、保持再読込みでの同一項目の競合。
- [settings_voice.rs:211](../../../crates/desktop-assistant/src/settings_voice.rs#L211) — 開始枠・世代失効・ACKとCLI回収の所有。
- [settings_window.rs:584](../../../crates/desktop-assistant/src/linux/settings_window.rs#L584) — 保存結果の適用、閉鎖の待機、終了receiptの消費。
- [voice/mod.rs:205](../../../crates/server/src/runtime/voice/mod.rs#L205) — 要求IDとleaseを伴う有界の話者照会。CLIとdesktopは共通の投影済み話者型を使う。
- [main.rs:50](../../../crates/desktop-assistant/src/main.rs#L50) — 起動時の保存値解決。外見カタログと音声プロファイルは共通部品へ集約した。

## 検証と限界

85件の関連Rust試験、通常3成果物のコミット済み外部worktreeでのaidev smoke 3入口、旧通常版の実画面負対照と同じ修正版再実行、crossとfresh独立最終レビューを通過した。[全結果](test-result.md) [点検](review.md)

実GTK・WM・会話/PTYと、実CORE 0.17.1 CPU・実aplayの私有ALSA出力で確認した。物理音声出力や他OSの受入ではない。COREの途中停止はPython起動後/再生前の観測と、合成要求を保留する制御試験を分ける。ネイティブ選択の特定GTK警告は最小GTKだけでも再現し、試験側だけで狭く照合・記録する。本体では抑止していない。[D11](decisions.md#d11-最小gtkでも再現した特定の警告を受入試験で区別する)

テーマ・トレイ・窓レイヤー等の設定は残る。設定全体を受入済みとせず、今回の外見とローカルCOREの根拠を親台帳へ追加する。
