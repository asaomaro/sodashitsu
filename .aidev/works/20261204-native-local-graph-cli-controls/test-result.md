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

## 正式な実サーバー結合
コミット済み **a02cd8a7** を既存の別worktreeへ展開し、固定pairと隔離した `./scripts/aidev smoke` を**一回**実行してPASS。外側の隔離・前後照合を含め **5.051秒**。rootと別treeのHEAD一致、製品変更なし、配布SHA一致、root configのbytes/mode復元を確認。既存web/node_modules symlinkは保持した。[結果](evidence/formal.json) [生出力](evidence/formal.log) [呼出し](evidence/formal.py)。

```text
smoke: 20261204-native-local-graph-cli-controls
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --graph-cli
ok graph CLI controls, server revisions, stopped pane, JSON reads, and real PTY input
smoke: pass (exit 0)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

## 受け入れ基準ごとの判定
- AC1: PASS — 実サーバー・実PTYと実CLIでtrigger/supervise/approvalを既定/明示の計6回追加し、実server UUID/端/rule/limit/pausedと各版を同じ管理socketで照合。
- AC2: PASS — 3回のsetで未指定欄保持と明示rule/limit、個別/全体の停止・再開・削除を照合。停止済みterminalからの追加も許容し、show/historyの既存形式を確認した。
- AC3: PASS — 実CLI fixtureで部分指定の曖昧・欠落・appの拒否、種類不適合、明示競合・認証・拒否、変更送信後の切断・妥当な形の誤った効果/版、要求1回、8192-byte本文と100線の応答を確認。無関係なサーバー/配送全体試験は実行していない。
- AC4: PASS — 実main/graph helpと手順の引数・既定・型ごとのflags・結果/終了・停止の意味/結果不明を照合した。
- AC5: 実行部分PASS — 正式実サーバー結合一回で設定操作が私有受信fileへ入力をしていないこと、同じrunへ送った通常入力markerを実PTYで受信したことを確認。T1 R2/cross R2残指摘0。fresh final/strict/履歴保持main統合・pushは後続ゲート。

## 現在の未検証の穴
当work内の実行検証上の穴なし。新しい遠隔の線/agent名/ノード管理、TUIやVueの変更、他OS、資源比較は範囲外。サーバー/domain/輸送loop/保存/配送は不変更なので既受入の配布を再利用。unique Rust32+正式結合1、過去pluginの11PASSは環境切分けとして別記し新機能の件数へ加算しない。

## 着地前の検査
`./scripts/aidev verify --strict` はdeliver承認後exit0/OK。進捗checkと前回JSON比較も同じ固定定義でPASS。既存の受入重み511279/9240、82.58690314660464%、完全45/67、141/225段階を据置き、今回の確認範囲だけnote/evidenceへ同期した。
