# テスト結果: 通常TUIの同一タブ配置調整

## 状態

T1は35 unique成功、失敗／ignored0、実負対照1件と独立taskcheck R1指摘0件を確認した。T2/T3は未実装で、work全体は未受入。コンパイル診断と再実行を合格件数へ加算しない。

## 実行したもの

- `cargo test --release --locked -p sodashitsu-domain --test operations`: 9 passed / 0 failed / 0 ignored。
- protocol release libの `local_tui::tests::`: 7 passed / 0 failed / 0 ignored。
- 最初のdomain/protocol/server release check: 失敗。hubの新moduleに既存と同じpath属性が不足していた。rootが1行補い、同じrelease checkの再診断は成功（41.99秒）。初稿の型確認であり、追加の意味検証はこれから。

- server release lib no-run: 成功、601.93秒。固定保存した同一binaryで新しいprivate flow1、既存private bridge11、旧pane proof／保護4、既存の適用後error分類1が成功（計17）。呼出はuser/mount/pid/netを隔離し、loopbackを上げたfixture内。
- server固定binary SHA256: `f29943fae35628c41be307fec23610e214631bc05c19f0c25fe0b9c7d9cb4e6e`。Rust/Cargo inputs1219件のmanifest SHA256 `61a53374ae555455088b7d3859e128d4f509cff94d1827925ef1bc9a22d936d6`。private `positive-t1-preparation-v4/server-tests.json` と実行log/jsonに記録。これは追加境界試験前の候補で、最終候補ではない。

## 失敗の証跡

初稿のコンパイル診断。実変異の負対照ではない。生のJSONログとexit101はprivate `t1-preparation-check-v2.log/json` に保存しており、実際の診断は以下。

```text
$ cargo check --release --locked -p sodashitsu-domain -p sodashitsu-protocol --features sodashitsu-protocol/json -p sodashitsu-server --message-format=json
error[E0583]: file not found for module `pane_arrangement`
  --> crates/server/src/runtime/panes/hub.rs:14:1
   |
14 | mod pane_arrangement;
   | ^^^^^^^^^^^^^^^^^^^^^
   |
   = help: to create the module `pane_arrangement`, create file "crates/server/src/runtime/panes/hub/pane_arrangement.rs" or "crates/server/src/runtime/panes/hub/pane_arrangement/mod.rs"
   = note: if there is a `mod pane_arrangement` elsewhere in the crate already, import it with `use crate::...` instead

error[E0599]: no method named `arrange_terminal_pane` found for mutable reference `&mut hub::State` in the current scope
    --> crates/server/src/runtime/panes/hub.rs:1739:22
     |
1739 |                 self.arrange_terminal_pane(request, grant).await
     |                      ^^^^^^^^^^^^^^^^^^^^^
     |
help: there is a method `manage_terminal_pane` with a similar name
     |
1739 -                 self.arrange_terminal_pane(request, grant).await
1739 +                 self.manage_terminal_pane(request, grant).await
     |

exit: 101
```

## 起動確認（smoke）

未実施。

## 未検証の穴

T2/T3の検証が未完了。現時点では新しいTUI利用経路を受入済みとしない。

## T1ドメイン最終候補と実負対照

追加した四辺の順序・軸・比率・第三葉、全木のswapと正確なpublic Edit拒否要求を含む固定domain binaryで9件成功。SHA256 `c1ee39d53a265e0a6a8a18e6c7a8ff82a33efd7a1467d9a040eb393a9332ef8e`。再実行をuniqueへ加算しない。

SwapPanesのskip_deserializingだけを実際に外して同じrelease targetでビルドしたところ、公開Editのガードのassertionが意図どおり失敗した（ビルド0／試験101）。ソースをwriteで復元し、実cmp0、SHA256・mode一致、1219件の全manifest一致を確認。次の変異前に同じ保存正例の9件が再成功した。[実行証明](evidence/negative-private-swap.json)。mutable targetのdomain test cacheは変異版なので、正例には固定保存版を使う。

```text
$ <isolated candidate domain-mutant> arrangement_preserves_leaves_and_reserves_distinct_split_ids --exact --test-threads=1

running 1 test
test arrangement_preserves_leaves_and_reserves_distinct_split_ids ... FAILED

failures:

---- arrangement_preserves_leaves_and_reserves_distinct_split_ids stdout ----

thread 'arrangement_preserves_leaves_and_reserves_distinct_split_ids' (1508591) panicked at crates/domain/tests/operations.rs:667:9:
assertion failed: serde_json::from_value::<Edit>(value).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    arrangement_preserves_leaves_and_reserves_distinct_split_ids

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 8 filtered out; finished in 0.00s

```

## T1最終サーバー候補の実行と受入

final release no-runは379.65秒で成功。固定server SHA256 `305499440cbd9b9e64114183a935012e597bdffa55fe86f582258db55aa3d563`、1219入力のmanifest SHA256 `d2ce0d70972f3f342ba127f5ab02a12ab22c8c5ef0919bba130c07f36074425f`。追加した実HTTPflowとactor2試験は同じ固定binaryで3 passed / 0 failed / 0 ignored。

実HTTPflowでは本文128 KiBちょうど／超過、同じUUIDの非表示run交代をPrepare前とApply前、保存pauseに入った後のHTTP切断と候補WS照合、実保存、置換相手PIDだけの回収、停止選択＋可視liveでの適用と候補Verifyを確認した。別grantと改竄plan、再適用、ラベル／focus競合、no_changeも含む。actor試験はview保護、64件の16 KiB原文から制御文字除去・UTF-8境界と最大エスケープの256-byte表示名、応答128 KiB内を確認した。64件のunit fixtureは表示用Peer/Replyの予算であり、実TTYで64件を選ぶ試験はT3に残る。

件数はdomain9＋protocol7＋server新3＋既存bridge11＋既存proof4＋既存error分類1＝35 unique。protocolの57入力はv4以後不変。v4の既存16ケースは再実行せず、v7との変更を全Rust/Cargo manifestで照合した。actorの製品コードは既存v4のhashと完全一致（cfg(test)部分のみ追加）、共有observerの差分は未使用mut除去のみ。v4とv7の試験を一つの候補で全実行したとは主張しない。[実行・再利用範囲と固定binaryの証明](evidence/t1-verification.json)。

T1独立点検はCHECK: ok / FINDINGS: 0、fmt checkも成功。T1を受け入れ、T2/T3と結合・正式スモーク・fresh finalは引き続き実施する。
