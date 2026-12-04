# レビューガイド: 通常CLI・TUIのローカルPJ作業

## 目的と利用経路

通常ログインからworkspaceの管理、PJ設定、ファイル探索と既存UTF-8の編集・一回保存・結果照会、Gitの四読取りを完了する。通常TUIはCtrl+B wから入り、表示とACKを確認した元の実行へ戻る。会話の固定・遠隔書込み・他OSは今回の受入に含まない。

## 責務と結果の寿命

- `crates/apps/src/project_reply.rs` はcatalogとjournalのstrict parse、有限error、成功revisionの抽出を共有する。
- `crates/sodactl/src/workspace.rs` と配下は通常sessionのCLI。file save/statusは既読document IDのみであり、担当ペインのwork権限へ切り替えない。
- `crates/tui/src/view/tab/local_workspace/files.rs` はcancellable readと一回のmutationを分離する。`Signals` のpersistent draft/記録とpending jobsはoverlay更新をまたぐ。`SaveRecord::accept` は元記録を更新し、全owner・文書/lease・編集revision・全文hashが一致する場合だけdirtyを解除する。
- `project.rs::ProjectRecord` は自己PJ変更の最初の希望generationだけを候補へ固定する。後続遷移/失効で退役し、成功journalと最新catalogのrevisionが等しい場合だけ画面へ採用する。journalのuncertainは実IOの終端と限らず、同ID照会を保持する。
- `local_workspace.rs` は読取りの世代、入力境界、UI、復帰を結線する。confirmed run lossは通信Unknownと別の型。旧画面/draft権限と採用候補を退役させても送出済み記録を失わない。
- `editor.rs` / `render.rs` は原文と安全な表示を分離する。CRLF/LF/TAB/Unicodeを保存時に正規化しない。

```mermaid
flowchart LR
  A[通常sessionと明示workspace] --> B[PJと元runを照合]
  B --> C[scopeと文書IDを取得]
  C --> D[原文と編集を保持]
  D --> E[一回だけ保存を送信]
  E --> F[元IDの記録を更新]
  F --> G[同IDで手動status]
  G --> H[現ownerと版が一致する時だけdirty解除]
```

## 検証と制限

単体・実負対照・同保存正例、通常両入口/CLI38コマンド、遅延・応答喪失・PJ ABA・物理切断・run交代・狭幅と分割Unicodeを照合する。正式スモークはコミット済み別worktreeと固定normal pairを用い、source/runtime/binary/HEADの前後一致とroot設定のexact復元を記録する。

既存Vue24件、通常TUI Git/質問、通常送信の正例を確認済み。SSHの256MiB転送境界は新旧受入済みpairが同じ既存fixtureで時間切れとなり、今回の受入証拠に含めない。OS/遠隔/固定表示の対象外を台帳へ先取り加算しない。
