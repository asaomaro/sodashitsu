# テスト結果: 通常TUIの接続先選択と遠隔端末

## 固定候補と主担当の検証

全ソースの凍結、固定 TypeScript の切替処理・現行 Rust の認証/中継/状態/依存の主担当による直接照合後、既存 release target だけで検証する。Cargo と実製品の実行は主担当だけが所有する。ソースとバイナリのSHA、コマンド、生ログ、終了コード、tool応答は `.git/aidev-notification-fixtures/tui-machine-primary/` と `tui-machine-verification/` に保存中。最終受入時に参照可能な証跡へまとめる。

| 候補 | 結果 |
| --- | --- |
| v1 | 整形0、management-client loopback 5件合格。追加Viewer試験のsignal/SignalKind import不足でTUIコンパイル失敗。 |
| v2 | importだけ修正し再凍結。TUI169件合格、1件失敗。新しい同Target異realmの実Viewer試験も合格。 |
| v3 | Unix切断判定の試験だけ修正し再凍結。整形0、TUI170件合格、既存serverの実private lease失効試験1件合格、製品ビルド0。GUIは下記。management-clientは変更が無いためv1の5件を再実行しない。 |

v2の実行結果（生出力）:

```text
---- connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream stdout ----
thread 'connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream' (3528610) panicked at crates/tui/src/connection/machine.rs:408:9:
assertion `left == right` failed
  left: ConnectionReset
 right: UnexpectedEof
test result: FAILED. 169 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.42s
```

未読のHTTP応答を伴うUnix socketのdropではEOFだけでなくresetも切断を示す。試験を両方のエラー種別に対応させ、1秒以内に相手側が切断を観測する条件とbody上限の検査は保持した。取消所有の製品実装は変えていない。

v3の製品ビルドは終了0。固定 `soda` SHA256は `eae893c9a6b83a8c9b4980e3dd1f668ad18e44516cfacbf422d648ce288ad48e`、`sodactl` は `c94efaf2b2531e854b645b0c02ef14f035475f38bec962158e44d865643d453d`。

GUI normal R1はTUI操作前のfixture準備で失敗した。Aに保存済みsnapshotを写して `serve` しただけではrunが起動せず、`A-project/received` の待機が期限切れになった。主担当が `Hub::initial_terminal_tab` を直接読み、通常 `soda` がrun無しpaneを起こすことを確認した。通常ケースの事前準備とB再起動時は現行のstart APIで起こし、空タブケースは通常起動時の自動startも考慮してfixtureだけを修正する。製品は変更せず同じ固定v3を使う。

```text
File "scripts/smoke_terminal_machine_selection.py", line 180, in main
    fixture.until(lambda: (aproject / 'received').exists())
AssertionError: private fixture deadline
```

GUI normal R2はAの初期準備を修正後、一覧・Localの取消と再入力・無効候補の拒否・Bの選択と青画素の表示まで進んだが、Bへの実入力が不達となった。AのPTY記録は `676a69`、Bは空で、最後の実画面にもBのnonceと青画像が見える。主担当が `MachineReady` 分岐を直読し、入力停止を解除した後の `resume_input` 呼出しが無く、次の描画だけでは入力受付へ戻らない経路を確認した。製品の受け渡しを修正し、同じ固定GUIケースと実Viewer fixtureで再検証する。v3バイナリ・入力記録・画面とドライバは負対照として保持する。

```text
File "scripts/smoke_terminal_machine_selection.py", line 291, in select_b
    fence(bproject, 'g', 'remote-ready')
File "scripts/smoke_terminal_machine_selection.py", line 274, in fence
    raise AssertionError(label + ': PTY receipt fence timed out')
AssertionError: remote-ready: PTY receipt fence timed out
```

v4はhandoffで既存の `resume_input` を呼び、TTY backlogの除外を実Viewer試験でも確認する形に変更。TUI170件と製品ビルドが合格した。固定 `soda` SHA256は `b85ead036348e2aed63f07d4a98c2f510fc343be35f4079a37e607048c18f90c`。

| v4 GUIケース | 結果と範囲 |
| --- | --- |
| state-dir | 合格。通常の明示state-dir起動、A→Bの画像/実入力、q、呼出し元の赤/緑画素の復元、Bの同run継続。 |
| empty-a | 合格。空のAを復帰して入力不可のまま維持し、新run出現後はworkspace/tab/paneの明示選択を求める。 |
| cancel | 合格。実Bの応答を保留した候補からEscでAを復帰し、旧入力を両PTYへ漏らさない。 |
| normal R1 | Bの実入力とUnicodeキーまで合格。clipboard受領待ちで失敗。試験がCLIPBOARDへ設定した一方でPRIMARYを貼るShift+Insertを送っていた。 |
| faults R1 | 5ケース並列時、初期Localの文字は表示されたが赤画像の画素確認が失敗。原因は確定していない。画素条件は緩和しない。 |
| faults R2 | 同じ固定v4を直列で実行し、Local/Bの画素とB入力まで進んだ。実入力の返信喪失後、結果不明ではなく汎用切断理由を表示して失敗。 |

主担当は実際に使ったKitty配布物の `kitty/options/definition.py:3421,3470–3499` を直接読み、`Shift+Insert` がPRIMARY、`Ctrl+Shift+V` がCLIPBOARDであることを照合した。試験だけを後者へ修正する。今後の画像GUIは直列で検証し、並列時の失敗も生証跡を保持する。

faults R2の最後の画面はB名付き `connection unavailable; select again`。PTY記録はA=`676a69`、B=`6779`で、Bがyを一回受領しxは受領していない。自動再送をしない一方で、返信待ちの情報が切替処理で消える前にInputUnknownへ分類する経路が欠けていた。socket受信切断と入力のwrite途中失敗の分類を補強し、同じ実SSHケースで再検証する。

```text
File "scripts/smoke_terminal_machine_selection.py", line 436, in main
    observed('input-result-unknown', lambda s: 'input outcome unknown; select again' in s, 25)
AssertionError: private fixture deadline
```

v5は返信待ちのTransportと入力write失敗をInputUnknownへ分類した。TUI170件と製品ビルドが合格し、固定 `soda` SHA256は `53246a7179329433fb0affc2800dc310395d157b85598f20a586e52fd0865d3e`。

- normal R1は日本語キーとCLIPBOARD貼付けの実受領まで進んだ。遠隔の補助操作の拒否理由はheading末尾で列幅により切れ、画面の確認が失敗した。主担当が64列相当の実画面と非priority noticeの連結順を直接確認した。拒否理由をremote headingの先頭へ置き、画像貼付けでも入力の作業量解放を維持してpriority noticeを使う修正を行う。
- faults R1は、返信喪失の結果不明表示と手元への復帰・実入力まで合格した。続くB再選択で、fixtureが実際にはBackoffの利用不可行を選びWorkspaceを待って失敗した。画面の行には `(unavailable)` が表示されている。fixtureの前提としてBが実catalogでonlineになるまで最大22秒待ち、利用者に見える段階の検査はその後も維持する。
- 貼付け用データは、大文字の `PASTE-日本語-` と大文字hexへ変えた。試験用PTYプログラムの小文字単独描画コマンド（a/c等）を乱数が誤って実行し、後続の画像の前提を変えることを避ける。UTF8の実受領と画素確認は緩和しない。

```text
File "scripts/smoke_terminal_machine_selection.py", line 498, in main
    observed('remote-helper-rejected', lambda s: 'unavailable on remote machine' in s)
AssertionError: private fixture deadline
```

## 観測範囲

- 同Target異realmのViewer試験は実TCP WebSocketとPTY、実projection packet、切替・描画・ACK・入力送信を通す。購読済み状態をcfg(test) helperで用意するため、この試験だけでは購読のadmission handshakeを証明しない。通常の実SSH結合で補う。
- private leaseのGUI単独失効は観測しない。既存の実Unix/socket/token-reset失効試験、Unauthorized時のTUI fixture、GUIでの機器無効化/世代変更を組み合わせる（D6）。
- 実SSHはシステムOpenSSH clientからParamiko認証/転送fixtureを通して実Bの `soda bridge` へ接続する。対向OpenSSH sshd固有の相互運用は検証済みとしない。
- 実GUIの合格は後掲の候補・ケースに限る。追加負対照と別worktree起動は実行後に記録する。稼働中の製品/実状態/資格情報は変更しない。

## v6–v8 の検証と原因を分ける対照

証跡の基点を `.git/aidev-notification-fixtures/tui-machine-verification/` とする。各ディレクトリにコマンド、終了コード、生ログ、画面・観測記録を保存した。固定ソース・成果物とコマンドは各 `candidate-v{6,7,8}/manifest.json` にある。

v6 は `cargo fmt -- --check`、`cargo test --release --locked -p sodashitsu-tui --message-format=json`、製品 release build がいずれも終了 0。固定 soda SHA256 は `ebd3b258fe66d3c4ee8392cba2f83a0be52e71027be77a9a3b7293c0d81c58e2`。`./scripts/smoke --tui-machine-selection` の faults は終了 0。normal R1 は B 停止 API の `assert status == 200` で終了 1（`gui-v6-normal-r1/smoke.log`）。R2 と R3 は終了 1、通常退出後の緑画素待ちが期限切れだった（同 `gui-v6-normal-r{2,3}/smoke.log`）。R3 の生出力抜粋:

```text
pixels(evidence, 'caller-restored-green', (0, 255, 0))
AssertionError: private fixture deadline
```

D8 の対照では、同じ固定 v6 と元の marker 位置で stderr のみ pipe に分離し、`python3 .git/aidev-notification-fixtures/tui-machine-primary/stderr-primary-control.py <candidate-v6/soda> <candidate-v6/sodactl>` が終了 0。元の赤・緑画素、termios と B 継続を確認した。捕捉した stderr は 23 bytes で既知の `terminal viewer closed\n` に一致し、正常終了後の表示が緑を上書きしたことを支持する。`stderr-control-pipe-r1/command.json`, `run.log`, `machine-*/observations.json`。端末一般で resize が画素を失わないことの証明ではない。

製品を起動しない Kitty 対照（`kitty-primary-control-r{1,2,3,4}/command.json`, `run.log`, `primary-*/observations.json`）は区別する。R1 は終了 0 だが実 PTY 寸法未確認で resize の証拠として不十分。R2 は終了 1、実寸法が `71,22` のままで以下の assertion に失敗した。

```text
AssertionError: narrow PTY size did not change
```

R3/R4 はそれぞれ full draw なし/ありで終了 0、実 PTY `71,22 → 44,8 → 71,22` と primary 復帰後の赤・緑画素を観測した。コマンドはいずれも `python3 .git/aidev-notification-fixtures/tui-machine-primary/kitty-primary-resize-control.py .git/aidev-notification-fixtures/tui-images-primary/extracted/usr/bin/kitty`（実際の絶対パスと driver hash は各 command.json）。

D8 の quiet TTY 退出修正後の v7 は整形・製品 build が終了 0。TUI は v6 と全関連ソースが同一という manifest の記録に基づき v6 の結果を継承した。固定 soda SHA256 は `8f1a269c0a2d873929be6d9191aecdf8f408f8281d907c3fafcc87b9f7b0b107`。`gui-v7-matrix.json` の normal、faults、state-dir、empty-a、cancel はそれぞれ終了 0。`related-v7/manifest.json` の default_launch、local_attach、viewer、input、cycle、tab_reconnect も各終了 0。各コマンドと script hash は同 manifest にある。

追加した picker Transport 切断後の取消復旧ケースを修正前 v7 に実行した意図した不合格は、`./scripts/smoke --tui-machine-selection`（mode `cancel-reconnect`）で終了 1。`gui-v7-cancel-reconnect-negative-r1/command.json` と `smoke.log` の抜粋:

```text
observed('picker-reconnected-remote', lambda s: nonces[1] in s and 'private native B' in s, 25)
AssertionError: private fixture deadline
```

D9 修正後 v8 は整形、TUI release test、製品 build が終了 0（`candidate-v8/manifest.json`）。soda SHA256 は `7112f30e8b98a33bfd5836ef8729cf1167d6def8b2442401e824adb6051c1c98`。同じ `cancel-reconnect` は `gui-v8-cancel-reconnect-r1/command.json` で終了 0。v8 の残る5ケースも直列で終了0となった（後掲）。追加の変異による負対照と形式smokeの結果を別節に記録する。

実 SSH は system OpenSSH client → Paramiko 認証・転送 fixture → 実 B の soda bridge。対向 OpenSSH sshd 固有の相互運用は未検証。GUI 中の private lease 単独失効は観測せず、既存 server lease 試験と TUI Unauthorized fixture を組み合わせる。完全に同じ pane/run の異 realm は別 Viewer fixture の範囲であり、実サーバーの run は通常生成される。未完了だったGUI・追加負対照・別worktree通常起動は後掲の実行結果で判定する。独立最終レビューはreview工程で実施する。

## v8 の固定候補による最終の結合確認

`python3 .git/aidev-notification-fixtures/tui-machine-primary/resume-v8-matrix.py` は、保存済みv8を使って `./scripts/smoke --tui-machine-selection` を直列実行した。Cargoは呼ばない。`gui-v8-matrix.json` と各 `command.json` / `smoke.exit` が実コマンドと実行したscriptのhashを保持する。

| モード | 結果と主要な観測 |
| --- | --- |
| normal | 終了0。B名/nonce/青画素、通常キー/日本語/CLIPBOARD文字貼付け、遠隔helper/画像貼付けの拒否、A復帰、同peer/runの物理再接続、runのみ交代/peer交代で自動入力なし、明示再選択、狭い一覧のページ移動と取消。 |
| faults | 終了0。実入力返信喪失は結果不明表示・再送なし、A復帰、B再選択、無効化とprofile世代変更による失効、明示再選択後の入力。 |
| state-dir | 終了0。明示 `soda --state-dir ABS` の通常入口から最初のB選択・画像・実入力。重複する全normal手順は繰り返さない。 |
| empty-a | 終了0。空のAへ入力不可で復帰、新run出現後は自動選択せず明示選択。 |
| cancel | 終了0。初回描画待ちの実B候補をEscで取消し、Aの表示と実入力を復帰。待機中の入力漏れなし。 |
| cancel-reconnect | 終了0。別実行で一覧中に物理SSH接続だけを閉じ、同peer/run・新物理IDを観測してからEsc。Bの再描画/青画素/実入力を復帰し、一覧中のxはA/Bに不達。 |

全6ケースで `soda_exit=0`、`tty_restored=true`、元callerの赤/緑画素とBの同じrunの継続を検査した。通常起動の関連6本はv7で全合格。v7→v8はpickerのOrigin Transport扱いと対応unit/追加GUIだけの差分であり、それら6本が使うローカル動作に変更がないため全量を二重実行しない。

入力framingの負対照は、`negative-input.py candidate-v8 negative-input-v8-r1` が一覧開始の `discard_input` 前にpendingを不正消去する一条件だけを変更してreleaseの変異テストbinaryを作成した。実行後 `cmp=0` でソースを復元し、保存済みv8正例で同じ一件が合格した。元の171件に再加算しない。

```text
$ <変異TUI binary> interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads --exact --nocapture
assertion failed: input.take().is_none()
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 170 filtered out; finished in 0.00s
$ <保存済みv8正例binary> interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads --exact --nocapture
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 170 filtered out; finished in 0.00s
```

run照合の負対照は、`negative-run.py candidate-v8 negative-run-v8-r1` が `connect_restored_tab` の `connection.verify_restore(expected)?` だけを外してreleaseの変異sodaを作成した。実SSHの同peer内でrunだけを交代させる同じ試験は、不正な新runへのキー受領を検出して失敗した。`cmp=0` と全凍結ソースのSHA一致を確認し、生成先のsodaも保存済みv8へ復元した。同じ保存済み正例のrun-only試験は終了0。normal内の同条件を正例数へ二重加算しない。

```text
$ ./scripts/smoke --tui-machine-selection # 変異soda、RUN_ONLY=1
  File "scripts/smoke_terminal_machine_selection.py", line 649, in main
    assert (bproject / 'received').read_bytes() == baseline, 'new run received stale input'
AssertionError: new run received stale input
$ ./scripts/smoke --tui-machine-selection # 保存済みv8、RUN_ONLY=1
smoke.exit: 0
```

`v8-controls.json` は各実コマンドと親プロセス終了0を記録し、両変異のmanifestが個別の失敗/復元/正例の終了コードを記録する。最初のstderr-v8-smoke-r1はhelperがstderr分離フラグを設定しておらず、観測値もstderr_pipe=falseだったため、非TTY対照の成功には数えない。helperへフラグを明示し、r2で目的の条件を観測する。製品sourceの変更はない。

非TTY診断の対照r2は `run-fixed-stderr-smoke.py candidate-v8 stderr-v8-smoke-r2 smoke-only` が終了0。`stderr_pipe=true`、既知の正常退出メッセージ23bytes、SHA256 `57b9e5ee9a3b5591669e6fa44d7a572e89c6eb06a5bdd79f72be098183af29e7`、`exit_diagnostic_matches_known=true` を実際に観測した。対話TTYではcallerを上書きせず、非TTYへの診断は維持するD8の両条件を区別した。

## 保存した証跡

`evidence/verification-observations.tar.gz` と隣のJSON索引へ、コマンド・生ログ・終了コード・ソース/バイナリhash・tool応答全文・実画面・試験driverをまとめた。SHA256は `3e3f82bac02597c4bdcf2fdb3f24a1e97a7110ecec88cc0a41d86b35bd0b0881`。実行binary・build artifacts・private state・鍵・資格情報は含めない。失敗した候補や不十分な対照を削除せず、成功の範囲と分けて保持する。

コミット済み別worktreeでの正式な `aidev smoke` は以下で合格。独立最終レビューはreview工程で行う。

## 起動確認（smoke）

固定v8とコミット `40c3df0e` の別worktree `/workspaces/sodashiitsu-rust-tui-machine-smoke-40c3df0e` から通常入口でA→Bの画像・実入力・退出とTTY復元を観測した。作業元configは一時的に対象コマンドだけを選び、元bytesへの復元を `cmp=0` とSHAで確認した。実行時のconfigと復元値はoutside manifestへ保存した。

```text
smoke: 20261128-native-tui-machine-selection
$ cd /workspaces/sodashiitsu-rust-tui-machine-smoke-40c3df0e && ./scripts/smoke --tui-machine-selection
machine selection evidence: /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-machine-outside/gui/machine-5c73d4d64fd080ad73ef8a70
dbus-run-session: ignoring unknown child process 108
smoke: pass (exit 0)
```

証跡 `evidence/outside-smoke.tar.gz` SHA256 `68d8ade4aea893d48d51963f274b00f277ff4a3a74eb257b165e6e7b7b15b3eb`。tool応答全文・コマンド・終了コード・実画面・元configとcmp/SHAを含む。実行binaryやprivate資格は含まない。

## 受け入れ基準ごとの判定

| AC | 判定と根拠 |
| --- | --- |
| AC1 | pass。catalog/openの境界試験、通常一覧、実SSH先のworkspace/tab/pane選択、disabled拒否、empty-aの空/新run。 |
| AC2 | pass。normalのB名/nonce/青画素・後続更新・通常キー/UTF8/CLIPBOARDの実PTY受領。 |
| AC3 | pass。同Target異realmの実Viewer fixture、入力framing負対照、実同peerのrun交代/peer交代、補助拒否・遅延結果の破棄、run照合負対照。 |
| AC4 | pass。同peer/runの新物理接続と新規描画後の入力、切断からA復帰、一覧中の物理切断後の取消復帰。 |
| AC5 | pass。実Unix private lease失効1件とUnauthorized fixture、faultsの結果不明/無効化/世代変更、投影/ACK失効のTUI試験、全GUIのTTY復元とB継続。GUIでleaseだけを失効した証明ではない。 |
| AC6 | test範囲pass。関連6本、コミット済み別worktreeのsmoke、利用文書とcross指摘0。最終独立レビューはreview工程で記録する。 |
| AC-I1 | pass。通常のCtrl+B mと案内、Escで元の画面/入力。 |
| AC-I2 | pass。矢印/Enterの各段と取消、実候補の描画待ち取消、同宛先/runの復帰。 |
| AC-I3 | pass。normalの小画面と画面外disabled-13までのページ移動、キーだけのA復帰。 |
| AC-I4 | pass。held candidateのEsc、実Viewerの描画/ACK前の停止とhandoff後の再開。 |
| AC-I5 | pass。同read/部分UTF8/貼付けの決定的fixtureと負対照、実SSH切替待ちのA/B不達、切断中の一覧とq。 |

主計数は **190件合格・0件失敗**。TUI171 + 未変更management-client loopback5 + 実server lease1 + 最終v8のGUI6 + 関連6 + 別worktree起動1。二つの変異負対照、旧v7の取消復旧負例、補助対照、保存済み正例の再確認、過去候補の反復は加算しない。非TTY診断の追加対照もこの主計数には加算しない。関連6本はv7の固定候補で確認し、v8の影響外として継承した。全リポジトリ/全OSの検証件数ではない。

## 未検証の穴（skip / 環境不足）

- このworkはLinuxの通常workspace-tab TUI。macOS/WindowsのTUI・SSH先の全補助操作・画像クリップボード貼付け・本文scrollback操作は対象外であり親に残す。
- 対向OpenSSH sshd固有の相互運用は未検証。実OpenSSH clientとParamiko転送fixtureから実bridgeまでの経路を確認した。
- GUIのprivate lease単独失効は未観測（D6）。既存serverの実失効とTUI Unauthorized、GUIのscope失効を組み合わせた。
- 追加キーの既存extended-keys fixtureはxdotool不足の既知の制約があるため今回再実行せず、既存の6本とTUI unit範囲のみ継承する。
- 資源削減率・RSS/PSSは今回未測定。TS互換や旧状態の初回移行を実装・受入したとは扱わない。
