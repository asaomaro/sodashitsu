# 検証記録：表示面の配置と再利用（実装中）

## T1 固定候補v1

実装担当のSTOP後にrootが整形し、Rust/Cargo・SDK・Vueと試験用scriptsを含む1705入力のbytes/SHA/modeを固定。manifest `source-freeze-t1-v1.json` SHA `621791b0714a6ad8da6ef04420e950e18454ecf18e7173489e7835f7f5a529c1`。実行後も一致を確認した。

- `cargo test --release --locked -p sodashitsu-display`: 39 passed、0 failed、0 ignored。4・6・13・13件のテストと3件のdoctestの合計。意図したcompile_fail doctestを実ビルド負対照の成功と混同しない。
- `pnpm exec vitest run tests/displays.test.ts`: 51 passed、0 failed。
- `pnpm exec vue-tsc --noEmit`: exit0。
- 独立taskcheck T1 R1: `CHECK: ok / FINDINGS: 0`。共有検査・CLI・有界な発行順と回収・管理配列・decoderを読解した。実行はrootが担当。

サーバーのdisplay関連とCLI、タスク全体の完了確認はこの時点では未完了。T2以降の配置・保存・実ブラウザー/GTK-Wryを受入済みとは扱わない。

この候補の上記実行では失敗は発生していない。rawログは `.git/aidev-notification-fixtures/display-layout-primary/` に保持する。

### T1 サーバー初回実行の失敗

`cargo test --release --locked -p sodashitsu-server --lib display` は実ビルド0（7m50s）の後、69 passed / 2 failed / 0 ignored、exit101。追加したペイン要求の正例の形式と、既存の保存再起動のStateInUseを切り分ける。この結果を成功や負対照として数えない。

```text
---- runtime::displays::settings::tests::current_saved_policy_and_version_survive_normal_restart_and_noop_preserves_bytes_and_mode stdout ----

thread 'runtime::displays::settings::tests::current_saved_policy_and_version_survive_normal_restart_and_noop_preserves_bytes_and_mode' (1417709) panicked at crates/server/src/runtime/displays/settings/tests.rs:201:53:
called `Result::unwrap()` on an `Err` value: StateInUse

---- runtime::pane_invocation::display::tests::pane_socket_set_shares_strict_placement_validation stdout ----

thread 'runtime::pane_invocation::display::tests::pane_socket_set_shares_strict_placement_validation' (1418001) panicked at crates/server/src/runtime/pane_invocation/display.rs:224:76:
called `Result::unwrap()` on an `Err` value: InvalidRequest


failures:
    runtime::displays::settings::tests::current_saved_policy_and_version_survive_normal_restart_and_noop_preserves_bytes_and_mode
    runtime::pane_invocation::display::tests::pane_socket_set_shares_strict_placement_validation

test result: FAILED. 69 passed; 2 failed; 0 ignored; 0 measured; 1410 filtered out; finished in 7.72s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

同じ保存済み候補の実行ファイル（SHA `3e638b84b3d0bf980160308934f3f0986d7eff4dbfcee331c4155644bf852156`）で保存再起動テスト1件を単独実行するとexit0。テストソースは保存してあった原版のSHAとも一致した。ただし並列初回のStateInUseの原因は断定せず、修正後候補の関連範囲でも結果を確認する。

```text
running 1 test
test runtime::displays::settings::tests::current_saved_policy_and_version_survive_normal_restart_and_noop_preserves_bytes_and_mode ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1480 filtered out; finished in 0.21s
```

新規pane正例の失敗は、実parserが要求するNDJSON末尾のLFをテストが付けていなかったためだった。否定例にも同じ不足があり、kind検証へ届く前の拒否になっていた。製品の受理条件は緩めず、試験入力を実フレーミングに合わせて修正する。

## T1 LF修正後候補v2（再検証中）

正例・負例を共通のLFフレーミングへ修正した。v1から変更された検証入力は `crates/server/src/runtime/pane_invocation/display.rs` の新規テストだけ。rootのfmtとdiff-checkはexit0。1705入力の新manifest `source-freeze-t1-v2.json` SHA `5a4e269fbfe94914dbc8d7c4125181b97aba8a7c005033c86720d4fbee463264` を保存し、一致を再確認した。

v1のCLI `cargo test --release --locked -p sodactl placement_tests` は1 passed/0 failed、exit0。共有モデル39件、Vue decoder51件、型検査とCLIのソース・依存入力に変更がないため結果を再利用する。サーバーは同じdisplay関連範囲を並列数変更なしで再実行中。独立taskcheck T1 R2はLF修正をfocused再点検し指摘0。

### T1 最終結果

同一の `cargo test --release --locked -p sodashitsu-server --lib display`（並列数変更なし）は実ビルド0、71 passed / 0 failed / 0 ignored、exit0。初回のStateInUseは単独およびこの関連範囲の再実行で発生しなかったが、原因は未特定として初回ログを保持した。最終test binaryを保存（SHA `0292f4659c5434ab16f617469a7a23dcf592d9a9635336c4bea5bfb118958349`）。全1705入力のbytes/mode/SHAが候補v2と一致し、fmt-check・diff-checkもexit0。

T1の異なる検査は162件成功（共有39・Vue51・CLI1・サーバー71）。型検査・独立R1/R2は成功。失敗後の再実行を成功件数に重複加算していない。新規契約の機能検査であり、初回失敗を負対照と扱っていない。各rawログのSHAと候補は [T1 evidence](evidence/t1-validation.json) に記録。T2以降とwork全体の受入は継続中。

## T2 初回候補v1（未合格）

1708入力manifest SHA `92a7870fddf57ed8e11c29f08ab9ab529e76493486de0e44da18879df0dc6966` 固定後、関連unit（display-layout, display-client, displays, display-focus）は74 passed/0 failed、exit0。型検査はfixtureの新required props不足でexit2。全入力は実行後も一致した。独立taskcheck R1でappへの所有と寸法の副作用、および帯の総高の3件を指摘したため、T2完了とは扱わず修正する。

```text
tests/fixtures/display-ui.ts(44,269): error TS2769: No overload matches this call.
DisplaySettings required layoutPreferences/layoutRevision are missing from the fixture.
```

### T2 修正候補v2（未合格）

1708入力SHA `54b5934d7d66e75153748b782c6935f28339b1b1d39996e72a00600427981b83` 固定。関連unitはapp-viewsを加え5ファイル84 passed/0 failed、exit0。型検査は新テストがreadonly metadataへ代入してexit2。ソースは実行後も一致。テストの型を修正し、既存の狭幅・最小高とapp表示のDOM回帰検査を現在構造で実行する。純粋計算のみでDOMの高さを受入済みとはしない。

```text
tests/display-layout.test.ts(42,31): error TS2540: Cannot assign to 'metadata' because it is a read-only property.
```

### T2 正例v3〜v5

v3で型検査0、unit5ファイル84 passed。実Chromium4件は3 passed/1 failed。唯一の失敗は新appテストのlocatorが主面と明示ビューの両方へ一致するstrict mode違反で、寸法判定前のfixture側の問題だった。主面へ絞ったv4でapp1件が成功し、他3件は製品ソース不変更のv3成功を再利用。両方で実入力SHAを確認した。

v5では同時刻の保存行をコードポイント順へ整理する修正と上限の回帰テストを追加し、型検査0・unit5ファイル85 passed。1708入力manifest SHA `4e2104e039c79fb37c9cff4909ed2dafb46a0fc1701b04467bc1ed60dc49172e`。ブラウザー検証は通常Snapshotを実TerminalPaneへapplyし、実測セルで端末の予約と帯の総高、appの親領域との関係を確認した。fixtureのtransportはfakeでありサーバー認可・通常SDKの受入を代用しない。サーバーは保存済み固定実行物を使用し、fixtureの現在Vueは各試験のVite build（write:false）で実際に構築した。T3の配布ビルドとT4の実CLI/SDK結合は未完了。

### T2 負の対照と最終結果

編集担当を停止し、最終ソース・テストのbytes/modeを別保存した。1708入力を各変異前と復元後に照合し、一つずつ修正条件だけを外した。各変異は型検査exit0の後に実際のVitestまたは実Vite build＋Chromiumを実行し、期待したassertionでexit1になった。コンパイル失敗はない。各回の直後に同じ保存ソースのbytes/modeへ戻し、全入力一致を確認して同じ試験がexit0になることを確かめた。Vueのfixtureはソースから各実行で再構築する方式であり、保存した固定サーバー実行物と保存テスト入力を共用した。別のRust targetや新規ビルドは作っていない。

| 外した修正 | 実際の負結果 | 復元後 | 生出力 |
| --- | --- | --- | --- |
| 通常面からappへ資格を戻す処理 | collapsedがtrueのまま、unit失敗1 | 同じunit成功1 | [raw](evidence/t2-nc-ordinary-release.log) |
| 同版再表示前の旧data破棄 | ACK可のtrueがfalse、unit失敗1 | 同じunit成功1 | [raw](evidence/t2-nc-stale-data.log) |
| 面なし/appのcompactと高さの修正 | 実Chromiumでapp/最小高/狭幅の3件失敗、帯は成功 | 同じChromium4件成功 | [raw](evidence/t2-nc-empty-app-height.log) |
| 帯のchrome総高の予約 | 足りない領域で本文を可視とするunit失敗1 | 同じunit成功1 | [raw](evidence/t2-nc-band-budget.log) |
| 同時刻キーのコードポイント比較 | 境界で残る行が違いunit失敗1 | 同じunit成功1 | [raw](evidence/t2-nc-retention-order.log) |

実Chromiumの高さ回帰の生出力抜粋:

```text
Error: expect(received).toBeCloseTo(expected, precision)
Expected: 603
Received: 220
Expected difference: < 0.5
Received difference: 383

Error: expect(received).toBeGreaterThan(expected)
Expected: > 600
Received: 220
```

T2は異なる89件成功（unit85・実Chromium4）、型検査0、独立R1の3件修正後R2指摘0。修正前で同じテストが失敗する5条件と復元後成功を確認し、繰り返しを件数へ加算しなかった。詳細・各入力と生ログのSHAは [T2 evidence](evidence/t2-validation.json) に記録。T3の浮動・操作とT4の配布物結合へ続ける。

T2コミット時の `git diff --cached --check` は保存した生ログ5ファイルの末尾空白・末尾空行だけを指摘した（exit2）。生ログのbytes/SHAを保つためログは整形しない。`git diff HEAD^ HEAD --check -- . ':!*.log'` はexit0で、製品・テスト・文書差分に空白エラーはない。T2コミットは `2868e05d`、作業ブランチへpush済み。

## T3 初回候補v1（未合格）

1710入力manifest SHA `8d1549844d48f3375396a7ae34b2f5ee1ddaf9378f192725305db9fe19b7335e` 固定。型検査exit0、unit5ファイル38 passed/0 failed（displays decoder51件はソース不変のT1結果を再利用）。実行後もSHA一致。独立taskcheck R1の入力ゲート・浮動の候補領域・領域外取消3件を修正する。新unitはgeometry中心で、イベントと入力の実動作を受入済みとはしない。

### T3 修正候補v2（未合格）

静的assets/public/indexを含むweb全体へ固定範囲を拡張した新helperを使用（既存helper/manifestは変更していない）。1725入力manifest SHA `d76b0f5015ebad72cf690b4dfe9529f355048e0d46e261c408cde7ecc885164b`、型検査0・unit38成功。実Chromium8件は6 passed/2 failed。float2件の `getByLabel('場所')` が配置欄と閉じた設定dialog内のファイルの場所欄へ一致し、gestureを実行する前のstrict mode違反だった。メニューへscopeする。R2のiframe焦点復帰1件も修正する。

```text
Error: locator.selectOption: Error: strict mode violation: getByLabel('場所') resolved to 2 elements:
1) <select value="right">…</select>
2) <select value="auto">…</select>
```

### T3 候補v3〜v4

v3は型検査0・unit38成功、Chromium6 passed/2 failed。浮動rectをメニューを閉じた後の拡大領域で60%と比較していたことと、fixture更新後の本文に無いTitle入力欄を探していたことを修正した。既に保存したrectはメニュー閉鎖による領域拡大で上書きせず、メニュー表示中の初期値とその後の寸法維持を確認する。

v4は1725入力SHA `a091df1d1c980fd26c5885bc17819c823d4fe0cb3e3c68e8739beb1a80c04cba` を固定し、型検査exit0・unit38 passed/0 failed・実Chromium8 passed/0 failed。初期rectの開始時id/version/作者run/購読フェンス、iframe内に焦点を置いた版交代・閉鎖と外部焦点を奪わない経路、別の右panelがある端末内側へのredock、外側解放の取消、通常文字とpayload入りpasteの非漏出を実部品で検査した。入力元transportは引き続きfixtureで、配布物の実PTY検証はT4へ続ける。

### T3 拡張キー通知の追加回帰（修正前で実失敗）

rootは既存TerminalPane/kittyKeyのkeyup送信経路を一次読解し、同じ実Snapshotの入力モードをevent-types/all-keysへ変えた追加ケースを実行した。製品コードを変えない候補v5の1725入力SHA `c4cb8f781908a1e76c3ad071ff19eea298c26c0c3c57e18ab6c99662c51099b8` を固定・実行後一致確認。Vite構築は通り、実Chromiumのinput tapeに `ESC[120;1:3u`（x解放）と `ESC[27;1:3u`（取消Escape解放）が入りexit1。keydown/pasteの遮断だけでは足りないことを同じ入力で修正する。

生出力 [full raw](evidence/t3-extended-release-before.log) の抜粋:

```text
Error: expect(received).toEqual(expected) // deep equality
- Array []
+ Array [
+   Array [27, 91, 49, 50, 48, 59, 49, 58, 51, 117],
+   Array [27, 91, 50, 55, 59, 49, 58, 51, 117],
+ ]
```

配列の各値は実出力と同じで、上の抜粋は一行へ折りたたんだもの。元の改行・bytes/SHAを持つfull rawも保持する。

### T3 キー解放の修正と負対照

keyupを操作中と、操作終了後の所有するキーの解放まで捕捉する。window blur・component破棄・30秒の上限で回収する。実Pointer Capture成立をテストで観測してから入力を流すようにした候補v7で、通常・拡張モードの2件が成功。v6の1件失敗では全keydown/pasteまで入り、テストがcompact→wide移行前の座標へ押していたため、drag成立待ちを追加した。無効な前提で製品判定をしない。

候補v8の1725入力SHA `6ec707a49b4dba7e62f3569558528a7199e7df3d1e572c5a7f8c80538cf8541c` と正例ソース・テストのbytes/modeを別保存し、6条件を一つずつ外して型検査0→実Vite build/Chromiumでassertion失敗→全bytes/mode/入力SHA一致復元→同一テスト成功0を確認した。[全SHAと結果](evidence/t3-controls-v8.json)。

| 外した条件 | 実回帰の生出力 |
| --- | --- |
| pointer開始直後のkeydown遮断 | [raw](evidence/t3-nc-pointer-start-input.log) |
| keyupと操作終了後のreleaseの遮断 | [raw](evidence/t3-nc-extended-release.log) |
| iframeを除去する前の焦点通知 | [raw](evidence/t3-nc-frame-focus.log) |
| 浮動ドラッグの領域外up取消 | [raw](evidence/t3-nc-float-outside.log) |
| 端末の内側の縁での再dock判定 | [raw](evidence/t3-nc-float-redock.log) |
| 配置反映後の領域で初期rectを作る処理 | [raw](evidence/t3-nc-float-eager-initial.log) |

### T3 つまみの実寸法回帰

rootのsideMax一次点検からEndキーの実イベントケースを追加した。候補v9（製品はv8と同じ）1725入力SHA `ed50f84e3e2aca848975f6ad2ee5e48f27f64c170be69a9415db1eab1c21a8c6` のVite構築は成功し、実ResizeObservation後の最大値より現在値が大きくなるためexit1。[full raw](evidence/t3-separator-before.log)。元の側サイズとプレビュー後の端末領域を足して二重に減算していたので、側の実効サイズで上限を計算する修正を行う。

```text
Error: expect(received).toBeLessThanOrEqual(expected)
Expected: <= 556
Received: 599
```

### T3 最終部品検証v10

1725入力SHA `7fc8199d85fdecf8592d3ffb4cbe13f0c08ab2fd4899f40064bb0eaf34332baf`、型検査exit0・unit38 passed/0 failed・実Chromium10 passed/0 failed。Endを繰り返した現在値/最大値と寸法が安定し、Escape取消・Enter確定、同じTerminalPane/iframeの維持を確認した。元の側サイズで計算する1箇所だけを戻し、型検査0後に同じChromiumケースが599/556で失敗、bytes/mode/1725入力SHAへ復元後に同ケース成功0も確認した。[負出力](evidence/t3-nc-separator.log)・[SHAと結果](evidence/t3-separator-control.json)。

T3の部品検証は異なる48件（unit38・Chromium10）で、再実行を加算していない。T2と重複する既存unit/4DOMも含むタスク範囲の数値であり、work全体の一意件数とは区別する。7条件の負対照が通り、次に通常のVue/assetsと配布バイナリを構築して固定する。修正後の独立点検はtaskcheckの上限を増やさずcrossとfresh finalで行う。

### T3 通常配布物の固定

`pnpm build` は型検査とVite・display renderer構築を含めexit0。生成差分は `web/dist/assets/app.js` と `app.css` のみだった。通常の `cargo build --release --locked -p sodashitsu-server --bin soda -p sodactl --bin sodactl` は4m02s、exit0。Rust側4件の既存警告を保持した。構築後も1725入力のbytes/modeがbuilt manifest SHA `5fa2f64c753519c428ea7abac9129c23a0fcd69d4b2080f3712c70921b4df51f` と一致した。

通常バイナリと埋込元assetsをコピーしてSHA/mode/サイズを固定。既存releaseのWry hostとdisplay exampleはソース不変更の実行物をコピーし、最終結合はT4で行う。固定soda/sodactlのhelpはexit0でCLIのdock/edge表示を確認。隔離state・動的loopback portで固定sodaを起動し、実HTTPが返すapp.js/CSSとstatic/script rendererのSHAが固定assetsとすべて一致、停止exit0を確認した。これは作業中の起動確認で、コミット済み外部worktreeの正式smokeの代用ではない。

固定soda SHA `45651140e1f2d0a91374c64398b9f1c262a57d4c6bd897c540a20de6648be870`、sodactl SHA `599100855b4d045c537294d35ec4868a107cd2a5c978e1425454707c790b2df8`。候補の全実行物・assets・実行生ログSHAは [T3 evidence](evidence/t3-validation.json) に記録した。
