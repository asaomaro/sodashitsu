# レビューガイド: current PJファイルfamily

## 目的 / 変更概要
明示したPJの一覧・名前/文字列検索・UTF-8閲覧/編集/一回保存を、新規利用向けのRust server/current Vueへ接続する。利用者はdirty入力を保持して競合・不確定結果を確認できる。旧Node版の初回引継ぎ/互換wire/設定readerは追加しない。

## 境界と確認点
| 境界 | 信頼 / 所有 |
|---|---|
| persist → file Core | private0600/安全なparent既定を維持し明示project policyだけ追加。pinned parent・singlelink・metadata/hash・modeを再検査。ticketは非Deserialize、text/FD/認証を持たない |
| Core → actual service | CallerGrant/Source PJ-only epochが作用権限を持つ。scope/document IDは認証の代用品にせず、scope失効後も同ownerの既知statusは確認できる |
| service → Context IO | queue8/active2/write1、readonly deadline/soft cutoff、doc一回消費。accepted IOとnamespace leaseはobserver取消で捨てず実settlementまで保持する |
| commit → receipt | 最終current predicateとrenameを分け、state/effect/cleanup/unknownを丸めない。lookupはwriteを再実行しない |
| HTTP → Vue | exact DTO/byte budget/実SHA/connection世代、finite readonlyjob＋latestintent、draftとknownresult、current read adoption/dirty/IME/focus/PTY境界 |

```mermaid
flowchart LR
 A[actual session / current PJ] --> B[finite broker / once journal]
 B --> C[Context / pinned Core FS]
 C --> D[actual effect and cleanup]
 D --> B
 B --> E[current HTTP DTO]
 E --> F[Vue draft / manual status]
 F --> A
```

## 変更を読む場所
`crates/persist/src/{file,atomic}.rs`、`crates/workspace-files`、`crates/server/src/runtime/{caller,files,http/files}.rs`、`runtime/panes/source/workspaces.rs`、`web/src/{files,file-client,file-operations}.ts`と`WorkspaceFiles.vue/App.vue`。子別の詳しい確認点は各walkthrough/test-resultを参照。

## 検証 / 制約
子の単独証拠に加えて全子後の実FS/Source/API/servedVue2caseを検証。無関係なworkspace変更でもPJticket/editorfocus/terminalidentityを保持し、通常native restartではPJ/UUIDを維持しながら旧scope/status/saveから新たな保存を起こさない。実clipboardとHTTPabort/競合/manualstatusも通る。

重複除外813 case、logical negatives113、binary3scenario（別単位）。committed92d907dの独立targetで恒久--files（Rust78＋binary＋browser24）とproduction HTTP/WS/TLSを成功し、設定をexact復元。子の不変更suiteを理由なく全再実行していない。

最終検査→renameの完全CAS、ACL/xattrs/電源断保証、same-user sandboxは保証しない。Git/remote/operator/task.prompt/desktop/CLI-TUI/残Vue、otherOS正式受入/正式性能/配布更新は上位へ継続する。
