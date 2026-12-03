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

## T3 checkpoint v1 — 観測ハーネスの型呼出しを修正

通常v6配布候補で実行し、製品状態の判定前にAT-SPIのPython呼出しで失敗した。Accessible.get_textとの名前衝突なので、既存会話テストと同じAtspi.Text.get_text(interface,0,-1)へ観測側を修正する。製品不具合や回帰負対照には数えない。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[32]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[32]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=42 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 61
/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py:45: DeprecationWarning: Atspi.Accessible.get_text is deprecated
  return node.get_text_iface().get_text(0, -1) if node else ''
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 257, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 112, in main
    state(screen, child, '担当がいません')
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 51, in state
    fixture.until(lambda: label(screen, child.pid).startswith(prefix))
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_ssh.py", line 33, in until
    while not predicate():
              ^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 51, in <lambda>
    fixture.until(lambda: label(screen, child.pid).startswith(prefix))
                          ^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 45, in label
    return node.get_text_iface().get_text(0, -1) if node else ''
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
TypeError: Atspi.Accessible.get_text() takes exactly 1 argument (3 given)
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 269, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t2-gtk-v6-normal/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t2-gtk-v6-normal/sodactl', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t2-gtk-v6-normal/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.

```

## T3 checkpoint v2 — hiddenの観測を調査

実担当のReady、動き、手動/システム抑制まで到達。XUnmapWindow後AT-SPI SHOWING待機で失敗。GTKの論理widget状態とX11可視状態を切り分け、実windowのmap stateを追加観測する。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[33]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[33]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=42 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 61
portrait state: 担当がいません
portrait state: 入力できます（担当 eff6101d）
dbus-run-session: ignoring unknown child process 64
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 257, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 188, in main
    gui.until(lambda: not screen.tree(child.pid).get(WINDOW) or not screen.tree(child.pid)[WINDOW].get_state_set().contains(screen.atspi.StateType.SHOWING))
  File "/workspaces/sodashiitsu-rust/scripts/desktop_accessibility.py", line 10, in until
    assert time.monotonic() < end, "GTK accessibility deadline"
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: GTK accessibility deadline
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 269, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t2-gtk-v6-normal/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t2-gtk-v6-normal/sodactl', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t2-gtk-v6-normal/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.

```

## T3 checkpoint v3 — WMの通常最小化へ観測を揃える

X11実map stateでは非表示を確認したが、直接XUnmapWindowはWMからのwithdraw相当となり再map時に再配置された。通常の最小化はXIconifyWindowでWMに要求し、WM管理を保持して検証する。製品の表示状態をテストの論理widget状態で代用しない。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[33]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[33]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=43 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 62
portrait state: 担当がいません
portrait state: 入力できます（担当 af39493c）
dbus-run-session: ignoring unknown child process 65
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 257, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 192, in main
    gui.until(lambda: geometry()[:2] == before_hide[:2])
  File "/workspaces/sodashiitsu-rust/scripts/desktop_accessibility.py", line 10, in until
    assert time.monotonic() < end, "GTK accessibility deadline"
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: GTK accessibility deadline
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 269, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t2-gtk-v6-normal/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t2-gtk-v6-normal/sodactl', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t2-gtk-v6-normal/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.

```

## T3 checkpoint v4 — フォーカスの実操作を調査

WM管理を保つ最小化/復元と位置復元まで到達。復元時focus比較で失敗。現在の前提はXSetInputFocus直後でWMのactive-windowと一致する保証がないため、別窓を物理クリックで選択し、前提の実focusとWMactiveを観測する。期待値は別窓のfocus維持のまま。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[32]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[32]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=42 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 61
portrait state: 担当がいません
portrait state: 入力できます（担当 d8949a4e）
dbus-run-session: ignoring unknown child process 64
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 257, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 193, in main
    assert x.focus() == focused, 'background map stole focus'
           ^^^^^^^^^^^^^^^^^^^^
AssertionError: background map stole focus
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 269, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t2-gtk-v6-normal/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t2-gtk-v6-normal/sodactl', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t2-gtk-v6-normal/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.

```

## T3 checkpoint v5 — WM復元時の実focus不具合

別会話窓の物理クリックとWM active-windowを確認しても、portraitをWM最小化から戻したときfocusが会話からportraitに移った。通常v6配布候補の製品不具合として修正する。GTK初回focus_on_mapヒントと入力後user-timeの関係はrootがGTK3.24.41一次ソースを直接確認した。旧通常v6を保存し、同一ハーネスで修正版→旧版失敗→同一修正版を確認する。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[33]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[33]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=42 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 61
portrait state: 担当がいません
portrait state: 入力できます（担当 9a68daf0）
focus before hide 0xe00004 _NET_ACTIVE_WINDOW(WINDOW): window id # 0xe00003
dbus-run-session: ignoring unknown child process 64
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 258, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 194, in main
    assert x.focus() == focused, f'background map stole focus: {hex(focused)} -> {hex(x.focus())}; portrait={hex(win)}'
           ^^^^^^^^^^^^^^^^^^^^
AssertionError: background map stole focus: 0xe00004 -> 0xc00004; portrait=0xc00003
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 270, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t2-gtk-v6-normal/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t2-gtk-v6-normal/sodactl', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t2-gtk-v6-normal/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.

```

## T3 GTK v7 — focus判定の原因究明へ

native map/unmap通知へ結線した候補でも、WM復元時focus比較は失敗した。最終観測は会話WM activeを確認済みである。実window eventとWMの復元活性化のどちらが原因かを別contextで診断する。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[32]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[32]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=41 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 60
portrait state: 担当がいません
portrait state: 入力できます（担当 61e4ece4）
focus before hide 0xe00004 _NET_ACTIVE_WINDOW(WINDOW): window id # 0xe00003
dbus-run-session: ignoring unknown child process 63
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 258, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 194, in main
    assert x.focus() == focused, f'background map stole focus: {hex(focused)} -> {hex(x.focus())}; portrait={hex(win)}'
           ^^^^^^^^^^^^^^^^^^^^
AssertionError: background map stole focus: 0xe00004 -> 0xc00004; portrait=0xc00003
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 270, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v7-normal/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v7-normal/sodactl', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v7-normal/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.

```

## T3 GTK v9 — 初回背景focus成功、WMキー設定を固定

別PID GTKのentry・WMactive・inputfocus祖先をそろえ、初回背景起動の非活性を確認した。手動/システムmotionも通過。Alt+F9最小化は未実行となり、private配布のrc.xmlに該当keybindが存在しないことをrootが確認した。fixture専用Openbox rcへIconifyとNextWindowキーを明示し、同じ合否を実行する。製品や期待値を変える修正ではない。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[32]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[32]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=40 comm="/usr/bin/python3 -c ?import gi?gi.require_version(" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 56
initial background focus held: 0xc00003 portrait: 0x1000003
portrait state: 入力できます（担当 bbd6b1ad）
dbus-run-session: ignoring unknown child process 80
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 311, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 235, in main
    gui.until(lambda: 'Map State: IsUnMapped' in x.map_state(win))
  File "/workspaces/sodashiitsu-rust/scripts/desktop_accessibility.py", line 10, in until
    assert time.monotonic() < end, "GTK accessibility deadline"
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: GTK accessibility deadline
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 323, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/sodactl', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.

```

## T3 WM v10 — 複数窓の選択を明示

固定WMキーで最小化まで成功した。Alt+Tab一回では他の会話/sentinel窓が選ばれ、portrait復元待機が失敗。テストWM設定をlinear非対話cycleとし、利用者操作と同じ実キーで対象がactiveになるまで有界に選択する。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[35]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[35]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=43 comm="/usr/bin/python3 -c ?import gi?gi.require_version(" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 59
initial background focus held: 0xc00003 portrait: 0x1000003
portrait state: 入力できます（担当 93f4cb77）
dbus-run-session: ignoring unknown child process 83
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 313, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 240, in main
    gui.until(lambda: 'Map State: IsViewable' in x.map_state(win) and x.active() == win)
  File "/workspaces/sodashiitsu-rust/scripts/desktop_accessibility.py", line 10, in until
    assert time.monotonic() < end, "GTK accessibility deadline"
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: GTK accessibility deadline
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 325, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/sodactl', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.

```

## T3 WM v11 checkpoint成功（未完了）

通常v9 desktop+固定通常server/CLI、実GTK/Openbox/xcompmgr、実専用/通常PTYでexit0、16.835秒。初回別窓背景focus保持、Ready/working/approvalのラベル、画素の時間変化、手動/XSETTINGS抑制と復帰、実WMキー最小化と明示復元、キー移動確定/取消・実ドラッグ、状態更新中のsentinel focus保持、GET-only監視、portrait終了後の独立会話/通常PTY存続を確認した。rootはGTK inputfocusの子XIDを実XQueryTree祖先で照合し、WMキーを固定のIconify/linear NextWindowとして実行した。2device・通信/認証/再起動・子異常系・透明fallback・小workarea・hidden描画停止の残件があり、T3は未チェックのまま。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[32]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[32]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=40 comm="/usr/bin/python3 -c ?import gi?gi.require_version(" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 56
initial background focus held: 0xc00003 portrait: 0xe00003
portrait state: 入力できます（担当 77c24ee4）
dbus-run-session: ignoring unknown child process 78
ok live portrait states, scoped GET-only monitoring, move cancellation and independent PTY

```

## T3 transport v12 — 子接続の帰属を実socket PIDへ

2device分離、担当停止/再起動まで到達。共有tapの子会話が開く各connectionすべてにchangeがあるという仮定で監査が失敗。本文readerなど別connectionもあるため、methodから帰属を推定せず、隔離PID/net namespaceの実client socket inodeと/proc/PID/fdで要求元PIDを記録する。portrait全connectionとchild全connectionをそのPIDで分けて監査する。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[33]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[33]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=42 comm="/usr/bin/python3 -c ?import gi?gi.require_version(" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 58
initial background focus held: 0xc00003 portrait: 0xe00003
portrait state: 担当がいません
GET-only portrait physical connections: 1
portrait state: 入力できます（担当 b4d31d8e）
GET-only portrait physical connections: 1
portrait state: 停止済み
dbus-run-session: ignoring unknown child process 91
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 437, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 367, in main
    assert other_addresses and all(any(c.get('method') == 'desktop_conversation_change'
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 449, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/sodactl', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.

```

## T3 transport v13 checkpoint成功（残件あり）

通常v9 desktop+同じ固定通常server/CLIでexit0、44.984秒。従来の実GTK/PTY操作に加え、2インストールUUIDの分離、B未作成のままA開始、会話での停止/新run/pane/担当ID表示、旧GET応答保留→8秒受信期限→別物理connection復帰後busy維持、旧応答解放で旧Ready表示が復活しないこと、実server再起動後停止保持、実logout後の認証必要表示とOpen無効を確認した。背景通信更新中のsentinel WMactive/inputfocus祖先/AT-SPI focusedを継続観測。共有relayのportraitとchildは実socket inode/所有PIDで区別し、portrait専用relayの全3接続もGET-only/device一致。旧応答が閉じた旧socketへ実配信できたとは主張しない。T3は子異常・fallback・小workarea等の残件があるため未チェック。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[33]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[33]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=42 comm="/usr/bin/python3 -c ?import gi?gi.require_version(" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 58
initial background focus held: 0xc00003 portrait: 0xe00003
portrait state: 担当がいません
GET-only portrait physical connections: 1
portrait state: 入力できます（担当 2340ee3c）
GET-only portrait physical connections: 1
portrait state: 停止済み
dbus-run-session: ignoring unknown child process 91
portrait/child socket PIDs: [67, 91]
portrait state: 入力できます（担当 b58d3968）
GET-only portrait physical connections: 2
GET-only portrait physical connections: 3
ok two devices, actor restart, stale reply, reconnect, server restart and auth

```

## T3 GUI v14 — 観測側GDKイベント配送を修正

Rust関連61件は0失敗、17.802秒。GUIは手動/システムmotion・WM復元/透明cornerまで通過し、実compositor停止後の観測側Gdk.Screenキャッシュ更新待機で失敗した。製品GTKには独立MainLoopがあるがPython観測側にはなく、GDKイベントを配送してからpropertyを判定する必要がある。観測側のみMainContextをpumpし、製品や期待値は変えない。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[32]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[32]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=40 comm="/usr/bin/python3 -c ?import gi?gi.require_version(" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 56
initial background focus held: 0xc00003 portrait: 0x1000003
portrait state: 担当がいません
GET-only portrait physical connections: 1
portrait state: 入力できます（担当 7075fa46）
GET-only portrait physical connections: 1
dbus-run-session: ignoring unknown child process 89
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 612, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 333, in main
    gui.until(lambda: not gs.is_composited())
  File "/workspaces/sodashiitsu-rust/scripts/desktop_accessibility.py", line 10, in until
    assert time.monotonic() < end, "GTK accessibility deadline"
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: GTK accessibility deadline
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 624, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/sodactl', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.

```

## T3 GUI v15 — workarea fixtureを調査

観測側GDK event配送後、実compositor停止で不透明背景、再開で透過復帰まで成功。小workarea用dockをmapした後のworkarea変化待機で失敗した。EWMH実propertyとWM反映/GDK観測を追加してfixtureの刺激を確認する。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[33]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[33]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=41 comm="/usr/bin/python3 -c ?import gi?gi.require_version(" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 57
initial background focus held: 0xc00003 portrait: 0xe00003
portrait state: 担当がいません
GET-only portrait physical connections: 1
portrait state: 入力できます（担当 56a882d5）
GET-only portrait physical connections: 1
dbus-run-session: ignoring unknown child process 90
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 624, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 387, in main
    desktop_until(lambda: monitor.get_workarea().y >= 550)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 67, in desktop_until
    gui.until(refreshed)
  File "/workspaces/sodashiitsu-rust/scripts/desktop_accessibility.py", line 10, in until
    assert time.monotonic() < end, "GTK accessibility deadline"
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: GTK accessibility deadline
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 636, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/sodactl', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.

```

## T3 GUI v16 — 実WMが制限するstrut量を考慮

EWMH requestは550、WMの実_NET_WORKAREAとGDK workareaはいずれもy512/height512だった。GDK観測ではなくWMが受理した量が要求と異なる。fixtureの予約量を400にし、実WM/GDKの領域変更と窓fitを確認する。期待する窓fit条件は変えない。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[33]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[33]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=42 comm="/usr/bin/python3 -c ?import gi?gi.require_version(" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 58
initial background focus held: 0xc00003 portrait: 0xe00003
portrait state: 担当がいません
GET-only portrait physical connections: 1
portrait state: 入力できます（担当 6bc8c691）
GET-only portrait physical connections: 1
_NET_WM_WINDOW_TYPE(ATOM) = _NET_WM_WINDOW_TYPE_DOCK
_NET_WM_STRUT_PARTIAL(CARDINAL) = 0, 0, 550, 0, 0, 0, 0, 0, 0, 1279, 0, 0

_NET_WORKAREA(CARDINAL) = 0, 512, 1280, 512, 0, 0, 1280, 1024, 0, 0, 1280, 1024, 0, 0, 1280, 1024
_NET_CURRENT_DESKTOP(CARDINAL) = 0


xwininfo: Window id: 0x800001 (has no name)

  Absolute upper-left X:  0
  Absolute upper-left Y:  0
  Relative upper-left X:  0
  Relative upper-left Y:  0
  Width: 1280
  Height: 550
  Depth: 24
  Visual: 0x21
  Visual Class: TrueColor
  Border width: 0
  Class: InputOutput
  Colormap: 0x20 (installed)
  Bit Gravity State: ForgetGravity
  Window Gravity State: NorthWestGravity
  Backing Store State: NotUseful
  Save Under State: no
  Map State: IsViewable
  Override Redirect State: no
  Corners:  +0+0  -0+0  -0-474  +0-474
  -geometry 1280x550+0+0


GDK workarea: 0 512 1280 512
dbus-run-session: ignoring unknown child process 91
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 632, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 388, in main
    desktop_until(lambda: monitor.get_workarea().y >= 550)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 67, in desktop_until
    gui.until(refreshed)
  File "/workspaces/sodashiitsu-rust/scripts/desktop_accessibility.py", line 10, in until
    assert time.monotonic() < end, "GTK accessibility deadline"
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: GTK accessibility deadline
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 644, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/sodactl', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.

```

## T3 GUI v17 — 実workarea変更後の製品fitを調査

予約量400がWM/GDKへ反映された後、portraitのfits_workarea assertionが失敗した。sourceのworkarea notify購読だけで対応できるか、実座標・寸法と一次GDKソースを確認する。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[35]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[35]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=44 comm="/usr/bin/python3 -c ?import gi?gi.require_version(" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 60
initial background focus held: 0xc00003 portrait: 0xe00003
portrait state: 担当がいません
GET-only portrait physical connections: 1
portrait state: 入力できます（担当 c280328b）
GET-only portrait physical connections: 1
dbus-run-session: ignoring unknown child process 94
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 635, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 400, in main
    desktop_until(fits_workarea)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 67, in desktop_until
    gui.until(refreshed)
  File "/workspaces/sodashiitsu-rust/scripts/desktop_accessibility.py", line 10, in until
    assert time.monotonic() < end, "GTK accessibility deadline"
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: GTK accessibility deadline
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 647, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/sodactl', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.

```

## T3 GUI v18 — workarea購読だけではfitしない製品不具合

通常v9旧候補で同条件を再現。実WM/GDKが(0,400,1280,624)に変わっても窓は(932,121,262,762)のままであった。root一次GDK3.24.41のPropertyNotify処理とmonitor workarea getterを確認。monitor notifyはRandR構成更新で発行される一方、root _NET_WORKAREAを読み直すgetterだけでは自発的なwindow configureを起こさない。ネットワーク/担当状態と独立して作業領域を低頻度に確認し、変更時だけ再fitする必要がある。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[32]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[32]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=40 comm="/usr/bin/python3 -c ?import gi?gi.require_version(" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 56
initial background focus held: 0xc00003 portrait: 0xe00003
portrait state: 担当がいません
GET-only portrait physical connections: 1
portrait state: 入力できます（担当 55b20777）
GET-only portrait physical connections: 1
dbus-run-session: ignoring unknown child process 87
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 401, in main
    desktop_until(fits_workarea)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 67, in desktop_until
    gui.until(refreshed)
  File "/workspaces/sodashiitsu-rust/scripts/desktop_accessibility.py", line 10, in until
    assert time.monotonic() < end, "GTK accessibility deadline"
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: GTK accessibility deadline

The above exception was the direct cause of the following exception:

Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 639, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 404, in main
    raise AssertionError(f'SMALL_WORKAREA_FIT: window={geometry()} workarea={(a.x, a.y, a.width, a.height)}') from error
AssertionError: SMALL_WORKAREA_FIT: window=(932, 121, 262, 762) workarea=(0, 400, 1280, 624)
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 651, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/sodactl', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.

```

## T3 workarea v19 — 修正正例成功、対照の非対象失敗を除外

修正通常候補は50.760秒exit0で全追加GUI/PTY経路が通過、関連Rust61件17.333秒0失敗。保存旧普通v9による対照はworkarea操作より前の復元直後の単発ラベルassertで失敗したため、目的の負対照として無効。復元状態は既存の有界なstate待機で同じReadyを確認し、正例→旧版SMALL_WORKAREA_FIT失敗→同一正例を改めて実施する。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[33]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[33]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=42 comm="/usr/bin/python3 -c ?import gi?gi.require_version(" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 58
initial background focus held: 0xc00003 portrait: 0x1000003
portrait state: 担当がいません
GET-only portrait physical connections: 1
portrait state: 入力できます（担当 19577762）
GET-only portrait physical connections: 1
dbus-run-session: ignoring unknown child process 90
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 639, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 334, in main
    assert label(screen, child.pid).startswith('入力できます')
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 651, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/sodactl', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.

```

## T3 workarea回帰対照 v20 — 有効な3段確認完了

同一ハーネスとmode、通常配布候補を固定し、修正普通v19正例48.408秒exit0 → 保存旧普通v9負対照17.679秒exit1でSMALL_WORKAREA_FIT → 同じ保存済み修正普通v19を53.775秒exit0でreplayした。製品source差はlive_portrait_window.rsのworkarea確認追加のみ、別途testscript差を分けて全入力と実行体のSHA/modeを前後確認した。静的4素材と不正CLIも1.740秒exit0。[対照監査](evidence/t3-workarea-v20-control-audit.json)。制御したハーネスはevidenceへ原寸保存。

```text
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[36]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust/scri" label="kernel")
dbus-daemon[36]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=44 comm="/usr/bin/python3 -c ?import gi?gi.require_version(" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 60
initial background focus held: 0xc00003 portrait: 0xe00003
portrait state: 担当がいません
GET-only portrait physical connections: 1
portrait state: 入力できます（担当 9d796e16）
GET-only portrait physical connections: 1
portrait state: 入力できます（担当 9d796e16）
portrait state: 入力できます（担当 9d796e16）
portrait state: 入力できます（担当 9d796e16）
dbus-run-session: ignoring unknown child process 93
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 404, in main
    desktop_until(fits_workarea)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 70, in desktop_until
    gui.until(refreshed)
  File "/workspaces/sodashiitsu-rust/scripts/desktop_accessibility.py", line 10, in until
    assert time.monotonic() < end, "GTK accessibility deadline"
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: GTK accessibility deadline

The above exception was the direct cause of the following exception:

Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 642, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 407, in main
    raise AssertionError(f'SMALL_WORKAREA_FIT: window={geometry()} workarea={(a.x, a.y, a.width, a.height)}') from error
AssertionError: SMALL_WORKAREA_FIT: window=(932, 121, 262, 762) workarea=(0, 400, 1280, 624)
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py", line 654, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_live_portrait.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/sodactl', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/live-portrait/candidate-t3-gtk-v9-normal/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.

```

## T3 ローカル結合検証完了 — 通常配布候補v19 / ハーネスv21

キーボードだけでWM選択→Tab/Spaceで移動→Left10px/Escape取消→Shift+Left1px/Enter確定→動き抑制/会話起動→Escape終了を補強した。通常候補は保存済みv19を使い、全経路52.629秒exit0。v20のworkarea回帰対照は同一3段ハーネスを保存し、v21の追加がその対象caseより後だけで、前提とassertionのprefixが不変であることを監査した。Rust/ビルド入力の製品差はなく、関連61件の17.333秒exit0と静的4素材1.740秒exit0を再計上しない。

| 基準 | ローカル検証と観測 |
|---|---|
| AC1 | 実ログイン、別config/UUIDの2インストールと通常PTY。Aだけを開始、Ready/working・approvalのUnavailable、確認停止、新run/pane/担当短ID、B未作成を実GTKラベルで確認。全wire状態・欠落actor・正常Unknown/ChangedとRPC errorの区別はT1 Rustも併用。 |
| AC2 | 同梱静的4素材の実画素。liveの時間差画素、手動と実XSETTINGSによる静止/復帰、WM最小化と明示復元、透明corner、実compositor停止の不透明背景と再開の透過復帰。native map/unmapによるtick所有とRustのanimation許可条件を照合。 |
| AC3 | portrait専用relayの全3物理接続でGET-only/device一致。共有relayは実client socket inode→PIDでchildを分離。保留応答の期限切れ、新接続のfresh busy、旧応答解放後の非復活、実logout後の認証表示/Open無効。 |
| AC4 | 実Openboxの初回右下、物理ドラッグ、Enter/Escape確定/取消、10px/1pxキー移動、実strutによる小workareaへのfit/再clampと戻し。通常子1個の連打防止、正常/異常終了のslot解放とretry、普通copy unlinkによる実spawn失敗2回。 |
| AC5 | parent.waitで実終了、終了後GET途絶、独立会話と通常PTYの継続、同device再表示、保留接続破棄、実server再起動後Stopped保持。正常子回収とparent終了後の独立会話を区別。 |
| AC-I1 | 実GTKから会話を開き開始・停止、閉じる・Escapeでportraitだけ終了。GET監査とPTY無入力、独立会話/担当存続。 |
| AC-I2 | 実移動・取消・抑制を状態監視と独立に操作。小workareaで反復移動、WM再表示と状態更新を確認。 |
| AC-I3 | WMキー選択後Tab/Shift+Tab/Spaceと矢印/Shift/Enter/Escapeだけで移動から会話起動・抑制・終了まで完結。 |
| AC-I4 | 別PID GTK sentinelのWMactive・X inputfocus祖先・AT-SPI control focusを揃え、初回起動・実状態変更・切断/再接続中の維持をpoll。WM復元は利用者の明示選択として別判定。 |
| AC-I5 | キーとscroll後の専用PTY入力0、通常PTYのsentinel入出力継続、portrait終了後も操作できることを確認。 |

### 観測の範囲と未検証の穴

Linux X11・Openbox・xcompmgr・GTK3の隔離環境と、通常配布候補・native ELFのCodex fixtureでの受入。実外部モデル、他OS、追加Linux/WSL、声/口パク、plugin素材や設定永続化、複数の実GDKモニターは範囲外。負の座標・過大寸法はRustのclamp試験であり実複数モニターを実演したとは扱わない。

hidden中のroot画素の静止は内部tickの直接計測ではない。停止の所有はnative unmapでの明示tick除去・workarea source除去の読解と、animation許可条件のRust試験、実非表示/復元を組み合わせて確認する。最大20回/秒の実描画回数を外部計測したとは主張しない。同サイズでの移動終了分岐そのものは強制しておらず、実寸法が変わる通常/小workareaの反復操作と当該guardの読解が確認範囲。

保留した旧応答は旧接続の期限後に解放したもので、閉じたsocketへ実配信できたという主張はしない。新世代のGTK表示が旧Readyへ戻らないことを観測した。

新しい固定入口 `./scripts/smoke --desktop-live-portrait` はビルドせず、絶対パスの固定普通三成果物と隔離WMの前提を要求する。既定のsmokeCommandsへ常時追加しない理由はこの前提が通常のヘッドレス起動確認とは異なるため。正式testではコミット済み外部worktreeのこの入口をaidev smokeから実行する。現在はその正式smoke・cross・fresh finalは未実施。

## 正式test — コミット済み外部worktreeの通常配布物smoke

固定commit `06bafb4356dc0371407cfd9d69d2d142834eb778` を作業フォルダ外の `/tmp/sodashitsu-live-portrait-smoke-06bafb43` にcheckoutし、aidev smokeから `./scripts/smoke --desktop-live-portrait` を実行した。live全GTK/WS/PTY経路と既存静的4素材がexit0、52.663秒。製品1824入力とaidev runtime67入力、両HEAD、通常三実行体のSHA/modeを前後照合し一致した。製品build/installは行わず、設定は元bytes/modeへ復元した。関連Rustは現製品sourceの61 unique/0failed、GUIと静的素材は別の受入経路として扱い、再実行数を加算しない。cross R1は指摘0。fresh最終レビューは次工程。

```text
smoke: 20261203-native-desktop-live-portrait
$ cd /tmp/sodashitsu-live-portrait-smoke-06bafb43 && ./scripts/smoke --desktop-live-portrait
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /tmp/sodashitsu-live-portrait-smo" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[33]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /tmp/sodashitsu-live-portrait-smo" label="kernel")
dbus-daemon[33]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=41 comm="/usr/bin/python3 -c ?import gi?gi.require_version(" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 57
initial background focus held: 0xc00003 portrait: 0x1000003
portrait state: 担当がいません
GET-only portrait physical connections: 1
portrait state: 入力できます（担当 4e751208）
GET-only portrait physical connections: 1
portrait state: 入力できます（担当 4e751208）
portrait state: 入力できます（担当 4e751208）
portrait state: 入力できます（担当 4e751208）
small workarea normal geometry: (932, 416, 176, 584)
small workarea moving geometry: (932, 416, 211, 564)
small workarea moving geometry: (931, 416, 211, 564)
portrait state: 停止済み
dbus-run-session: ignoring unknown child process 89
portrait/child socket PIDs: [65, 89]
GET-only portrait physical connections: 1
portrait state: 入力できます（担当 0199075d）
GET-only portrait physical connections: 2
GET-only portrait physical connections: 3
ok two devices, actor restart, stale reply, reconnect, server restart and auth
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /tmp/sodashitsu-live-portrait-smo" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
ok unknown portraits, invalid sizes and duplicate arguments failed before GTK initialization
dbus-daemon[17]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /tmp/sodashitsu-live-portrait-smo" label="kernel")
dbus-daemon[17]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=25 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 41
ok four original assets painted at the expected visible aspect and size in real Gtk windows
ok closing one offline portrait left the other window drawn and able to close independently
smoke: pass (exit 0)

```
