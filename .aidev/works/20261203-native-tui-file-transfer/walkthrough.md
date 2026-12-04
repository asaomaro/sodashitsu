# レビューガイド：通常TUIのファイル送信

## 目的と操作

Linuxの通常sodaで現在のlocal/登録SSH端末を選び、Ctrl+B fで絶対パスを追加・検査し、新しい単独yで確定する。保存確認済みの完全な先頭パス列を引用して一度だけ貼り、同じrunの通常入力へ戻る。Enterは追加しない。

## 所有と境界

- `crates/tui/src/file_source.rs:461` のretireは読取子とpipeの回収。TUI起動全体の一枠は実waitまで保持する。正常EOFを転送束の失効とは扱わず、後着する保存やcommit応答を待つ。
- `crates/tui/src/connection/dropped_file.rs:242` のFileLaneがWS相関を所有し、最大4chunkと一度のcommitを扱う。取消IDは返信または物理socket終了まで退役させる。localは既存HTTP認可・保管へ有限bodyを渡す。
- `crates/tui/src/view/tab/file_transfer.rs:1025` の予約から、既存入力列へ8192bytesのjobを挟む。現在のrealm/epoch/scope/pane/runと最新paint/ACK、期限と未処理入力を確認し、包みを含めて収まる完全な先頭列だけを一回送る。後続キーは有効な同ownerだけへ戻す。
- `crates/tui/src/view/tab/file_transfer.rs:966` のsealは旧source・通信・入力の権限を失効させる。表示専用結果と終了報告は残し、元の終了コード・TTY復元を維持する。詳細は`:670`のsame_target判定で元の所有者に限定する。

## 処理フロー

```mermaid
flowchart LR
  A[最新描画とACK] --> B[選択・検査]
  B --> C[新しい単独y]
  C --> D[20秒期限と入力予約]
  D --> E[有限読取・保存]
  E --> F[保存確認済みの先頭列]
  F --> G[一回の貼付とACK]
  G --> H[結果・同runの通常入力]
  D --> I[取消・失効・期限]
  E --> I
  I --> J[旧権限破棄・結果報告・回収]
```

## 検証と制限

350件のRust検証、通常両入口と実PTY/OpenSSHクライアント・隔離対向、local/SSH256MiB、権限拒否、入力予算、11状態ケースを確認した。旧通常の実失敗、修正だけを外す各負対照、同一保存正例の再通過をtest-result.mdに残す。コミット8149356fの別worktreeと固定normal-v9で正式aidev smokeが成功し、source1865/runtime476/binaries/HEADを前後照合した。

非Linux、固定pane/tab/graph内窓、ディレクトリ、ダウンロード、新規SSH登録は対象外。Waylandは今回の関連回帰で再試験していない。転送の単回所要時間を一般性能保証として扱わない。
