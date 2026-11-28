# テスト結果: 通常TUIの履歴閲覧・選択・コピー

固定正例は candidate-v5 の `soda` SHA-256 `cbf5455b4660cf3f47339aa0f9d3815de75d744cfadd7fbd87e5ef4fe10214b7`。Web配布assetを生成してからRustへ埋め込み、同じ保存バイナリで検証した。負対照2件と各復元正例の組を確認済み。crossは指摘0件。正式test工程は成功。最終独立レビューR2は残指摘0。

## 完了した検証

- fmt・Web build・製品 release locked build: 終了0。
- Web protocol/terminal 58件、terminal render 12件、TUI 205件、server terminal_stream 14件: 合計289件成功。serverの既存ignore 1件は成功数に含めない。
- 埋込みWebの必須行メタデータ: 型確認と実ブラウザ1件成功。欠落・型違い・矛盾の拒否、接続し直した後の新しい実出力を確認した。
- native GUI通常起動 r7: 実Kitty/X11 clipboardと実OpenSSHで、ローカルとBの検索、単語・ドラッグ選択、全角折返しの空き除去と実空白保持、レール、マウスモード、上限、再接続・run交代、退出と端末復元を確認した。
- ReturnFence: 私設Sodaの復帰描画write入口で旧キー・貼付け58byteを投入。描画後のFIONREADは2回、旧read 0byte・残量58byte、入口停止からdetachまで3.6ms。旧入力0件、新入力1件をBの実PTYログで確認し、A不変・同じB runも確認した。新ACKを止めたという意味ではなく、仕様上再利用できる既存ACKでの試験。
- 保存先指定 r1: 通常起動と同じ全経路が成功。許可拒否 r1: 番兵clipboardを保持。Signal r1: 外側・製品側termiosと9モードを復元し、サーバーPTY継続。

## 負対照と復元

全角padの抽出条件だけを除いた変異はビルド成功し、期待 `x` 131文字+`界` に対して実コピーが `x` 131文字+空白+`界` となり、意図した比較で失敗した。ソース・asset・製品バイナリを正例へ完全復元した後の試験は、別箇所のlocal wheel dragの操作同期で停止したため、この時点では負対照の組を受入済みにしなかった。このfixtureを補強し、保存した同じ変異バイナリで意図した不一致（終了1）、同じ保存正例で全経路成功（終了0）を確認した。最終fixture r8で負対照と復元正例の組が成立した。

入力復帰ではsuspendを維持した直後に旧モードをreadyへ戻す一条件だけを追加した。最終fixture r9で、同じB run・A不変、新入力1回、旧キー・旧貼付け各1回の実PTY受信を記録してから意図した失敗（終了1）を確認した。同じ保存正例は終了0、旧キー・旧貼付け各0回・新入力1回であった。FIONREADの観測は変異1回・正例2回。ソース・asset・正例バイナリの完全復元を確認済み。最初のr1は新入力の実到着前に失敗させていたため、補強したr9を正式な負対照とした。通常起動r1–r6のfixture失敗とブラウザr1–r2のlocator/操作失敗は成功数に加算していない。各修正はテスト側に限定し、製品・依存・asset・バイナリの一致をハッシュで確認して既存の未影響結果だけを保持した。

原記録は `.git/aidev-notification-fixtures/tui-scrollback-primary/` と `tui-scrollback-verification/` に保存した。非機密のコマンド・終了コード・観測・source hash・全tool応答を [coding-validation.json](evidence/coding-validation.json)、16本の生ログを [coding-validation.log](evidence/coding-validation.log) に収録した。画面は [全角行の選択](evidence/copy-wide-selection.png)、[単語選択](evidence/copy-word-selection.png)、[pad変異の失敗](evidence/negative-pad-screen.png)。秘密鍵・資格情報・state・バイナリは含めない。

## 観測の限界

Linux x86-64の私設Kitty/SSH/PTYが対象。全端末・他OS・VTE・OS clipboard helperの受入は主張しない。マウス設定の16byte writeを実PTYで途中停止させる対照は成立せず、部分設定の実観測成功とはしていない。設定前の復元台帳、取消・ゼロwrite、およびOSCの実部分writeの検証とは区別する。追加の独立synthetic ptrace 4条件は計測helperの確認で、製品の成功数に含めない。

### 全角pad変異の生出力（最終fixture r8）

```text
AssertionError: wide-wrap-clipboard: clipboard bytes mismatch: expected b'xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\xe7\x95\x8c', got b'xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx \xe7\x95\x8c'
```

同じfixtureの復元正例 `negative-pad-v5-fixture-r8-restored-positive` は終了0。変異版の実コピーだけが余分な空白を含む。ソース1536件・配布asset・保存正例のハッシュ一致を主担当が再確認してから次の変異へ進んだ。

### 入力復帰変異の生出力（最終fixture r9）

```text
AssertionError: return-fence input leaked into PTY
```

生の受信deltaと件数、B run/A不変はevidenceの `return_fence_observation`、syscall入口と投入・read・FIONREAD・detachは `return-trace.json` の収録値で照合できる。最終の保存先指定起動もr9で全経路終了0。許可拒否・Signalは、変更箇所より前に退出する実行済みprefixが最終driverとbyte一致すると確認し、重複実行せず既存成功を引き継いだ。

## 正式test工程の受け入れ基準との照合

| 基準 | 判定・根拠 |
| --- | --- |
| AC1 | pass。通常/SSHの履歴・画像・ページ/両端/ホイール/レール・実リサイズをGUIで確認。残存keyと最大上端、列クリップ、画像/本文/カーソルの一致はprojection/screen/graphicsの実行済みfixtureで補完。 |
| AC2 | pass。検索と選択を実GUI・clipboardで確認。全角折返し/実空白は実コピー、結合文字/TAB/ハード改行/前後検索/予算/途中行key失効は共通モデルと実kernel由来のfixtureで確認。全角pad変異が実コピー比較で失敗。 |
| AC3 | pass。キー検索・ドラッグ・ダブルクリックで実clipboardの完全bytesを確認。無選択・取消・上限・許可拒否は番兵保持。OSCのゼロ/部分/完了、取消と復元は制御PTYの実行済み対照。 |
| AC4 | pass。実マウスでBrowse/アプリ要求の所有を確認。本文/レール/見出し、down/up順序、古いepoch/座標/TTL/queueの不適格化はViewer/Interactive/Decoderのfixtureで確認。 |
| AC5 | pass。通常/代替・機器・物理WS・run交代のGUI、同Target/別realm/新世代のViewer fixture、復帰write入口停止と実PTYの旧入力0/新入力1、通常/Signalのmode/termios復元とPTY継続。新ACKを止めたとは主張しない。 |
| AC6 | test部分pass。固定TSアンカー照合・release locked・隔離SSH・両負対照と同じ保存正例・文書・3タスクlocal commit・cross0。コミット済み別worktreeの起動確認は下記に追記し、最終独立reviewも追加回帰記録のR1指摘を解消し、R2で残指摘0。 |
| AC-I1 | pass。通常入口とCtrl+B [、q、状態別Esc、Ctrl+B qを実GUIで操作し、端末を復元。 |
| AC-I2 | pass。検索/選択/取消/コピーの実表示と実clipboard。選択末尾のカーソルが反転を相殺することを考慮した表示確認と、完全bytesの照合を分けた。 |
| AC-I3 | pass。縮小した外側表示でも開閉・移動・選択が可能。復帰した同runの実PTYに新入力が届いた。 |
| AC-I4 | pass。A/Bの機器選択、run・WS交代で旧選択が失効。Ownerのrealm/scope/Target/buffer/fullframeの結合はViewer fixtureで確認。 |
| AC-I5 | pass。同read先着境界、通常キー/down/up順序、分割SGR先頭epoch、UTF-8/CSI/貼付け末尾の隔離を実Decoder/Interactive/Viewer fixtureで確認。実端末で事前9モード集合と復元後一致を確認。小さなmouse設定writeの実部分化は上記の未観測範囲として区別。 |

同じ検証の反復を合格数へ重複加算しない。最終候補の合計はunit/integration289 + 埋込みbrowser1 + native起動4条件 + 正式outside smoke1の295件で確定した。意図した負対照の失敗は通常製品のfailedへ加算せず、各復元正例成功と組で別記した。

## 起動確認（smoke）

コミット `9fe7d87c` の外部worktreeで、最終1536 sourceと6配布assetをfreezeと照合してから、同じ保存正例を起動した。追加Cargo/Node buildは行わず、終了後に一時configをcmp/ハッシュで完全復元した。

```text
smoke: 20261128-native-tui-scrollback-copy
$ cd /workspaces/sodashiitsu-rust-tui-scrollback-smoke-9fe7d87c && ./scripts/smoke --tui-scrollback-copy
scrollback evidence: /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-scrollback-verification/formal-outside-smoke-r1/gui/scrollback-1966463b267a33d6762e5b26
dbus-run-session: ignoring unknown child process 215
dbus-run-session: ignoring unknown child process 237
dbus-run-session: ignoring unknown child process 430
dbus-run-session: ignoring unknown child process 677
dbus-run-session: ignoring unknown child process 707
dbus-run-session: ignoring unknown child process 806
dbus-run-session: ignoring unknown child process 840
dbus-run-session: ignoring unknown child process 919
dbus-run-session: ignoring unknown child process 1009
dbus-run-session: ignoring unknown child process 2054
dbus-run-session: ignoring unknown child process 107
X connection to :92 broken (explicit kill or server shutdown).
dbus-run-session: ignoring unknown child process 2115
smoke: pass (exit 0)
```

[smoke原記録](evidence/formal-smoke.json)。正式test工程で新たな失敗は発生していない。coding中に修正したfixture失敗・変異の意図した失敗とは区別する。

## 最終レビューR1指摘への追加回帰対照

製品・fixtureの恒久変更はない。4修正だけを一つずつ戻し、既存release targetで該当する1テストだけを実行した。各条件の直後にsourceを保存正例へ戻し、`cmp`、1536 source・6配布asset・製品binaryのhash、同じ保存TUIテストbinaryの該当1件成功を確認してから次へ進んだ。

| 戻した条件 | 変異結果 | 復元した保存正例 |
| --- | --- | --- |
| レールの通常画面/履歴条件 | 終了101、レール有無の true/false 不一致で1件失敗 | 同じ1件成功、終了0 |
| つまみの四捨五入 | 終了101、長さ2/期待3で1件失敗 | 同じ1件成功、終了0 |
| 代替スクロールの本文hit条件 | 終了101、railが境界となるassertで1件失敗 | 同じ1件成功、終了0 |
| 範囲外cursorの遅延評価 | releaseでは終了0、1件成功。unchecked減算はwrap後にNoneとなるため、このrelease fixtureではdebugのpanicを検出できない | 同じ1件成功、終了0 |

最後の不検出は隠さず、規約の「落ちなければ理由を記録し別の確かめ方に替える」に従った。実 `screen.rs` の `let cursor = draw.cursor.and_then` の式をそのまま抽出した小さなdriverを、`rustc --edition=2024 -C opt-level=3 -C overflow-checks=on` で確認した。正常な遅延式は終了0、`.then_some` だけへ戻した式は減算overflowで終了101。これはchecked-overflowでの実コード式の対照であり、別設定の製品全量buildや製品受入数へは加算しない。新しいCargo target/debug build・製品テストフックを導入していない。

[全コマンド・patch・source hash・終了値・抽出式・probe](evidence/taskcheck-regression-negatives.json)、[全生ログ](evidence/taskcheck-regression-negatives.log)。保存正例の再実行は既存205件の一部なので合格数295へ重複加算しない。製品/fixtureの最終byteが同じため、browser・通常GUI・外部worktree起動の既存証跡を保持する。

### 追加回帰対照の生出力

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-tui --lib projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe -- --exact --nocapture
thread 'projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe' (30861) panicked at crates/tui/src/projection/tests.rs:1592:13:
assertion `left == right` failed
  left: true
 right: false
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... FAILED

failures:

failures:
    projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 204 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-tui --lib projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe -- --exact --nocapture
thread 'projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe' (32933) panicked at crates/tui/src/projection/tests.rs:1633:5:
assertion `left == right` failed
  left: 2
 right: 3
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... FAILED

failures:

failures:
    projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 204 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-tui --lib view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures -- --exact --nocapture
thread 'view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures' (33973) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:811:5:
assertion failed: viewer.is_boundary(&event(rail.column, rail.row))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures ... FAILED

failures:

failures:
    view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 204 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

```text
$ cursor-checked-mutant

thread 'main' (34067) panicked at /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-scrollback-primary/taskcheck-cursor-checked-mutant.rs:15:33:
attempt to subtract with overflow
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
```
