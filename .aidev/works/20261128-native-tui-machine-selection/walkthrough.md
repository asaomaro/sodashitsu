# レビューガイド: 通常TUIの接続先選択

Linuxの通常 `soda` から `Ctrl+B m` で登録SSH先を選び、同じ端末で作業し、手元へ戻れる。新規登録やSSHの実装は既存の管理経路を使う。

```mermaid
flowchart LR
  A[手元Aのprivate Unix資格] --> C[機器一覧とscope]
  C --> B[BのWSとHTTPを同じ物理接続へ束縛]
  B --> R[realmと全pane/runを確認]
  R --> P[新規投影・描画・ACK]
  P --> I[現行runへの入力]
  I --> S[一覧・切断・取消]
  S --> R
```

- `crates/tui/src/connection/machine.rs:20`: realm・scopeと物理bindingを分離し、owned HTTPのdriver/bodyは同じfutureが所有する。remoteの従来private HTTPは接続前に拒否する。
- `crates/tui/src/view/tab/machine.rs:60`: 一覧前のLive/Disconnectedを保持する。TransportだけならLiveの復帰証明を再検査し、資格失効や入力結果不明は元の理由を維持する。
- `crates/tui/src/view/tab/machine.rs:150`: 投影とACKが整ってから入力を再開する。切替の旧キー・clipboard・画像・補助状態は持ち越さない。
- `crates/tui/src/input.rs:258`: 部分UTF8と貼付けの終端を越えて旧入力が次の画面へ漏れないようdecoderの境界を保つ。
- `crates/server/src/bin/soda.rs:339`: 正常退出後の対話TTYへの汎用メッセージを抑止し、復元したcallerを上書きしない。非TTYの診断は実測で保持を確認した。

190件の主計数、二つの変異負対照、旧v7での取消復旧の再現、別worktreeの起動とconfig復元はtest-resultを参照。実SSHはOpenSSH client→Paramiko転送→実bridge。private leaseのGUI単独失効、他OS、遠隔の全補助操作、本文scrollback、正式資源比較は今回の証明範囲に含めない。
