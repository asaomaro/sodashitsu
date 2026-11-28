# 検証記録

## T2 局所検証

`web/src/components/AgentTerminalWindow.vue` の既存 `Client` に画像オプトインを追加した。固定run・所属・失効を保つ契約と実窓スモークの購読paramsを更新した。新しい graphics 単体ケースはクライアントの受け渡しと同run入力を確認するもので、実画素の受け入れはT3で行う。

- `cd web && pnpm exec vitest run tests/client.test.ts tests/protocol.test.ts tests/terminal.test.ts`: 230 passed、exit 0。
- `cd web && pnpm run typecheck`: exit 0。
- `cd web && pnpm exec playwright test --config playwright.inline-paint.config.ts`: 既存描画所有/Blob解放/履歴の4 passed、exit 0。
- `scripts/smoke_desktop_agent_webview.py` のPython AST構文検査: exit 0。実WebKit窓はT3の同一候補から検証する。

初回Playwrightは通常configから画像専用specを指定したため `No tests found`、exit 1。専用configへ訂正した結果は上記のとおり。実装失敗や成功件数に混ぜない。アンカー外のconfig探索は1件。新機能追加であり既存不具合の是正ではないため、旧版Rust全体の負対照buildは実施していない。

コマンド・PTY/session/終了情報を含む生ツール記録: `.git/aidev-notification-fixtures/kitty-ui-t2/tool-results.json`。局所結果を全workの受け入れ完了として扱わない。

## T1 実採取の初回失敗（修正前）

Rust側の単純なKittyケースは通ったが、実Chafa PTY採取の同じ固定unit binaryで失敗した。原ログ `kitty-core-t1/chafa.log`、候補とコマンド詳細は同scratch内の実行記録に保持する。実行入力は `SODA_KITTY_FIXTURE=.git/aidev-notification-fixtures/kitty-cli-primary/kitty-opaque-pty-output.bin`、フィルター `--ignored --exact live::tests::captured_chafa_split_image --nocapture`。

```text

running 1 test

thread 'live::tests::captured_chafa_split_image' (2564156) panicked at crates/terminal/src/live.rs:452:9:
assertion `left == right` failed
  left: None
 right: Some((1, 0, 0))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test live::tests::captured_chafa_split_image ... FAILED

failures:

failures:
    live::tests::captured_chafa_split_image

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 15 filtered out; finished in 0.01s
```

rootは実採取の13 APCを再読し、512Bの10本文が非canonical pad bitsを含むことを確認した。末尾 `/w+f7/P=` は復号後に再符号化すると `/w+f7/M=`。本文の意味を担わない末尾bitをRust標準decoderが拒否していた。原入力と元画像を補正せず、受信rawから画素期待を求める方針は維持する。RFC 4648 §3.5、Chafa 1.14.0の `chafa-base64.c:97–103` と固定base64 crateの設定をrootが直接確認した。詳細は研究記録へ追記する。これはcoding中の失敗であり、test工程の合否・差し戻しを先取りしない。

## T1 実装後の局所検証

- 本体のCargoは既存release targetへ集約し、`--release --locked --offline` を使用。先にソースと試験を固定してroot静的確認、T1独立点検R1を通した。D5の変更差分はR2で再点検し、両方指摘0。
- D5後の固定terminal候補: unit 15、integration 34（live 7/native_engine 7/response_role 5/native_parser 4/render 11）、opaque実Chafa採取1が成功。通常runでignoredだった採取ケースは別に明示実行しており、未実行の成功として数えない。
- scratchの固定依存で実物VTEを参照し、`--no-default-features` のcore/ANSIをcompileした。現行ANSI単体は51成功/既存OSC 6失敗、coreの29成功はその部分集合。7e5c96ccのsourceを別scratchで同依存から実行し、baselineのcore 28/ANSI 50成功に同じ6失敗がある。今回の新規lifecycle 1件は両構成で成功。
- kernelは実物sourceのunitを実行し149成功/既存window_title 1失敗。新Kitty 7件は149内。元の上限32と試験の4096期待が食い違っており、rootが7e5c96ccと定数・push/pop・試験のbyte一致を照合した。baselineのkernel再buildは不要と判断した（実行でのbaseline比較とは区別）。
- 初回のD5前server固定unit候補でownerのEOF正常/poison/無出力10秒回収3件と既存WS/Mux画像3件が成功。最新terminal候補と混同しない。decoder修正後の配布サーバーでの実経路確認はT3に残す。
- `cargo fmt -- --check`、`git diff --check`、decoder復元のcmpはexit 0。初回fmtは新owner試験assertの1箇所だけexit 1で、最小整形後に再確認した。PNG/Base64/VTE/Serde/memchr等のscratch lockは本体の使用versionと一致。

Rustの重複を除いた局所成功は250件とD5前server 6件。VTEのcore/ANSIを重複加算せず、kernel7とterminalの絞込み再実行も二重に数えない。既存7失敗を成功へ置き換えず、このworkで追加したKittyと既存PNG/VT/所有の必要検証の結果と分ける。既存のvendor単体試験の追従課題は `.aidev/backlog/native-terminal-verification.md` に2項目で記録した。

### 修正の正負と証跡

D5前の固定terminal-unitで同じ `captured_chafa_split_image` が赤、D5後の候補で元のopaque採取を変更せず同じ試験が緑。製品decoder1行だけを旧設定に戻したsnapshotと、その後の固定copyへの復元cmpを保存。旧binaryの実行と新sourceのsnapshotは区別し、snapshot取得時に再buildしたと主張しない。新しいdecoderのunitではcanonical/noncanonicalの同rawと不正padding/文字集合の拒否も確認した。

生ログ、compile JSONL、固定binary SHA、source snapshot、lock比較は `.git/aidev-notification-fixtures/kitty-core-t1/`。実コマンド・manifest/固定binary・環境・filter・観測済みexit/sessionは `tool-raw-results.json` に補足し、個別 `.exit` を保存した。取得していなかったnested tool返却のchunk_id/wall_timeは復元不能であり、復元可能な履歴と要約を完全なtool返却JSONとは扱わない。初回metadata等で個別exitが未観測だったものはnullとし数値を補わない。

### 追加で観測した失敗

VTE core実行の末尾（ANSIとbaselineでも同じ失敗名・値）：

```text
test tests::unicode ... ok

failures:

failures:
    tests::exceed_fixed_osc_buffer_size
    tests::exceed_max_buffer_size
    tests::fixed_size_osc_containing_string_terminator
    tests::osc_c0_st_terminated
    tests::osc_containing_string_terminator
    tests::parse_osc_max_params

test result: FAILED. 29 passed; 6 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

```

kernel全unit実行の末尾（タイトル上限の静的一致を別途確認）：

```text

failures:

failures:
    term::tests::window_title

test result: FAILED. 149 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s

```

最初のkernel単体buildは既存test fixtureの `CellExtra` に `inline_image` が無くE0063。そのtest初期化1行だけをD6で追従後compileに成功した。最初のoffline metadataは全platformの未cache依存で失敗し、Linux限定で成功。baseline scratchの初回locked実行もlock生成が必要で失敗し、固定依存を確認してから実行した。これらを製品の実行時不具合や成功件数に混ぜない。

1行の透明採取を2行opaque専用の試験に渡した追加実行は入力条件の誤用で失敗した。原ログ `chafa-alpha-fixed.log` を保持し、この実行から透明画像の採否を推論しない。正しいopaque指定の結果は成功で、透明画像のためだけに製品やテストの期待を改変していない。

T1/T2のログ・実行記録・sourceとbinary checksumの持ち運べる控え: `evidence/t1-t2-verification.tar.gz`（SHAと件数は隣のJSON）。実行ファイルと外部Chafaパッケージは含めず、保存済みscratchの固定候補と区別する。

## T3 配布前の静的確認

rootは新PTY fixture、共通Web helperと両spec、専用config、既存machine fixtureのKitty分岐、smoke入口と文書、GTK新scriptを実物で確認した。ビルド前に、現在のnonce/countと採取ファイルの対応、markerと画像commit/ACKのsequence、切断後に新しく開いた物理接続、期限後の最終命令の到達を待つよう試験の同期を修正した。画像の旧状態や、命令送信前から空だった画面を合格根拠にしない。

Webの画像到着とfocusは保持した実CLI最終フレームから、GTKは実サーバーの画像付きcommitを保持して確認する。通常の実TTYを継承した直接Chafa実行も別に残す。GTKのfocusはコンテナーdivと入力textareaを区別し、DOMは位置/selection/sliderの読取補助、画素はGDKで採取する。個々の診断の失敗で元エラーや他のログを失わないようにした。

Chafaの配布前確認はrootで8個のpackage SHA-256に一致、隔離実行ファイルの `--version` が1.14.0。外部ライブラリパスはその子プロセスだけに渡した。保存したチェック返却は `.git/aidev-notification-fixtures/kitty-cli-primary/t3-package-preflight.json`。この節は静的確認と入力条件の確認であり、配布ビルド・E2E/GTKの成功を先取りしない。

## T3 固定配布候補の実行結果

候補は `.git/aidev-notification-fixtures/kitty-t3/candidate-v1/`。rootが実バイナリーとコピーのSHA、Web資産の内包、実行前source SHAを照合した。候補は初回snapshot `5d33f760` とT3差分から構築した。後のGTK修正はテストの入力部品だけで、Rustと配布Vue・資産・候補を変更していない。初回manifestを残し、`final-tests.sha256` に実行時の試験sourceを別記録した。

| 成果物 | SHA-256 |
| --- | --- |
| soda | `b56047c5c5fd74c0d7e274cd60200c648dcae65a5449795adbb96a3cf9af907f` |
| soda-desktop-webview | `cc9568e367859113190394c3cbecfa71c537a8ebd870207bc06e7dec538724e7` |
| app.js | `4dc26d17d44182abc89cfe3333eb697907d3420cdba181ff1248ee7caffaa89e` |
| app.css | `1e5f2669c634657c3c0c27281a7b49f074fc51eb8f656d0b09858030d9a4f58e` |

- Web: 53 files / 733 tests成功、型検査と配布build成功。T2の230件はこの733内なので重複しない。
- Kitty専用Playwright: 4/4成功（1.2分）。通常ローカルの実CLI・画素・文字/部分上書き/消去/通常代替・履歴と同run入力、保持した実出力の最終フレーム/取消/期限後拒否/入力とquery継続、8資産、実OpenSSHで同UUIDのA/B・機器とworkspace切替・新しい物理接続/同run再購読・新run/peer再起動を確認。
- 同じ候補の既存回帰: ローカルPNG 3/3、SSH PNG 1/1、machine workspace 1/1成功。ブラウザー計9件。
- X11/WebKitGTK: 新画像scriptと既存固定run専用窓scriptが各exit 0。新scriptは実Chafa raw中心(15,159,239,255)とhostの1016画素、同じ画像commitのpane/run/sequence ACK、`psi`の1回ずつのPTY/WS入力、履歴とlive最下端への復帰、selection/wheel、native閉じる部品と端末のfocus維持、Aの別窓、旧run失効を確認。
- rootもGTKの `draw.png`、`history.png`、`a-draw.png` を直接閲覧し、DRAW/AFTERの文字と画像の位置、履歴で同じ文字と絵が残り、A/Bの別色であることを確認した。

生の実行ログ/commands/full tool JSON/session/exit、初回と最終source、raw CLI出力とwinsize/色、受信WSと画素は `.git/aidev-notification-fixtures/kitty-t3/` と `kitty-t3-gtk/`。持ち運べる控えは `evidence/t3-distribution-verification.tar.gz` と隣のSHA/件数JSON。候補バイナリーは控えに含めず、scratchに保存している実物と区別する。

### T3の初回失敗と訂正（修正前の生出力）

最初のreleaseコマンドはコンパイル開始前にPATHで失敗。絶対Cargo pathで同じsourceを再実行し成功した。

```text
/bin/bash: line 1: cargo: command not found
```

既存ローカルPNGの初回file filterはPlaywrightの絶対pathへ誤って先頭を固定し、test未検出で終了。正しいconfig/filenameで3件を実行し成功した。製品失敗や成功件数には混ぜない。

```text

```

新GTK run1はXvfb未指定でアプリ起動前に失敗（既存抽出物を明示して訂正）。run2はテスト側でfocusを持たないhostを `grab_focus` し失敗。非clickの文字入力だけENTRYへ最小修正し、hostを実際にクリックする操作は維持した。run2の画面・WS・treeをteardown前に保存し、同候補のrun3が成功した。このテスト修正のためのRust再buildや新しい製品差分は無い。

```text
             ^^^^^^^^^^
  File "/usr/lib/python3.12/contextlib.py", line 137, in __enter__
    return next(self.gen)
           ^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_clipboard.py", line 46, in x11
    assert binary, "Xvfb is required (or set SODA_TEST_XVFB)"
           ^^^^^^
AssertionError: Xvfb is required (or set SODA_TEST_XVFB)
Traceback (most recent call last):
```

```text
libEGL warning: Ensure your X server supports DRI3 to get accelerated rendering
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_agent_kitty.py", line 346, in <module>
    main(soda, desktop, chafa, libs, evidence)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_agent_kitty.py", line 226, in main
    physical_type('p', surface[TERMINAL])
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_webview.py", line 59, in physical_type
    assert node.get_component_iface().grab_focus()
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
```

## 受け入れ基準との対応（配布検証後）

| AC | 検証と現状 |
| --- | --- |
| AC1 | pass: 実PTYの直接Chafa、同winsize採取のraw色、ChromiumとGDK画素、文字と位置。途中は未表示、実最終命令の解放後に画像を採用。 |
| AC2 | pass: 上書き/消去/通常代替/履歴と現在画像、同run再購読、A/Bとworkspace/物理/run/peerの変更。 |
| AC3 | pass: T1の寸法・構文/末尾bit/padding・8枠/PNG符号化・期限/CAN/SUB/reset/EOF/poisonと回復、実PTY ownerの無出力回収。配布Webでも未完中の文字/query/入力・取消/期限後拒否と新CLI回復を確認。外部媒体はT1で拒否し、rootが画像処理に外部ファイル/URL/コマンドを実行する経路がないことを実読確認した。 |
| AC4 | pass: 配布候補と回帰、修正コミット594bb450の別worktree起動、fresh final指摘0を確認。 |
| AC-I1 | pass: 通常Webと専用窓の各現在対象、自身の色、離脱/旧runの分離。 |
| AC-I2 | pass: 完成した現在の実出力だけ採用、未完/拒否は非表示、承認操作を増やさない。 |
| AC-I3 | pass: Chromium/GTKで履歴の絵を読みlive最下端へ戻り、同runの1回の入力と新出力を確認。 |
| AC-I4 | pass: 最終実出力/commitを保持して別の既存部品へfocus、画像到着後も保持。GTKの端末focusも維持。 |
| AC-I5 | pass: 実画像上のselection/マウスとwheel、文字の行と画像、同runの次入力。 |

## 配布検証時点の件数と残件

重複を除く成功は1004件（Rust256、Web733、描画DOM4、配布ブラウザー9、GTK script2）。RustにはD5前候補のserver関連6件が含まれ、最新配布物の実経路で補っている。既存vendorの7失敗は前述のとおり別記し、global全テストが緑とは主張しない。今回の必要範囲に未解決の実装/実行失敗や環境skipはないが、AC4の外部起動・fresh finalが残るためwork全体の受け入れ完了ではない。

他OS/Wayland、独立TUIの画像描画、Sixel、今回指定外のKitty命令/画像形式は受け入れ範囲外。Chafaの未使用bitを受けるが原画像の意図したalphaを修復しない。期限は既存ParserがGを認識した時から数え、まだ同期rawのままのバイトは既存同期資源の予算に従う。

Codingの追加探索8件は、T2の専用test config等1件、T3 Web側のfixture API/graphics shape 2件、GTK側のrelay/renderer 2件、rootのSession所在・応答所有の所在・実採取のBase64一次調査3件。T1実装担当とowner試験担当は0件として報告された。内部読解と外部一次照合の担当を分け、task数や成功数へ探索件数を混ぜない。

## test工程・外部worktreeの初回実行失敗（修正前）

外部 `a60caf3b` worktreeを作り、配布候補を再buildせず一つの実CLI利用を `aidev smoke` から実行した。rootの準備ではcurrentポインター未設定、CLIが扱わない引用形式、grepを完全titleへ誤って先頭固定した3件を訂正した。これらは実app試験の開始前の指定不備で、各原ログとexitを `kitty-final-smoke/` に保持し設定は毎回元bytesへ復元した。

その後に実行した1ケースは、`c`のカーソル更新で画像DOMが置き換わる瞬間の `boundingBox()` がnullになって失敗した。主worktreeの同caseは成功済みだったが、この外部の失敗を無視せず、試験の座標取得を現在の要素が成立するまでpollする修正へ差し戻す。候補のRust/Vueに変更は加えない。

```text
smoke: 20261128-native-kitty-cli-images
$ env SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/kitty-t3/candidate-v1/soda SODA_TEST_CHAFA=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/kitty-cli-primary/extracted/usr/bin/chafa SODA_TEST_CHAFA_LIBS=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/kitty-cli-primary/extracted/usr/lib/x86_64-linux-gnu SODA_TEST_KITTY_LOGDIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/kitty-final-smoke/pty node /workspaces/sodashiitsu-rust/web/node_modules/@playwright/test/cli.js test --config /workspaces/sodashiitsu-rust-kitty-cli-smoke-a60caf3b/web/playwright.kitty.config.ts --grep 'real Chafa pixels and text remain owned by the current local run'

Running 1 test using 1 worker

(node:2664693) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] web/tests/terminal-kitty-images.spec.ts:11:1 › real Chafa pixels and text remain owned by the current local run
  1) web/tests/terminal-kitty-images.spec.ts:11:1 › real Chafa pixels and text remain owned by the current local run

    Error: expect(received).not.toBeNull()

    Received: null

      27 |   await expect.poll(()=>wire.sent.some(v=>v.method==='pane_ack'&&(v.params as any)?.pane_id===pane&&(v.params as any)?.run_id===run&&(v.params as any)?.sequence===commit.sequence)).toBe(true);
      28 |   await input(page).press('c');await expect(tile.last()).toHaveCSS('opacity','0.55');
    > 29 |   const box=await tile.first().boundingBox();expect(box).not.toBeNull();
         |                                                              ^
      30 |   if(!box)throw Error('image tile has no visible bounds');
      31 |   await page.mouse.move(box.x+1,box.y+box.height/2);await page.mouse.down();await page.mouse.move(box.x+box.width-1,box.y+box.height/2,{steps:4});await page.mouse.up();
      32 |   await expect(activePane(page).locator('.xterm-selection div').first()).toBeVisible();
        at /workspaces/sodashiitsu-rust-kitty-cli-smoke-a60caf3b/web/tests/terminal-kitty-images.spec.ts:29:62

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    web/test-results/terminal-kitty-images-real-355de-ed-by-the-current-local-run/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: web/test-results/terminal-kitty-images-real-355de-ed-by-the-current-local-run/error-context.md


  1 failed
    web/tests/terminal-kitty-images.spec.ts:11:1 › real Chafa pixels and text remain owned by the current local run
smoke: fail (exit 1)
```

失敗のteardown前DOM/WSは `kitty-final-smoke/pty/local-failure-*`、Playwright画面は外部worktreeの `web/test-results/`。外部worktreeは保存し、`.aidev/config.yml` はSHA `436b33e8b35b68aa7faa6d9f44503c4361f53bd8e4574abaf630ddd435ae2500` の原本へ復元済み。外部のaidev実行記録によるmetrics差分と、製品source差分は分けて扱う。

表示用コードブロックの行末空白だけを省略している。省略前の完全なstdout/stderrは各raw logと証跡に保持し、エラー本文や判定を要約へ置き換えない。

差し戻し後は `visibleBounds` が現在のLocatorから非ゼロの矩形を得るまでpollする。selection、部分上書き、8画像/画面の同類取得にも適用し、nullを成功とする代替や固定sleepを加えていない。root静的確認・cross R2指摘0、再開codingの追加探索0。修正コミットの外部起動が成功するまでtestを承認しない。

## 起動確認（test再開後）

`594bb450` の別worktree `/workspaces/sodashiitsu-rust-kitty-cli-smoke-594bb450` から、同じ既存candidate-v1を起動して実Chafaの1ケースを確認した。CLIの記録先は主work、選択コマンドのcwd/実行sourceは別worktree。`aidev smoke` の全登録commandやbuildを重ねず、今回の入口の通常ログイン・実CLI/画素・履歴・同run入力を含む一つの操作を選んだ。外部の資産とtest/helper/PTY sourceはコミットのbytesに一致し、製品source差分は0。

```text
smoke: 20261128-native-kitty-cli-images
$ cd /workspaces/sodashiitsu-rust-kitty-cli-smoke-594bb450 && env SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/kitty-t3/candidate-v1/soda SODA_TEST_CHAFA=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/kitty-cli-primary/extracted/usr/bin/chafa SODA_TEST_CHAFA_LIBS=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/kitty-cli-primary/extracted/usr/lib/x86_64-linux-gnu SODA_TEST_KITTY_LOGDIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/kitty-final-smoke-v2/pty node /workspaces/sodashiitsu-rust/web/node_modules/@playwright/test/cli.js test --config /workspaces/sodashiitsu-rust-kitty-cli-smoke-594bb450/web/playwright.kitty.config.ts --grep 'real Chafa pixels and text remain owned by the current local run'

Running 1 test using 1 worker

(node:2671347) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] web/tests/terminal-kitty-images.spec.ts:11:1 › real Chafa pixels and text remain owned by the current local run
  1 passed (9.2s)
smoke: pass (exit 0)
```

rootの `.aidev/config.yml` は実行中だけ対象commandへ絞り、finallyで元の全登録command/bytesへ復元した。復元SHA `436b33e8b35b68aa7faa6d9f44503c4361f53bd8e4574abaf630ddd435ae2500`、復元exit 0。先の失敗worktreeも保存しており、失敗を修正後の成功で上書きしていない。新しいworktreeの非aidev source差分もexit 0。証跡 `evidence/external-smoke-verification.tar.gz` に最初の準備不備、実際の失敗、修正後の成功、全返却metadataと設定復元を保存した。

AC4の外部起動確認はpass。fresh finalはreview工程で行う。新しい成功case数を増やさず、1004 uniqueの既存1ケースの再確認として扱う。試験のbbox同期の失敗は修正済みで、今回の必要範囲の未解決失敗/skipは0。前述の既存vendor 7失敗と範囲外の入口は引き続き別記する。

fresh final R1はmust/should/nitすべて0。rootの要件/価値・一次照合、coverage 9/9、外部起動passと合わせ、AC4もpassとして今回支持範囲を受け入れる。globalの既存vendor失敗と全移行の残件は取り消さない。
