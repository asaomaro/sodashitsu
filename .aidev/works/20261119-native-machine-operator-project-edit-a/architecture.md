# 構造設計 — 操作元から接続先の既存ファイルを編集する

1. `sodactl work file` は編集引数と標準入力を検証し、Aの実ペイン内ソケットで操作別の文書を交換する。CLIとソケットの両側で、`workspace-files` の文書型と検証を共有する。
2. Aのペイン内ソケットはローカルピア、現行run、起動確定を検証してから操作の本文を受け取る。固定作業先のAccessが他のファイル操作と処理枠を共有する。編集の認証を通常のローカルペインや公開APIへ追加しない。
3. AのRelayは現行runを閉じる同期ゲートと保持ログインを使い、型で限定したBの編集三操作を端末Actor専用チャネルへ送る。Relay自身が要求の終結とチャネルの回収を所有し、書き込みを再送しない。
4. Bは編集票と物理書き込みを所有し、送った本文に対応する結果を返す。AとCLIはRequest/Replyの相関を検証し、受付、状態、応答喪失を利用者に伝える。
5. 送信前に拒否した場合は物理効果なしと扱える。送信後に応答が失われた場合、Aが確認できる効果は不明。CLIが保存行を出した後にAとの接続で失敗した場合も、Bへの到達を確認できないため同じ票の状態を照会する。

```mermaid
flowchart LR
  CLI["sodactl"] --> Unix["Aのペイン内ソケット"]
  Unix --> Run["現行run・引受・共通2枠"]
  Run --> Relay["AのRelay・物理送信判定"]
  Relay --> Channel["システムOpenSSH・端末Actor専用チャネル"]
  Channel --> Store["Bの票・固定ファイル・結果"]
```

- [現行ソケット](../../../crates/server/src/runtime/pane_invocation.rs)と[作業先Access](../../../crates/server/src/runtime/operator_requests/project_read.rs)で、ペイン資格と物理経路を確認する。
- [既存Relay](../../../crates/server/src/runtime/machines/proxy.rs)が物理データ送信の判定とチャネル退役を所有する。
- [Bの受け入れ済み契約](../20261119-native-machine-operator-project-edit-b/design.md)で、保存の一回性と終結後の結果を保持する。
- [操作と受け入れ基準](design.md)の通り、CLIは読み取り結果、受付状態、終結結果を返す。
