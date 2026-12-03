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

## T4 初回結合検証v1〜v2（継続中）

v1はfmt0・型検査0・Python構文0・SDK display exampleのtargeted release build0。部品/appsの実Chromium53件は50 passed/3 failed。セル観測前のcompactをワイドとして扱う前提と、同側非選択の新面が即attachされる前提を修正した。v2の同じ3件は2 passed/1 failed。他50件の成功を重複加算しない。残る二iframe焦点ケースから、移動先を反映する前に元の側を一時選択して無関係な面を再取得する問題をrootが一次読解した。D7に従い修正する。

v2固定候補の実CLI/SDK6件は5 passed/1 failed。Rust・Node各SDK、拡張allowと全体許可の分離、CLI更新・再接続と閉鎖・期限、および新しい配置・再読込・再作成・新run・D&D・キー・実sttyの利用経路が成功した。残る静的帯のケースはSDKの帯とローカルの帯の2本が高さ予算を超えて後者が一時非表示だったので、十分な画面でpolicyの本文寿命を検査する前提へ直す。

SDK stdio例のfake peer確認は使用中のNode26.13.1でRust/Node両方成功。最初にrootが `/usr/bin/node` を指定した実行はSDKのNode24以上という前提を満たさず、例の実行前に失敗した。GUIも最初はXvfbの指定漏れで実行前に失敗し、既存開発用の `.git/aidev-notification-fixtures/gui/usr/bin/Xvfb` を明示して再実行した。隔離X11/GTK/Wryで実CLI面・メニューたたみ・端末へ戻る・物理キー入力・同run存続、窓の閉鎖とWebKit/socket回収が成功した。これら環境前提の失敗を負対照や製品退行とは数えない。

### T4 移動先選択の修正確認v3

D7の修正で別面のiframeと未送信の入力を保持し、子窓の焦点ケースが成功した。移動時の`chooseFace(id,placement)`だけを元の`chooseFace(id)`へ戻す負対照は型検査exit0の後、実Vite部品構築・Chromiumで期待したassertionによりexit1。正例のbytes/modeと1726入力SHAを一致復元し、同じケースがexit0になった。[生出力](evidence/t4-nc-move-selection.log)・[結果](evidence/t4-selection-control.json)。これは明示fake transportの部品確認で、以前の固定server/static rendererを使うため旧app entry照合だけをfixture用に省いた。通常配布版の受入を代用しない。

通常Vue構築は型検査を含めexit0。前後の入力差分は生成app.js/CSSだけ。固定source 1726件のbuilt manifest SHAは`2b8923a9d361868b98f22f291926e81459ad0166043b4c260eb00def6d02e26f`。

### T4 通常配布候補v3とテスト補強v4

通常release/locked soda+sodactl構築exit0（3m40s）。前後の1726入力が一致した。固定soda SHAは`d25241e4c13d01a369d1ab4ed3f717285e1595189d6ec92409693c2144fb1965`、CLI・Wry・例のSHAはv2から不変更。T4v3部品/apps全53ケースは53 passed/0 failed。部品ケースは実Vite構築と旧固定serverの明示fixtureを使い、通常配布版の証明は別の実経路で行う。

その後の変更は追加live spec一つだけで、コマンドechoと出力を区別するマーカー、実clipboard送信bytes、分割後の現在runとwide到達待ちを補強した。型検査exit0。1726入力SHA `9e9a7953b7767b1856b6e1f27da0bed2b0445be12483c5120558c519534580e3`。製品ソース・埋込assetsは固定候補から不変更。

この通常配布候補によるGTK/Wryもexit0。共有Vueの通常面配置・たたみ・端末復帰、物理入力と同PTY継続、窓の閉鎖とWebKit回収を確認した。isolated X11のDRI3/EGLとDBus終了時警告はあるが実検証は成功。実ブラウザー8ケースは実行中であり、まだ受入判定しない。

### T4 実経路v4: 既存6成功・新規2失敗

実8件は6 passed/2 failed。[全生出力](evidence/t4-actual-v4-failures.log)。clipboardはCtrl+Vで`\x16`が送られ、想定した文字列が無かった。rootがTerminalPane.vue206–224と既存terminal-clipboard.specの実テストを一次照合し、文字貼付けはCtrl+Shift+V、Ctrl+Vは画像または通常制御キーという現行仕様を確認した。新テストのchordを修正する。SSHケースは最初のローカル面作成のreceiptがnull。接続・pane枠だけで端末初回観測を待っていなかったため、既存machine-terminal-file-links.specの描画prompt待ちと入力focus確認を確認し、同じ前提で再検証する。これらはまだ製品退行とは判定していない。

### T4 追加実経路v5成功

テストだけを修正した1726入力SHA `fa02747846c93546a08c2b2664be653a3a6b1639a54d9f19cfd6519aea5dd870` で型検査exit0。新2ケースだけを同じ通常配布候補で再実行し、2 passed/0 failed（40.7s）。実clipboard文字列はこのブラウザーの送信bytesと、echoに現れない実行結果の独立行で確認した。分割先の別pane/runと拡張作者の設定分離、終了後の新runリセットが成功。同じTerminalPaneに戻った後の実キー・実貼付けと表示操作中の非漏洩、実SSH経由のremote入力、localへ戻った元id/run/配置と実入力が成功。現時点で実8ケースをすべて成功確認済みで、反復は加算していない。追加の要件被覆を棚卸し中。

### 追加の受入被覆点検

実8ケース成功だけではdesignの全12ACを完了しない。別contextでテストとdesignを読み、別profile2ブラウザーのlocal折りたたみとserver閉鎖、既定/面/側の消去と全初期化、同一画面wide→390→wide、2浮動面の重なり、端末からキーだけの一連操作がまだ実製品で完結していないと確認した。unit・部品fixtureの成功を実配布経路の成功とせず、T4内の利用単位2ケースへ追加する。workやタスクの細分化、受入定義の変更はしない。

### T4 受入補完2ケースv6（継続中）

型検査0。最初のroot指定grepは追加タイトルと一致せずNo tests found（試験未実行）。正しい2タイトルで実行すると2 failed。[生出力](evidence/t4-coverage-v6-failures.log)。Bの同側に2面を出したあと、非選択の後発面を即可視と仮定していた。Bでも明示選択する。浮動キーresize中に設定ボタンをクリックした場合は、modalが開く前のfocus離脱で16px確定される。design61のblur確定と実finishKeyDraftをrootが照合し、これをmodalによる途中取消の証拠にしない。実CLIの現在版交代を、既存draftのフォーカスを動かさずに発生させ、取消を検証する。

補完v7は型検査0、実2ケースで1 passed/1 failed（31.7s）。2浮動面のポインター移動・伸縮・前景化とiframe維持、実CLI版交代による取消、狭幅往復、端末からキーだけの開閉・移動取消と端末復帰・実出力まで成功。残る保存失敗後reloadのケースでは、保存済み配置leftへ戻ったが同側の先発面が選ばれ、後発面の本文を未選択のまま期待した。[生出力](evidence/t4-coverage-v7-failure.log)。同側の選択はpane内の一時状態（PaneView.sideSelection）であり、保存対象は配置・開閉・寸法なので、保存値を先に照合してからトレイで本文を選ぶ。

補完v8は型0、残る1ケースは全配置初期化後に先発・後発の両面がrightへ戻るため、非選択面をgetByRoleの可視対象として探して失敗。保存失敗→reload復元は成功した。同じ選択前提を初期化後にも適用する。[生出力](evidence/t4-coverage-v8-failure.log)。

### T4 結合タスクの最終確認

v9の型検査0、保存復元・独立ブラウザーの残ケース1 passed/0 failed（17.4s）。192 KiB未満の現行形式でface260・side132と不正faceをブラウザーへ投入し、再読込・画面操作後の保存が256/128以内で不正行を除くことも成功。fmt0・変更Python2ファイル構文0・sh構文0。最終1726入力はSHA `37e0e0a940ab3ffffeab775f4191917a9930f772bdc43dabd91903846bed62aa` と一致し、通常配布構築後の差分は追加live specだけだった。

実配布CLI/SDKのブラウザー10ケース、部品/appsのChromium53ケースがすべて成功した。実GTK/WryとSDK mockpeerの成功は別の確認であり、同じケースの反復を加算しない。タスク独立点検T4 R1は指摘0。変更した選択条件の実負対照も成功。未解決の製品/テスト失敗なし。正式なコミット済み外部worktree smokeとcross/fresh finalは次工程として残す。[機械可読記録](evidence/t4-validation.json)。

| 実行単位 | 記録の照合（再実行は加算しない） |
| --- | --- |
| component/apps v3 | 53成功 |
| 実CLI/SDK v4 | 既存6成功、新規2失敗 |
| 新規2経路 v5 | 2成功 |
| 追加受入経路 v7 | 浮動1成功、保存復元1失敗 |
| 保存復元 v9 | 1成功 |
| GTK/Wry | exit0 |

## test工程: コミット済み外部worktreeの正式起動確認

コミット`b019e2c35554077a28d533931a18ad66d2d88360`を `/workspaces/sodashiitsu-rust-smoke-display-layout` にcheckoutし、固定配布soda/sodactl/Wry/exampleで `aidev smoke` を実行した。exit0、237.35秒。1726 source入力・67実行基盤入力と4実行物SHA/modeが前後で一致し、rootのaidev設定はbytes/mode/cmpで復元した。[receipt](evidence/formal-smoke.json)・[全生出力](evidence/formal-smoke.log)。

最初のdriver呼出しはrootの完全コミットID指定誤りを事前assertで検出して終了し、試験・設定変更は未実行。実IDをgitから取得して実行した今回だけを正式smokeとして記録する。

pnpmはsymlinkのnode_modulesを通常ディレクトリとして扱えず、起動前の自動依存確認/installを2回失敗して警告した。その後、既存依存を使って10件と53件の実試験がすべて動き成功した。依存のinstall成功とは記録しない。通常製品の再buildはせず、部品fixtureのVite構築だけを実行した。元のdriver receiptの「no product build/install」はこの環境注意で限定し、公開receiptにも明記した。

```text
smoke: 20261203-native-display-layout
$ cd /workspaces/sodashiitsu-rust-smoke-display-layout && ./scripts/smoke --display-layout-fixed
```

この後の全出力を無改変で `evidence/formal-smoke.log` に保存した。末尾の生出力は次のとおり。

```text
ok GTK WebView runs ordinary Vue login and real PTY keys, then releases WebKit while the server and PTY continue
ok GTK WebView follows same-origin links and refuses cross-origin navigation, redirects, new windows and native IPC
A connection to the bus can't be made
smoke: pass (exit 0)
```

## 受け入れ基準の判定

| AC | 判定と実証の入口 |
| --- | --- |
| AC1 | pass: Rust共有契約39・server display71・CLI1・Vue decoder51、実Rust/Node SDKと実CLIの作者位置を配布画面で確認 |
| AC2 | pass: 配置計算と実CLI配置ケース、四辺メニュー/実D&D/側size、同runと実stty40列10行以上 |
| AC3 | pass: 別ブラウザーと浮動ケースの390px往復・トレイ・元の位置/サイズ、Node SDKの390px実本文操作 |
| AC4 | pass: 既定/作者/利用者優先、面/側/全消去、作者更新/再作成/reload、保存上限・不正行を実ブラウザーで確認 |
| AC5 | pass: 別paneと作者run、実SSH→local復帰、旧action拒否、codecと実storageの256/128有界化 |
| AC6 | pass: 実2浮動面の移動/伸縮/重なり/iframe維持/狭幅復帰、キー確定と取消 |
| AC7 | pass: 実CLI/SDKの本文/データ/許可/失効/終了、53画面ケース、GTK/Wryと同PTY入力・寸法、renderer負対照 |
| AC-I1 | pass: 独立2認証ブラウザーで片側collapseと他側継続、サーバーcloseが両方へ反映 |
| AC-I2 | pass: pointer/key確定取消、実storage保存失敗警告とmemory適用・reload後の保存値、版交代の途中取消 |
| AC-I3 | pass: 実端末からCtrl+Shift+M、Tab/Enter/矢印/Escapeのみで面の開閉・移動取消・同端末復帰と実出力 |
| AC-I4 | pass: 除去前iframe焦点の部品回帰と負対照、実現在版交代でdraft取消、別pane/run・modalの既存画面境界 |
| AC-I5 | pass: 操作開始直後と拡張keyupの実イベント、実clipboard、実PTYの操作bytes0と操作後の通常入力/貼付け |

合計はRust111・Vue unit89・Chromium63の**263固有ケース**。displaysのパラメーター展開51と他unit38を足し、T1〜T4の反復は加算しない。追加のGUI/process smoke・型/build/fmt・独立点検・負対照は別のゲート。[計数](evidence/verification-union.json)。

## 未検証の穴 / 提供範囲

対象範囲内の未解決失敗・skipは0。Linuxローカルの通常ブラウザーと既存GTK/Wryが対象。独立TUIの文書配置・遠隔へのdisplay配信・他OS、incognito WebView hostを再起動した後の配置永続性を受入済みとはしない。同側の面選択はpane内の一時状態で、配置・開閉・寸法の保存と別。pnpmの依存確認警告は上記の環境注意として保持する。

## review R1からの差し戻し: 帯の到達と高さ予算

最終独立点検で2件（must1/should1）を確認したため、上のAC3 pass判定とwork全体のtest承認を取り消す。既存263ケースと正式smokeの実成功自体は履歴として保持するが、帯を予算超過させてトレイで選ぶケースと、compactの上下帯合計1/3を確認していなかった。修正と回帰実証、正式smoke・focused最終再レビューを行うまで受入未完了。

rootは現在のpaneLayout/chooseFaceとdesign51/54/61を直読し、2件とも対応対象と判断した。固定TSの `displayLayout.ts::visibleBands` と `paneDisplayLayout.ts:185–210` は発行順prefixと1/3予算、`PaneBands.vue:64–94,239–250` はoverflowを「ほか」の一覧menuへ案内していた。現在Rustはトレイから直接本文へ戻るACを持つため、この限界や新しい別窓を再現せず、現在の帯区画で選択と有界scrollを扱う。

### T5 修正候補v1

bandSelectionの分離、wide/compact共有予算、辺別max-heightを実装した。型検査exit0・関連layout unit11 passed/0 failed・sh構文0。既存9件に選択/panel独立と、過大帯・古いID・折りたたみの2件を追加した。通常配布物はまだ未構築で、実CLI回帰は未実行。広幅ケースの前提は1本145pxが予算内、2本290pxは超える領域として明示確認する。

### T5 通常候補v2の実確認

通常Vue構築0（生成差分app.jsだけ）、release/locked Rust構築0（3m16s）。1726 built入力SHA `7df60887dab70b68574fe313a4510bc465f1ae3f189468203d5f815d0a6b655a` は一致。固定soda SHA `835632f453c6be8810fa9d2bd21dfee58fa19c64a7803c6a164f3440d9e0ed58`、CLI/Wry/exampleは従来と同じSHA。実HTTPのappもmanifestへ一致した。

新規実2ケースは1 passed/1 failed（24.5s）。wideのトレイ・メニューから隠れた帯へ戻る操作とpanel選択維持は成功した。390×650では選択後の帯本文が現れなかった。[生出力](evidence/t5-actual-v2-failure.log)。共有予算がcompactでも40列/10行の同時確保を引き、短い表示域では予算0になる可能性をrootが調査中。画面を広げて通すだけでは閉じず、実寸法を観測して原因を確認する。まだ負対照・受入成功とは記録しない。

### T5 短い配置域の一次観測とv3確認

rootの別ブラウザーprobeで、390×650画面の通常配置域は49px、端末は220pxで縦scroll、上下の帯コンテナはmax-height0・iframeなし・帯トレイaria-pressed falseだった。[無認証情報の実寸JSON](evidence/t5-small-bands-measurement.json)。この実寸を前提にD10でモード別予約を修正した。v3の1726入力SHA `2a857d58166c043acdf05d609b98b3dde263adaa36770dae081501f98e77f038` で型0・layout unit12 passed/0 failed。unitは狭幅49pxの16px割当、wide180pxの20px予約、wide49px選択時fallback、空pane、float fallbackの再配分を扱う。T5 taskcheck R2指摘0。

回帰はwide選択、狭幅の帯のみ、狭幅のpanel＋帯の3実ケースへ分け、旧実装で元の高さ上限違反を先に観測できるよう、panel付きcaseは本文操作より前に上下高を判定する。通常配布物はv3を再構築中で、まだ実成功とは記録しない。

T5v3の実3回帰はwideとpanel付きcompactの2件成功、帯のみcompactの1件は90秒上限に到達し、本文内scroll操作で失敗した。[全生出力](evidence/t5-actual-v3-failure.log)。本文DOMは存在したが、操作到達の確認は未成功。rootは新通常候補で領域clip/scroll/iframe可視性を独立観測する。テストのフレーム除去メッセージはtimeout後の回収時に出ており、それだけで製品のframe再生成とは判定しない。

### T5 iframe内操作のテスト前提切り分け

独立した固定通常候補のブラウザーprobeで、帯regionが画面外y670・高16px、iframeがy734のとき、iframe内要素のscrollIntoViewはstable待ちで止まった。一方、親帯regionを先に画面へscrollし、その中で実mouse wheelを送ってからクリックすると成功した。最終のregionはy596・高16px、内部scrollTop78で、本文ボタンへ到達した。[段階ごとの生測定](evidence/t5-band-scroll-measurement.json)。親の可視化前に画面外iframeの描画フレームを待つテスト前提を修正し、実wheel・クリックとブラウザーPOSTの受理を確認する。製品ソースをこのために変更せず、画面の高さも増やさない。

### T5 実操作v5成功

通常配布の構築後はテストだけを変更し、built sourceから製品ソース・assetsは不変更。最終1726入力SHA `0f6aa687b978884128ec1d4e63c35f6db254417d361ca659fe960d72881c8691` で型検査0、関連unit12成功。float fallbackのunit寸法を初期wide→左右割当後の幅不足→compact再配分100pxから133pxへ移る条件に訂正し、同じ12件が成功した。以前の550×180の値は初期compactを通っていたため、後段fallbackの証拠にしない。

固定最終soda SHA `e5dc83fc72b870db21cedf253002a261f27e847f616bd8cd06c97bf7d057c0bf`、実配信app SHA `43a503c1c9235c6ae2f3acb835db821ccad0638a2f05cd08c6d778e5bef092ac` は実HTTPと一致。実CLI回帰は**3 passed/0 failed（21.4s）**。親帯の可視化→実wheel→iframe内の上下2ボタンから、対象ID/actionと相関するブラウザーPOSTの2xx受理まで成功。広幅の帯切替とpanel選択維持、帯のみの狭幅操作、panel付きの狭幅高さ上限を別々に確認した。続けて旧固定配布物の制御負例と、保存した同じ正例への切替復帰を実行する。

### T5 固定通常配布物による負対照

正例3件の成功後、同じテストbytes/modeと全1726入力、現在/旧/中間の4実行物を保存・照合した。ソースを一時書換えする代わりに、該当修正前の通常コンパイル済み配布物へ切り替えた。旧→現在の埋込製品差分はPaneView・paneLayoutと生成app.jsだけ、中間→現在はpaneLayoutとapp.jsだけ。Rust/Cargo/依存・静的renderer/CSS・CLI・Wry・例は不変更。旧appも実HTTPのSHAをmanifestと照合済みで、負例だけはcurrent entryの比較を明示解除した。現在正例では通常のentry比較を有効に戻す。

- 旧T4通常候補: **3 failed**。帯選択後の本文なし、band-onlyのcompact classなし、上下帯高322pxが上限17pxを超過という、それぞれの期待assertionで失敗。[全生出力](evidence/t5-nc-old-t4-negative.log)。
- 保存した同じ現在候補へ戻す: **3 passed（19.3s）**。全ソース・modeと実行物が一致してから次の条件を確認。
- 中間T5v2通常候補: **1 failed**。panel付きcompactで帯の上限自体は守るが、端末同時予約で予算0のままになり、帯選択後の本文が無い。[全生出力](evidence/t5-nc-middle-t5v2-negative.log)。
- 同じ現在候補・同じ1ケースへ戻す: **1 passed（5.5s）**。

```text
Error: expect(received).toBeLessThanOrEqual(expected)
Expected: <= 17
Received:    322
```

コンパイル失敗やfixture差異を負例と数えず、すべて実配布物の実assertionで確認した。反復はケース数に加算しない。[負対照receipt](evidence/t5-controls.json)・[T5検証](evidence/t5-validation.json)。T5の実装/検証は完了し、focused crossと新commitの正式smoke・最終focused R2を残す。

## test再検証: 最終T5コミットの正式起動確認

コミット`98ea7cc016d4256d1ea014fb51d2d2f8ad280b34`を同じ外部worktreeへcheckoutし、新しい固定通常候補で正式`aidev smoke`を再実行した。exit0、255.07秒。1726 source・67 runtime入力と4実行物のSHA/modeが前後一致、root設定はbytes/mode/cmpで復元した。[receipt](evidence/formal-smoke-r2.json)・[全生出力](evidence/formal-smoke-r2.log)。固定SDK/CLI/Chromium/GTKの全入口が成功し、実13ケース・部品/apps53ケースが現行配布物で成功した。Playwrightは既存Nodeから直接起動し、前回の依存install試行は発生していない。通常製品の再build/installはせず、部品fixtureはコミット済みの現在ソースからVite構築した。

```text
smoke: 20261203-native-display-layout
$ cd /workspaces/sodashiitsu-rust-smoke-display-layout && ./scripts/smoke --display-layout-fixed
```

末尾の生出力（全体は上のraw logに無改変で保持）:

```text
ok GTK WebView runs ordinary Vue login and real PTY keys, then releases WebKit while the server and PTY continue
ok GTK WebView follows same-origin links and refuses cross-origin navigation, redirects, new windows and native IPC
A connection to the bus can't be made
smoke: pass (exit 0)
```

AC3と帯の高さ上限/本文到達は、T5の新3経路・4条件の旧配布物負例・保存した同正例への復帰で追加実証した。全ACのtest判定をpassへ戻す。最終の計数は**Rust111＋Vue unit92＋Chromium66＝269固有ケース**で、前回の263へunit3・実CLI3を加えた。正式smokeや負対照の反復は加算しない。scope内の未解決失敗・skipは0。Linux以外、独立TUI文書配置、遠隔display配信、incognito host再起動後の保存は前述どおり対象外。最終focused R2で修正の独立再点検を行ってから着地する。

## 最終受入と台帳同期

最終focused R2は残指摘0で、R1のmust1/should1はT5で解消済み。strict検査はexit0。固定基準2026-11-29-v2の定義・ID・重み・noteを変えず、T13.02.display-layoutの1/7だけ受入へ更新した。全体は81.39965755637398%（前81.18643794016928%から+0.2132196162046908ポイント）、完全受入45/67は不変。部分20・未受入2、段階133/225。helperのcheckとprevious比較はprogressで一致した。[台帳照合](evidence/progress-acceptance.json)。着地前にdeliver承認後のstrictをもう一度行う。
