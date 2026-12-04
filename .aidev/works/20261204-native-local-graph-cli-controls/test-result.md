# 検証記録: 通常CLIの連携設定

## 実装前の環境切分け（今回の新機能の受入ではない）
前work後に既知のplugin_managed 3失敗を切分けた。旧方式のuser namespaceで11件中8PASS/3FAIL ConfigurationUnsafe。製品sourceと同じCLI/test binaryを変更せず、real UIDと私有HOME/XDG/TMPDIR/空の継承envで実行すると11件全PASS（0.262秒）。

rootの一次コード確認ではprojectの祖先はcurrent uidまたはOS root所有を要求する。user namespaceがOS root所有を65534へ写すための拒否で、製品の安全検査を緩和する必要はない。[UIDと配布識別](evidence/plugin-uid-proof.json)、[失敗の生出力](evidence/plugin-managed-baseline-v1.log)、[同じbinaryの正例](evidence/plugin-managed-real-uid-v1.log)。このlocal-only検査はinert package/private filesと所有する子へのsignalだけで、実サービス・資格・既存stateを扱わない。今後この3件を製品bugとして修正しない。新機能のRust/実CLI/正式結合の件数には加算しない。

## 未検証の穴
当workの新7操作は実装中。正式結合・独立最終・strict・main統合は未完了。

## T1 root事前読解
Terra著者は製品codeと小さいunitを準備後STOP、実CLI fixtureを別途準備中。rootは実行前にcall_with_startのOption返却を明示処理し、kind省略のtrigger既定・静的flag値の送信前検査・接続設定エラー終了2を補った。共有輸送loopは不変更。新機能の実行検証はまだ行っていない。

## T1 初回限定検証
共有management-clientの21件はPASS。CLIは新child関数2個の可視性がmainから不足してコンパイルで停止した（E0603）。rootはこの2関数だけcrate内へ公開した。通過済みで不変更の共有client21件は再実行せず、CLIだけ再検証する。[初回の生出力](evidence/tests-v1.log)。

```text
error[E0603]: function `matches` is private
   --> crates/sodactl/src/main.rs:184:30
error[E0603]: function `run` is private
   --> crates/sodactl/src/main.rs:185:38
error: could not compile `sodactl` (bin "sodactl" test) due to 2 previous errors
```

## T1 限定検証の完了
- 共有management-client **21件PASS**（初回に通過した分を再実行していない）。
- `cargo test --release --locked -p sodactl --bin sodactl graph_reads::` **7件PASS**（2新規+5既存）、`--test graph_control_cli` **4件PASS**。CLI再compile込み45.296秒。[結果](evidence/tests-v2.json) [生ログ](evidence/tests-v2.log)。当workはunique Rust **32件**、過去のplugin 11件は別の環境切分けとして加算しない。
- 同じ実CLIで7操作/3種類/既定/編集保持、全pane内prefix曖昧・不在・不適合、明示競合/認証・拒否、送信後切断・対象と版の不一致、更新1回、8192-byte本文と既定512ノード超の100線応答を確認した。共有輸送loopやサーバー/domain/Vue/保存は変更していない。
- `cargo fmt -- --check` exit0、独立T1 R2指摘0。正式実サーバー結合はT2/test工程で一回行う。新機能の全guardを外す変異試験を追加していない。

T2はroot全文読解・Python ASTとshell syntax確認。実main/graph helpはexit0で新操作掲載を確認した。固定配布pairは[一度だけ記録する識別](evidence/candidate.json)を参照。正式runtimeはまだ実行していない。
