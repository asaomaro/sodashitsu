# テスト結果: 通常TUIの同一タブ配置調整

## 状態

T1は35 unique成功、T2は112 unique成功、失敗／ignored0。T1/T2合わせて実負対照4件、独立taskcheckはT1 R1とT2 R1/R2指摘0件を確認した。T3は実TTY12シナリオと既存8利用経路が成功し、cross指摘0と正式スモークを確認し、fresh final R1も指摘0件で通過した。着地前strict検査も成功し、工程記録をコミットしてmainへ統合する。コンパイル診断と再実行を合格件数へ加算しない。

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

コミット `1fbe1bbc` を外部worktree `/workspaces/sodashiitsu-rust-smoke-pane-arrangement` へ固定し、Rust/Cargo全1221入力の一致と製品SHAを確認して実行。新規12 namedシナリオが成功。rootのsmokeCommandsは今回の入口だけへ一時選択し、完了後に実cmp・SHA・modeで完全復元した。ビルドやNode依存導入は行っていない。[実行証明](evidence/formal-smoke.json)。

```text
smoke: 20261129-native-tui-pane-arrangement
$ cd /workspaces/sodashiitsu-rust-smoke-pane-arrangement && ./scripts/smoke --tui-pane-arrangement
{"completed": ["default"]}
{"completed": ["default", "explicit"]}
{"completed": ["default", "explicit", "cancel"]}
{"completed": ["default", "explicit", "cancel", "gates"]}
{"completed": ["default", "explicit", "cancel", "gates", "lost"]}
{"completed": ["default", "explicit", "cancel", "gates", "lost", "stopped-zoom"]}
{"completed": ["default", "explicit", "cancel", "gates", "lost", "stopped-zoom", "64"]}
{"completed": ["default", "explicit", "cancel", "gates", "lost", "stopped-zoom", "64", "hidden-run"]}
{"completed": ["default", "explicit", "cancel", "gates", "lost", "stopped-zoom", "64", "hidden-run", "before-send"]}
{"completed": ["default", "explicit", "cancel", "gates", "lost", "stopped-zoom", "64", "hidden-run", "before-send", "fixed-pane"]}
{"completed": ["default", "explicit", "cancel", "gates", "lost", "stopped-zoom", "64", "hidden-run", "before-send", "fixed-pane", "fixed-tab"]}
READY initial pane_ack request {'pane_id': 'd6d6bccb-9e9e-43e6-b8d5-357405bae42c', 'run_id': 'b9f76226-6ad3-493f-aa13-b339ae0eafd1', 'sequence': '1'}
READY raw PTY fence received GIT_READY_bb840023782e41cf863e5543de6bc315 baseline bytes 42
{"completed": ["default", "explicit", "cancel", "gates", "lost", "stopped-zoom", "64", "hidden-run", "before-send", "fixed-pane", "fixed-tab", "remote"]}
smoke: pass (exit 0)
```

## 未検証の穴

今回のLinuxローカル通常TUIの同一タブ配置は検証完了。別tab／workspace移動、遠隔先の構造編集、Windows/macOSの新操作は今回の対象外で、親の残項目へ引き継ぐ。正式な常駐リソース比較も今回の範囲には含めていない。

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

## T2通信・画面・入力gateの正例と負対照（v4）

rootによるfmtとrelease check --testsは成功。release lib no-runは54.94秒で成功し、固定保存したTUI binary（SHA256 `fd1ead8b84cb902c29babef302c306e439d27721e16f24477058ae02f6622415`）で配置13件と共有入力・接続・描画・所有権の回帰試験を実行した。116実行を試験名で重複排除し、112 unique passed / 0 failed / 0 ignored。入力35、Interactive31、TabConnection11、旧pane通信3、Viewer ownership17、Viewer描画5、旧pane確認1と配置固有13の重複4件を差し引いた。実TTYの全利用フローを受入済みとはしない。

候補の描画前照合を開始画面のsettled必須関数へ戻す変異、およびpending中の貼り付け境界追跡を初稿の破棄だけへ戻す変異は、それぞれビルド成功・狙ったassertion失敗を確認した。各変異の後に実cmp0、SHA256・mode一致、全1221入力の一致、同じ保存正例で対象試験の再成功を確認してから次へ進んだ。[候補照合の実行証明](evidence/negative-candidate-prepaint.json)、[分割貼り付けの実行証明](evidence/negative-pending-paste.json)。生の失敗出力は以下。

```text

running 1 test
test connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run ... FAILED

failures:

---- connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run stdout ----

thread 'connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run' (3) panicked at crates/tui/src/connection/tab.rs:1763:9:
assertion failed: candidate.verify_arrangement_screen(&expected).is_ok()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 257 filtered out; finished in 0.00s

```

```text

running 1 test
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... FAILED

failures:

---- view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key stdout ----

thread 'view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key' (3) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:609:5:
assertion failed: viewer.signals.input.as_mut().unwrap().take().is_none()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 257 filtered out; finished in 0.00s

```

## T2最終の限定修正と受入（v5）

描画待ちでもCtrl+B qを通す限定修正後、release no-runは34.70秒で成功。固定binary SHA256 `50c31ddee8bebdb2a0991d49ed5c741ddc69b0763d85d3dc53858585f46b5ff3`、1221入力のmanifest SHA256 `d233004985882b881ce2d0cab0bb9c8bde48effe25e2a951afe306b3d6c0bb97`。配置13件、Viewer ownership17件、描画5件を再実行し、重複排除33件が成功した。v4からのソース差分はpending入力分岐と、そのactual Viewer試験の2ファイルだけ。未変更の入力・Interactive・接続・旧確認の79件はv4結果を引き継ぎ、T2全体112 uniqueとする。112件を同じ最終binaryで実行したとは主張しない。[候補と実行範囲](evidence/t2-verification.json)。

終了キーの修正だけを外す実変異もビルド0・意図したassertionで101。実cmp0、SHA/modeと全入力の一致、同じ保存正例での再成功を確認した。[実行証明](evidence/negative-pending-quit.json)。修正差分の独立T2 R2は指摘0件。T2を受け入れ、実TTYの全操作・通信保留・保存・正式スモークはT3で続ける。

```text

running 1 test
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... FAILED

failures:

---- view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key stdout ----

thread 'view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key' (3) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:597:5:
assertion failed: matches!(viewer.handle_normal_outer(Outer::Bytes(b"\x02q".to_vec())).await.unwrap(),
    Some(Exit::Quit))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 257 filtered out; finished in 0.00s

```

## T3初稿の実行診断

privateの既存タブ／workspace検証ラッパーで、依存fixtureがsys.argv[1]をbinaryと解釈する前に種別名を渡していたため、製品起動前に失敗した。ラッパーだけで引数を整え直し、同じ固定製品で既存タブ・workspaceのexplicit利用経路は成功。製品の不具合ではない。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-arrangement-primary/legacy-flow.py", line 3, in <module>
    import smoke_terminal_tab_management as tabs
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 20, in <module>
    from terminal_git_readiness import ready as ack_ready
  File "/workspaces/sodashiitsu-rust/scripts/terminal_git_readiness.py", line 9, in <module>
    from smoke_terminal_agent_fork import LocalTap
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_agent_fork.py", line 21, in <module>
    from smoke_agent_fork import captured_notice_bytes, git_at, notice_command, readiness_command, ready
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_fork.py", line 17, in <module>
    from smoke_graph_lineage import attach
  File "/workspaces/sodashiitsu-rust/scripts/smoke_graph_lineage.py", line 13, in <module>
    from smoke_operator_requests import call, login, server, setup_screen
  File "/workspaces/sodashiitsu-rust/scripts/smoke_operator_requests.py", line 21, in <module>
    BINARY = Path(sys.argv[1]).resolve(strict=True)
             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/usr/lib/python3.12/pathlib.py", line 1242, in resolve
    s = self._flavour.realpath(self, strict=strict)
        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "<frozen posixpath>", line 432, in realpath
  File "<frozen posixpath>", line 476, in _joinrealpath
FileNotFoundError: [Errno 2] No such file or directory: 'tabs'
```

v1 explicitの四操作は成功したが、defaultは境界調整画面の待機条件が直前メニューにも一致し、描画の境界前にキーを送り得る初稿で失敗した。v2は比率画面固有の文言を待つ。失敗の生出力は以下。受入件数には含めない。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-arrangement-primary/t3-checkpoint-v1/smoke_terminal_pane_arrangement.py", line 404, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-arrangement-primary/t3-checkpoint-v1/smoke_terminal_pane_arrangement.py", line 393, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-arrangement-primary/t3-checkpoint-v1/smoke_terminal_pane_arrangement.py", line 374, in <lambda>
    cases = [('default', lambda r,l: operations(soda,r,l,False)),
                                     ^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-arrangement-primary/t3-checkpoint-v1/smoke_terminal_pane_arrangement.py", line 116, in operations
    prepare(tty, url, cookie, first, op, target, log, op)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-arrangement-primary/t3-checkpoint-v1/smoke_terminal_pane_arrangement.py", line 76, in prepare
    screen_step(tty, b'\r', 'Resize boundary to', log, tag + '-confirm', lambda f: 'Enter: confirm / Esc: cancel' in '\n'.join(f['lines']))
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-arrangement-primary/t3-checkpoint-v1/smoke_terminal_pane_arrangement.py", line 61, in screen_step
    return frame(tty, text, log, tag, after=offset, predicate=lambda f: f['lines'][0] == 'Arrange pane' and (predicate is None or predicate(f)))
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: resize-confirm: 'Resize boundary to' absent from completed screen: ['Arrange pane', 'Source f995247b [running]', 'Resize Right: 0.50 → 0.50; Enter', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '']
```

## T3 v2結合診断

v2は12シナリオ中10成功。未通過は共有remote fixtureで追加引数と既存local変数が同名になったTypeErrorと、停止選択で初回候補描画直後に投入したナビゲーションが届かないケース。後者は最終Verify／描画前後の時点を分けて診断する。製品の入力復帰完了と最初の表示を同一視せず、未解決のまま受け入れない。

```text
READY initial pane_ack request {'pane_id': 'b40da186-cfca-4593-99f9-007b4fe4a1df', 'run_id': '38b98a0f-aff8-40f0-ba32-d5f64f5345c9', 'sequence': '1'}
READY raw PTY fence received GIT_READY_20439d94106d4d77b0e70033b34691c6 baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-arrangement-primary/t3-checkpoint-v2/smoke_terminal_pane_arrangement.py", line 462, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-arrangement-primary/t3-checkpoint-v2/smoke_terminal_pane_arrangement.py", line 451, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-arrangement-primary/t3-checkpoint-v2/smoke_terminal_pane_arrangement.py", line 442, in <lambda>
    ('remote', lambda r,l: remote(soda,r,l,(b'A',), PATH))]
                           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-arrangement-primary/t3-checkpoint-v2/smoke_terminal_pane_management.py", line 308, in remote
    one_outer_read(tty, b'\x02' + key + marker, root, log, f'remote-read-{i}')
                        ~~~~~~~~^~~~~
TypeError: can't concat int to bytes
```

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-arrangement-primary/t3-checkpoint-v2/smoke_terminal_pane_arrangement.py", line 462, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-arrangement-primary/t3-checkpoint-v2/smoke_terminal_pane_arrangement.py", line 451, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-arrangement-primary/t3-checkpoint-v2/smoke_terminal_pane_arrangement.py", line 436, in <lambda>
    ('stopped-zoom', lambda r,l: stopped_zoom(soda,r,l)),
                                 ^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-arrangement-primary/t3-checkpoint-v2/smoke_terminal_pane_arrangement.py", line 351, in stopped_zoom
    normal(tty, third, log, 'explicit-live', after=offset)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 17, in normal
    return frame(tty, 'input ' + pane[:8], log, name, after=after,
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: explicit-live: 'input 515f0bf3' absent from completed screen: ['Local / Ctrl+B m / Selected stopped 0556dcea / Ctrl+B Tab / Sodashitsu tab d97ad7b2 / view', '> 0556dcea selected stopped', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '515f0bf3 terminal', 'CHILD_13                                                                                                                            ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ']
```

## T3実TTYの最終候補

release製品ビルドは161.30秒で成功。保存したsodaのSHA256は `0d10d0c8764158a5a7d72c053ea93d3a517a1d2f29228a13935b3df8bc178ff4`。T2 v5と同じRust/Cargo入力1221件であることを照合した。以後の修正はfixtureと手順だけで、製品の追加修正はない。Python構文確認、shell構文確認、git diff --checkも成功。

新規の実TTYは12 namedシナリオが成功。v2成功から7件、四辺・両軸と停止／遠隔の診断を反映したv3から4件、上下限・Escを足したv4から取消1件を採用する。初稿の失敗や再実行、probeの試行数を成功数へ加算しない。旧ペイン終了・取消、gate、遠隔、分割、方向、拡大、タブ管理とworkspace管理のexplicit利用経路の8入口も同じ固定製品で成功。[実行範囲・要求・候補ACKとrun・画面hash](evidence/t3-verification.json)。

停止選択の初稿では、ACK前の空の候補画面だけを待って選択キーを送っていた。最終Verifyの200応答を元のthird runのACK後に保留し、同じ候補grantによる二回のVerifyと再描画を分けたv3は、新しい選択入力の一回目で成功した。製品コードに回避処理は追加していない。remoteの引数上書きもfixtureだけの修正で解消した。

受入根拠:

- AC1: 三葉のswapを保存葉順・CHILDの画面座標・第三の位置と元run/PIDで照合。
- AC2: Down／Rightの直近親を調整し、同じsplit UUIDと他split比率を保存木で確認。繰返し入力で0.95／0.05のdraftと限界表示を観測し、Prepare.intentと照合、Esc取消で保存木不変。
- AC3: Left／Right／Up／Downを各通常入口の同じ利用フロー内で実施。新split UUID、軸、子の順、重複しない葉、CHILDの相対座標を照合。
- AC4/AC5: 置換の相手UUIDから取得したPIDだけを回収し、全存続run/PIDを保持。両通常入口でサーバーを通常再起動し、配置・比率・生存UUIDと再開後のfresh receiptを確認。
- AC6: 保存focusと異なる局所選択、停止・拡大と非表示run交代、T1のview保護・focus／label／構成競合を合成。停止元から他のliveが見えても通常byteを送らず、元runのACKと最終Verify後の明示選択で再開。
- AC7: T1のactor受付後の保存pause／caller切断と保存完了、T3の適用済み200喪失／Apply一回／元runへのfresh receiptを別の証拠として合成。before-sendの保留はactor受付後と区別し、未送信Applyの重複・遅延適用がないことを確認。
- AC8: 引数なし・絶対state指定の両通常入口、固定pane／固定tab／実SSHで理由・arrange要求0・同read通常入力を確認。旧8利用経路も回帰成功。
- AC-I1〜I5: 操作・相手・方向・比率の画面、Esc／Ctrl+C／n、単独yと複合read・paste・mouse、40×6未満の確定拒否、64件の末尾選択、preACKとpostACKの分割paste、照合後fresh receiptを確認。正式スモークはこの後コミット済み候補で実施する。

## test工程の判定

T1/T2の147 uniqueと、実TTYの新12 named・旧8利用入口、正式外部worktree smokeが成功。再実行を加算せず、CLIのpassedには合計167（関数単位147＋TTYシナリオ／入口20）を用い、異なる検証単位であることを明示する。失敗0、ignored／skip0。過去の初稿・fixture診断と負対照の意図した失敗は上記に生出力を保持し、成功数へ加算しない。

## 着地前検査

```text
verify: 20261129-native-tui-pane-arrangement
  OK
```

`migration-progress.py --check` と前回JSON比較が成功。固定受入定義は同じで、重み `1504537/27720`、81.00929336003963%、完全受入45/67、130/225 milestoneを維持した。[strictと進捗比較](evidence/delivery-check.json)。別tab／workspace移動の未完了を保持し、作業継続先とする。
