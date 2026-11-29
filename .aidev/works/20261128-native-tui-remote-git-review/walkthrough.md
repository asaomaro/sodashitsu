# レビューガイド: 選択SSH先の通常TUI Git

## 目的と変更

通常端末でCtrl+B、大文字Gを押すと、選択したSSH先のPJの履歴・変更・差分を読み、閉じて同じ有効なrunへ戻る。接続元へ自動で切り替えない。

## 重要な境界

- `crates/tui/src/connection/git.rs:170` 能力を先に確認し、Git専用HTTPだけをscopeと物理接続IDへ固定する。HTTPのdriverとbodyはcallerのfutureが所有し、取消で残さない。
- `crates/tui/src/view/tab/git.rs:469` 成功POST後だけPJとrunを再照合。遠隔の全照合期限は12秒で、照合不能は表示失効。普通の取得失敗は同じ遠隔snapshotを維持する。
- `crates/tui/src/view/tab/git.rs:572` 要求世代、PJ世代、接続epoch/scopeを照合。観測した失効で既表示・保留・選択を消す。閉鎖は要求取消後に同じEndpointへ再接続する。
- `crates/tui/src/view/tab.rs:1131` 対応外Openは通常入力の境界にならない。同一readの他の文字を捨てない。復帰時は既存の投影描画とACKによる入力確定を利用する。

```mermaid
flowchart TD
 A[選択した機器でGitを開く] --> B{Git能力あり}
 B -->|なし| C[案内・通常入力を継続]
 B -->|あり| D[入力停止・scope固定POST]
 D --> E[PJと現在runを照合]
 E --> F[世代一致なら結果を表示]
 F --> G[閉じる・要求取消]
 G --> H[同じEndpointへ再接続]
 H --> I[現在runの投影描画とACK]
 I --> J[通常入力へ復帰]
 F -->|観測した対象失効| K[旧表示と要求を無効化]
```

## 検証と制限

227 unique、4負対照と同保存正例復元、実SSH/実Git/TTY/PTYと外部worktree起動を確認。投影休止中に観測されないrun/PJの往復や連続inode同一性は保証しない。個別認証失効の新しい実SSH実演は行わず、既存scope/leaseと今回の分類・画面単体を組み合わせた。 [全記録](test-result.md)
