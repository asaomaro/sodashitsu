# テスト結果: 作業状態と連動するネイティブ立ち絵

## 検証範囲と実行方針

rootが実装担当STOP後に一次読解・fmt・製品/試験sourceのSHA/mode固定を行い、既存release targetで実行する。立ち絵の状態監視、GTK表示と操作、普通配布物の実WM/GTK/PTY経路を検証する。固定TSや稼働server/PTY/実資格情報は不変更。

## 調査段階の実現性確認

隔離user/mount/net/pid/DBus/X11で、private展開したOpenboxとxcompmgrが起動し、WM property、compositing、RGBAvisualを確認した。[probe](evidence/research-wm-probe.json)。これは製品検証ではなく、受入やテスト件数には数えない。

## T1の検証前読解

GET専用followは既存のframe/welcomeと限度を利用し、会話本文readerを起動しない。GTKへの型は操作票を含まない。既存のmutation用call本体は不変更。rootはdeadline・receiver消失・HTTP拒否・旧接続の遅延と応答上限の検証を同じT1に追加するよう依頼した。まだ実行しておらず、T1未受入。

## 未検証の穴

現在は実装/局所検証の途中。通常配布物と実WM/GTK/PTY、正式外部worktree smoke、cross/fresh finalは未実施。進捗段階を受入へ変更しない。

## T1 初回の局所検証

1821入力をSHA/mode固定して `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui` を実行し、56件成功、失敗0、44.501秒。入力は前後一致。[生ログ](evidence/t1-native-tests-v1.log)。独立点検R1で、正常GETとRPC errorの同じ表示状態を区別できないproducer型の欠落が1件見つかった。この時点のテスト成功をT1受入にしない。修正と回帰試験の対照をこれから実施する。

## T1 修正後の受入

`cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui` は57件成功、失敗0、29.405秒。正常Unknown/Changedと同じ世代・ラベルのRPC errorが異なるUpdateとなり、次の成功で元の確認に戻る。初回からの再実行や対照を件数に加算しない。source v2は1821入力、SHA `e1a5101b52e3ab60745edbc754c78974ffb61d182cd6e9f1f2ae5c8b611ed9e7` で前後一致。[生ログ](evidence/t1-native-tests-v2.log)。

固定正例libtestを保存してから、実v1のproduction prefixと同一v2のtest suffixだけを組み合わせ、同じcaseを通常release/lockedでbuildした。17.870秒で狙ったassert_neが失敗（compile成功、実行2.02秒）。新fieldの参照や旧実装を模したstubはテストに含まない。元のsource/モードへ復元して1821入力一致を確認し、保存済みの**同じ修正済みlibraryバイナリ**で53件全体を11.012秒で再成功。GTK側4件は先の57件実行で成功済み。この対照はlibtestであり、通常配布物のGTK対照とは区別する。[対照生ログ](evidence/t1-confirmed-get-old-control.log) / [同一正例の再成功](evidence/t1-confirmed-get-old-control-fixed-replay.log) / [照合](evidence/t1-confirmed-get-old-control-audit.json)。

失敗の原文:

```text
   Compiling sodashitsu-desktop-assistant v0.1.0 (/workspaces/sodashiitsu-rust/crates/desktop-assistant)
    Finished `release` profile [optimized] target(s) in 15.76s
     Running unittests src/lib.rs (target/release/build/sodashitsu-desktop-assistant/0d7e639b5c390b64/out/sodashitsu_desktop_assistant-0d7e639b5c390b64)

running 1 test

thread 'conversation::status::tests::successful_unknown_and_changed_are_distinct_from_rpc_errors' (1911791) panicked at crates/desktop-assistant/src/conversation/status.rs:582:13:
assertion `left != right` failed: successful GET and RPC error must be distinguishable
  left: Update { generation: 1, observation: Unknown }
 right: Update { generation: 1, observation: Unknown }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test conversation::status::tests::successful_unknown_and_changed_are_distinct_from_rpc_errors ... FAILED

failures:

failures:
    conversation::status::tests::successful_unknown_and_changed_are_distinct_from_rpc_errors

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 52 filtered out; finished in 2.02s

error: test failed, to rerun pass `-p sodashitsu-desktop-assistant --lib`
```

独立taskcheck R2は指摘0。fmt checkとdiff checkも成功。GET直列/周期、全wire状態とactor無し、8秒deadline、旧接続応答、receiver消失、401/403とRPC拒否での終了、8KiB超過、既存会話操作の分類と読取りも検証済み。T1を受け入れ、T2へ進む。GTK・通常配布物・正式外部smokeの未検証範囲は維持する。

## システムの動き抑制を検証する準備

system全体へ導入せずprivate展開したxsettingsd1.0.2-1build1で、隔離X11のXSETTINGS ownerを確認し、Gtk/EnableAnimationsの変更→Gtk.Settingsのfalse/true通知を実観測した。[probe](evidence/research-xsettings-probe.json) / [生ログ](evidence/research-xsettings-probe-v2.log)。初回probeはGdkのGI version未指定によりGtk3とGdk4が競合して初期化前に停止し、両方3.0を明示してから成功。製品の合否や件数には数えず、T3で同じOS設定変更を通常版GTKへ与える準備とする。

## T2 初回の局所検証

source author STOP後にrootがCLI、参照寿命、素材fitと画面領域を一次読解し、fmt後1822入力を固定。`cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui` は60件成功、失敗0、30.092秒。通常native-uiのdesktop buildは12.902秒で成功。[test生ログ](evidence/t2-native-tests-v1.log) / [通常build](evidence/t2-ordinary-build-v1.log)。入力は前後一致し、普通candidateを保存した。

独立点検R1で、位置だけのconfigure時にmonitor購読が更新されないmust1件を確認。修正中でありT2を未受入に保つ。XvfbのRandRに仮想monitor追加を要求する調査では、コマンドは成功してもGDKの認識は1monitorのままだった。実複数monitorの合格は主張しない。配置判断の局所回帰と実GTKの単一monitor/workarea変更を組み合わせて確認する。

T2 v2の局所61件は17.201秒で成功、1822入力前後一致。しかしR2で同じmonitor切替に伴う素材fitの不足が1件見つかり、T2未受入。配置の監視・fit・補正の各条件をまとめて修正し、対照と実GTKで確認する。

## T2 v3の回帰対照と普通GTKの実診断

v3は61件成功、19.268秒、通常native-ui build11.305秒。実handlerが使用する配置判断で、購読更新のsize-only gateと素材fitのsize-only gateをそれぞれ復帰し、同じcaseの異なるassertが失敗した。いずれもcompile成功後のexit101で、実APIを欠いたstubではない。各source復元/1822入力一致を確かめ、保存した同じ修正済みGTK libtest（8件）で再成功。[watch対照](evidence/t2-control-monitor-watch-v3.log) / [fit対照](evidence/t2-control-monitor-fit-v3.log)。再実行分をunique61件へ加えない。

rootは同じ通常v3三成果物を固定し、隔離Openbox/xcompmgr/X11で表示と移動の初回診断を行った。実Gtk開始と移動ボタンの活性化は成功したが、Movecontrolsが表示されず9.442秒でassert失敗。別の位置診断は1.250秒で、実workareaに対する初期位置のassertが失敗した。source入力は前後一致。これらは初回診断であり、修正後に固定正例→同じ旧通常版の負対照→同じ修正済み通常版の再成功まで行う。T2を未受入に保つ。

失敗の生出力（移動の操作部）:

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/.git" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[30]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/.git" label="kernel")
dbus-daemon[30]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=22 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 46
START (509, 131, 262, 762)
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/probe-geometry.py", line 49, in <module>
    try:gui.until(showing)
        ^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/desktop_accessibility.py", line 10, in until
    assert time.monotonic() < end, "GTK accessibility deadline"
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: GTK accessibility deadline

The above exception was the direct cause of the following exception:

Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/probe-geometry.py", line 50, in <module>
    except AssertionError as error:raise AssertionError('MOVE_CONTROLS_VISIBLE') from error
                                   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: MOVE_CONTROLS_VISIBLE
```

失敗の生出力（初期位置）:

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/.git" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[30]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/.git" label="kernel")
dbus-daemon[30]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=22 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 46
START (509, 131, 262, 762)
WORKAREA (0, 0, 1280, 1024) EXPECTED (1002, 246)
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/probe-initial-position.py", line 48, in <module>
    assert start[:2]==expected,f'INITIAL_PORTRAIT_POSITION: {start[:2]} != {expected}'
           ^^^^^^^^^^^^^^^^^^^
AssertionError: INITIAL_PORTRAIT_POSITION: (509, 131) != (1002, 246)
```

## T2 v4実GTKと初期配置の原因究明

通常build11.367秒。移動controls表示と取消は同じharnessで1.810秒の成功。初期位置は同じharnessで1.345秒の失敗が継続したため、試行の履歴を渡さない新しいSol medium contextに原因究明だけを依頼した。sourceは1822入力前後一致。GUIの取消はこの時点の中央位置からの成功であり、正しい右下の配置を満たすとは扱わない。

失敗の生出力:

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/.git" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[31]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/.git" label="kernel")
dbus-daemon[31]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=23 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 47
START (509, 131, 262, 762)
WORKAREA (0, 0, 1280, 1024) EXPECTED (1002, 246)
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/probe-initial-position.py", line 48, in <module>
    assert start[:2]==expected,f'INITIAL_PORTRAIT_POSITION: {start[:2]} != {expected}'
           ^^^^^^^^^^^^^^^^^^^
AssertionError: INITIAL_PORTRAIT_POSITION: (509, 131) != (1002, 246)
```

## T2 v5: 初期配置の実成功と取消位置の失敗

新しいTerra実装contextで、map-event・実allocation・目標位置のconfigure確認を分離し、初回move前の旧座標からgeneric clampを出さないよう修正。通常build11.963秒、初期右下の実診断は1.358秒で成功（1002,246,262,762）。初期位置harnessは、任意の座標が200ms安定しただけで判定する方式から、同じ期待する右下座標への反映を8秒以内で待つ方式へ変更した。最終合否の位置条件は不変で、負対照にも同じharnessを使う。probeの末尾captionが移動まで確認したように見えたため、初期位置のみのcaptionへ修正し、再実行時に使う。

正しい右下から移動modeを開始するとWindow高さが762→847になりyが246→161へ補正される。取消で高さは762へ戻ったがyが161に残り、9.793秒で元位置へのassertが失敗した。以前の中央位置での取消成功をこの条件へ代用しない。1822source入力は前後一致。

失敗の生出力:

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/.git" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[30]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/.git" label="kernel")
dbus-daemon[30]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=22 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 46
START (1002, 246, 262, 762)
MOVING (1002, 161, 262, 847)
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/probe-geometry-confirmed.py", line 59, in <module>
    try:gui.until(at_start)
        ^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/desktop_accessibility.py", line 10, in until
    assert time.monotonic() < end, "GTK accessibility deadline"
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: GTK accessibility deadline

The above exception was the direct cause of the following exception:

Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/probe-geometry-confirmed.py", line 60, in <module>
    except AssertionError as error:raise AssertionError(f'MOVE_CANCEL_POSITION: {start} -> {geometry()}') from error
                                   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: MOVE_CANCEL_POSITION: (1002, 246, 262, 762) -> (1002, 161, 262, 762)
```

## T2 v6の受入（普通GTKの配置と取消）

通常build12.516秒、最終Rust61件は17.873秒で成功。実Openbox/GTKでは初期右下(1002,246,262,762)、移動modeで(1002,161,262,847)、取消後に元の(1002,246,262,762)へ戻った。操作部の表示と取消は1.732秒、初期位置は1.321秒で成功。[geometry生ログ](evidence/t2-ordinary-geometry-confirmed-v6.log) / [初期位置](evidence/t2-ordinary-initial-confirmed-v6.log)。同じ実サイズなら待機せず、異なる場合は新configureの実サイズで希望位置を評価する。

続けて**同じ固定通常v6三成果物**の正例、保存済み旧通常版の失敗、同じv6正例の再実行を三組行った。旧v3ではMOVE_CONTROLS_VISIBLE、旧v4ではINITIAL_PORTRAIT_POSITION、旧v5ではMOVE_CANCEL_POSITIONがそれぞれ狙ったassertionで失敗。全組で修正版の前後成功、1822source入力と普通三成果物のSHA/mode、harnessのSHA、旧/修正済みsource archiveのSHAを照合した。source差は実GTKの1fileだけで、試験は正負に同じものを用いた。コンパイルや準備の失敗を負対照にしていない。

- [操作部の旧普通版失敗](evidence/t2-ordinary-controls-control-t2-gtk-v6-old-negative.log) / [同じ正例の再成功](evidence/t2-ordinary-controls-control-t2-gtk-v6-same-fixed-replay.log) / [照合](evidence/t2-ordinary-controls-control-t2-gtk-v6-audit.json)
- [初期位置の旧普通版失敗](evidence/t2-ordinary-initial-control-t2-gtk-v6-old-negative.log) / [同じ正例の再成功](evidence/t2-ordinary-initial-control-t2-gtk-v6-same-fixed-replay.log) / [照合](evidence/t2-ordinary-initial-control-t2-gtk-v6-audit.json)
- [取消位置の旧普通版失敗](evidence/t2-ordinary-cancel-control-t2-gtk-v6-old-negative.log) / [同じ正例の再成功](evidence/t2-ordinary-cancel-control-t2-gtk-v6-same-fixed-replay.log) / [照合](evidence/t2-ordinary-cancel-control-t2-gtk-v6-audit.json)

source v6は1822入力、SHA `91d3dec1f07d91c83e348017b189797c704b89c94348d344254511c688793e8c`。server/CLIは旧普通候補から再利用し、desktop以外の製品入力は不変。既知の差はserverのcfg(test)配下と試験scriptだけで、両実行体のSHA/modeも一致した。monitor判断のpure関数は対照を通したv3と不変。[再利用監査](evidence/t2-server-cli-reuse-audit.json)。fmt/diff検査も成功。T2を受入。T2のR2後修正は上限に従いcross/fresh finalへ渡し、独立R3は作らない。T3では認証済みの実server/PTY状態、動き/抑制/小workarea/focus/child所有と切断を同じ通常候補で結合検証する。正式worktree smokeと最終reviewも未実施。

普通版負対照の生出力（controls）:

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/.git" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[28]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/.git" label="kernel")
dbus-daemon[28]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=20 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 44
START (509, 131, 262, 762)
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/probe-geometry-confirmed.py", line 49, in <module>
    try:gui.until(showing)
        ^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/desktop_accessibility.py", line 10, in until
    assert time.monotonic() < end, "GTK accessibility deadline"
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: GTK accessibility deadline

The above exception was the direct cause of the following exception:

Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/probe-geometry-confirmed.py", line 50, in <module>
    except AssertionError as error:raise AssertionError('MOVE_CONTROLS_VISIBLE') from error
                                   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: MOVE_CONTROLS_VISIBLE
A connection to the bus can't be made
```

普通版負対照の生出力（initial）:

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/.git" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[29]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/.git" label="kernel")
dbus-daemon[29]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=21 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 45
START (509, 131, 262, 762)
WORKAREA (0, 0, 1280, 1024) EXPECTED (1002, 246)
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/probe-initial-position-confirmed.py", line 52, in <module>
    try:gui.until(at_expected_position)
        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/desktop_accessibility.py", line 10, in until
    assert time.monotonic() < end, "GTK accessibility deadline"
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: GTK accessibility deadline

The above exception was the direct cause of the following exception:

Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/probe-initial-position-confirmed.py", line 53, in <module>
    except AssertionError as error:raise AssertionError(f'INITIAL_PORTRAIT_POSITION: {geometry()}') from error
                                   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: INITIAL_PORTRAIT_POSITION: (509, 131, 262, 762)
A connection to the bus can't be made
```

普通版負対照の生出力（cancel）:

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/.git" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[31]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/.git" label="kernel")
dbus-daemon[31]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=23 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 47
START (1002, 246, 262, 762)
MOVING (1002, 161, 262, 847)
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/probe-geometry-confirmed.py", line 59, in <module>
    try:gui.until(at_start)
        ^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/desktop_accessibility.py", line 10, in until
    assert time.monotonic() < end, "GTK accessibility deadline"
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: GTK accessibility deadline

The above exception was the direct cause of the following exception:

Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/probe-geometry-confirmed.py", line 60, in <module>
    except AssertionError as error:raise AssertionError(f'MOVE_CANCEL_POSITION: {start} -> {geometry()}') from error
                                   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: MOVE_CANCEL_POSITION: (1002, 246, 262, 762) -> (1002, 161, 262, 762)
```
