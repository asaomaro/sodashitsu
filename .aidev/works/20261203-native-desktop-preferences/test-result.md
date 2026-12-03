# 検証記録: ネイティブの外見とCORE音声設定

正式受入は未完了。機能・相互作用の全12基準は、通常配布物による結合検証と正式smokeの証拠で判定する。

## 事前調査

無改変の既存Pythonと実CORE 0.17.1のCPU話者照会は成功。52話者・136スタイル、同じworkerへの2要求が一致し終了0。これは依存処理の実現性確認で、新Rust UI/CLIの受入ではない。[生出力](evidence/research-speakers.log) [receipt](evidence/research-speakers-receipt.json)

## T1: 設定ストアと立ち絵の起動値

### 初回コンパイル

source 1,825入力、SHA `8d6021917097beecd761c30256b00aea951a5d1952bd778225c7457ab5d7f52e` を固定。native-uiのreleaseテストは17.788秒、exit 101。新しいテストが一時的な引数を借用したまま使うE0716で、テストを実行する前に停止した。機能の負対照・検証成功とは数えない。[生出力](evidence/t1-native-tests-v1.log) [実行記録](evidence/t1-native-tests-v1.json)

rootは引数の局所bindingへの修正をTerraへ依頼し、実装本体を変えずに修正。独立T1点検R1は実装の正確性・規約について指摘0件。テストの局所修正を含め、後続crossと最終reviewで全差分を点検する。

### 修正版のRust試験と通常成果物

source 1,825入力、SHA `ff3a26b20434bd67cc545b31a0459036b77fdc024b15fe1d76764104f0766257` を固定して前後一致。関連native-uiテストはlib54・bin8の計62件が成功、失敗0・ignored0、17.942秒。全設定の比較、UUID分離、未知形式と値、保存済みの後片付け、I/O終了所有、CLI項目別優先を含む。[生出力](evidence/t1-native-tests-v2.log) [receipt](evidence/t1-native-tests-v2.json)

通常native-ui成果物のビルドは12.345秒、exit 0。`cargo fmt -- --check` は6.737秒、exit 0。既存release targetを利用し、新debug targetを作らなかった。[通常build](evidence/t1-ordinary-build-v2.log) [整形](evidence/t1-format-check-v2.log) [入力archive receipt](evidence/source-t1-native-v2-receipt.json)

### 実GTKの保存値・CLI優先・次回起動

設定窓の新しい外見コントロールはT3で実装する。この段階では、隔離した現行設定ファイルを入力にして通常の静的立ち絵を起動した。保存ロボット96、素材だけのCLI上書き、サイズだけの上書き、両方の明示指定で、実画素とaccessible名・画像寸法が一致した。設定を書き換えても既存の窓は維持され、次の起動が女性192となった。起動前後で設定ファイルを上書きせず、サーバー用deviceファイルや子プロセスを作らない。[観測コード](evidence/probe-portrait-settings.py)

同一観測コードで、修正版1.590秒exit 0 → 保存済みの旧通常成果物8.788秒exit 1 → **最初と同じ修正版**1.656秒exit 0。旧成果物は起動・描画まで到達し、保存ロボットに対し女性を表示したところで失敗した。ビルドやfixture準備の失敗ではない。コード・旧/修正成果物のSHA/modeを照合した。[正例](evidence/t1-portrait-positive-v2.log) [旧負対照](evidence/t1-portrait-old-negative-v2.log) [再実行](evidence/t1-portrait-fixed-replay-v2.log) [旧成果物](evidence/baseline-normal-binaries.json) [修正版](evidence/candidate-t1-normal-v2.json) [観測コードSHA](evidence/t1-private-probe-inputs.json)

旧負対照の生出力:

```text
AssertionError: expected ('操舵室の立ち絵', 'ロボット船長') and absence of (); observed ['操舵室の立ち絵', '', '女性船長', '閉じる']
```

### 既存の連動立ち絵の結合回帰

同じ通常3成果物で、既存の実GTK/サーバー/PTYの連動立ち絵smokeを実行。54.517秒、exit 0。状態の表示、手動・システム抑制、既存の移動・小workarea・焦点、子会話、担当再開始・遅延応答・再接続・認証失効の利用経路を維持した。ここは既定の抑制値での既存経路確認で、設定窓から保存した抑制値の一連の確認はT3/T4に残す。[生出力](evidence/t1-live-regression-v2.log) [receipt](evidence/t1-live-regression-v2.json)

T1は完了。新しい設定窓と音声は未実装で、work全体のACと進捗台帳はまだ受入済みへ変更しない。

## T2: 話者照会と音声所有

初回source 1,828入力、SHA `f0604278731c5a73f4d8a34d978788ded019b7fe3b5c2585cb9584c16fd4bc4f` は前後一致。server voiceのrelease試験10件が成功、失敗0・ignored0。最適化ビルド9分13秒を含め565.979秒、実テスト11.28秒。話者照会10秒期限とFuture取消で実Pythonの親・inference群が終了し、次要求を拒否することを確認した。[生出力](evidence/t2-server-voice-tests-v1.log) [receipt](evidence/t2-server-voice-tests-v1.json)

独立T2点検R1でdesktopの終了結果がwatchで失われる指摘1件。これは上記server試験の対象外で、T2はまだ完了していない。server/protocol入力を保持し、desktop所有の修正と回帰試験を続ける。

### desktop修正版と終了receiptの負対照

修正版source1,828入力SHA `a82a24deff7c20400209aa7f21f37dac7d5d0fe0f4953d563cf7f2ab11c056ca` でnative-uiテスト67件（lib58/bin9）が成功、失敗0・ignored0、43.893秒。server/protocol入力は初回成功時と同じで、変更はdesktop3ファイルのみ。[生出力](evidence/t2-desktop-tests-v2.log)

同じ回帰テストのブロックを保持して音声所有者の修正箇所だけR1へ戻した。旧制御source SHA `7b9b1b98cc539639211ba59f6b2976ce519a0b43092ed800402181e4862a919e` は前後一致。ビルド成功後に、閉鎖でFinishedが残らない実assertionで失敗（18.037秒、exit101）。その後、修正版をbyte/mode一致で復元し、**正例の時点で保存した同じテストbinary** SHA `da146b03eebd047dbe5305236ed481dd52a36899482baedfd3bd0d6ce4bc7fb4` で同じ1件が成功（0.003秒、exit0）。[同一テストブロック](evidence/receipt-regression-v2.rs.txt) [旧負対照](evidence/t2-receipt-old-negative-v2.log) [修正版再実行](evidence/t2-receipt-fixed-replay-v2.log) [binary receipt](evidence/positive-desktop-lib-tests-v2.json)

負対照の生出力:

```text
assertion failed: matches!(&*updates.borrow(), Update::Finished
    { id: 42, epoch: 0, result: Err(_) })
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 56 filtered out
```

T2の正式なCLI/GUI/実CORE・ALSA結合確認は続行中。T2のチェックとwork受入はまだ付けない。

### 関連契約、CLIと機能境界

protocolの話者出力契約1件成功（22.560秒）、CLI voiceの引数と出力所有2件成功（129.395秒）。先のserver10件、desktop67件と合わせ、重複を除いた関連Rust試験80件が成功した。これはworkspace全数の実行ではない。[protocol](evidence/t2-protocol-tests-v2.log) [CLI](evidence/t2-cli-voice-tests-v2.log)

`cargo check --release --locked -p sodashitsu-desktop-assistant --no-default-features` は8.552秒で成功。共通のプロファイル・音声処理がnative-uiなしでも使える。`cargo fmt -- --check` は12.607秒で成功。[機能境界](evidence/t2-desktop-no-ui-v2.log) [整形](evidence/t2-format-check-v2.log)

### 通常3成果物と実COREのCLI

test-supportなしの通常 `soda`・`sodactl`・native-ui desktopのrelease buildは256.167秒、exit0。ソース1,828入力は前後一致。[通常build](evidence/t2-normal-build-v2.log) [成果物SHA/mode](evidence/candidate-t2-normal-v2.json) [入力archive](evidence/source-t2-native-v2-receipt.json)

実CORE 0.17.1のCPUで、通常 `soda voice speakers` が136スタイルを7,587 bytesのJSONとして返した。別々のCLIプロセスで2回取得して同じ結果となり、要求後に子を残さない。4 KiBの専用nonblocking pipeを読み取らずに保持した場合も、約2.36秒で出力エラーとなり、共有OFDのフラグを変更しなかった。Python13資産のSHAは不変。[正例コード](evidence/probe-speakers-cli.py) [正例](evidence/t2-speakers-positive-v2.log)

同一入口・同一試験で、正例4.629秒exit0 → 保存済み旧通常 `soda` 0.518秒exit1（内側CLIは未対応のUsage終了2）→ **最初と同じ修正版**3.446秒exit0。新しい話者取得の機能差を実CLIのassertionで確認し、起動準備やコンパイルの失敗を負対照とはしていない。[旧負対照](evidence/t2-speakers-old-negative-v2.log) [修正版再実行](evidence/t2-speakers-fixed-replay-v2.log)

負対照の生出力（先頭部分）:

```text
AssertionError: ('SPEAKERS_CLI_FAILED', 2, b'Usage: soda voice <synthesize|speak> --python ABS [--python-path ABS]
```

### 保存した音声の通常リマインダーと再生の維持

実GTK・通常サーバーの隔離試験は44.823秒exit0。設定窓の音声コントロールはまだT3で実装するため、ここでは正規の現行設定ファイルを入力にした。保存話者2と、CLI明示プロファイル内の話者8のそれぞれで、実新着のPCMが通常の実CORE合成の期待PCMと一致した。既定ALSA periodの小さい無音paddingだけを許容した。有効・ミュートのチェック状態は保存値と一致し、ミュートと無効のケースでも新着本文の閲覧・確認を続け、音声出力は発生しなかった。設定と元プロファイルのbytes、再起動時の端末UUIDを保持した。[観測コード](evidence/probe-saved-reminder-voice.py) [生出力](evidence/t2-saved-reminder-voice-v2.log)

子孫の確認は/procの10ms間隔で観測できた対象の終了確認であり、短命プロセスの全件捕捉を意味しない。設定窓の実試し聞き・取消の受入はT3/T4に残る。

既存CLIの再生試験も私有名前空間・ALSA file/null出力で実行し、11.536秒exit0。制御したblocked playerへのSIGINT/SIGTERM、回収後の再開、不正WAVとplayer欠落の拒否、実aplayの明示・既定・不正デバイスを確認した。実CORE合成WAVと45,056 bytesのPCMが一致。音声ハードウェアは使わない。[隔離wrapper](evidence/probe-alsa-regression.py) [生出力](evidence/t2-alsa-regression-v2.log)

試験コード・通常の新旧成果物のSHA/modeを前後照合した。T2は完了。設定画面での操作とwork全体のAC受入は引き続き未完了。

## T3: GTK設定と草稿

初回source1,829入力SHA `922958c378d2e0219d3439b2ffdb5e4abf590999e122e6656f6fc7140ad9e0b1` でnative-ui試験71件成功（29.791秒）。独立R1の取消条件should1が残るため、その時点ではT3完了にしない。[初回出力](evidence/t3-native-tests-v1.log)

修正版source1,829入力SHA `b909233e321204ad946441c25152389fa0372eb090c1f4552835e58552d5d216` で72件（lib58/bin14）が成功、失敗0・ignored0、18.312秒。保存後編集、保存中取消、二窓の保持再読込みと同じ項目の競合、音声と無関係な取消を確認。独立R2は指摘0。通常desktop build13.851秒、fmt check11.610秒ともexit0。[修正版出力](evidence/t3-native-tests-v2.log) [通常build](evidence/t3-normal-build-v2.log) [整形](evidence/t3-format-check-v2.log)

### GUI試験の初回操作調整

保存前の実音声を通す私有GUI試験は4.324秒exit1。素材コンボのAT-SPI親要素が直接grab_focusできず、素材を選ぶ前に試験側のfocus assertで止まった。機能の負対照や成功として数えない。GTKの通常Tab順で内側のボタンへ焦点を移す試験へ調整し、同じ通常配布物で再実行する。[失敗の生出力](evidence/t3-ui-voice-v2.log)

### 実GTK・COREの草稿試し聞きと保存

素材コンボの操作を通常Tab順に直した同じv2通常成果物で、19.918秒exit0。保存前のロボット96・動き抑制、プロファイル、話者2を画面から選び、実COREのCPU合成と隔離ALSA file/null出力を確認した。自動音声が無効でも試し聞きでき、停止後の再試行とミュートによる出力抑止を確認。保存前の設定ファイルと元プロファイルは不変、保存・再読込み・再起動後は選択値を復元し、管理接続の監視受け口への接続は0件だった。[観測コード](evidence/probe-settings-voice-ui.py) [生出力](evidence/t3-ui-voice-v3.log) [receipt](evidence/t3-ui-voice-v3.json)

これは素材・話者のTab選択と実キー操作を含むが、ネイティブファイル選択、全Tab順、実WMの焦点と他窓の操作を網羅した主張ではない。これらはT4で扱う。最初の試験コードもSHA一致の別名で保存した。[初回コード](evidence/probe-settings-voice-ui-failed-v1.py)

### URLだけの取消と音声処理の負対照

制御した私有Pythonの一覧取得を保留し、実GTKのURL編集だけを取り消した。同じコードでv2正例1.794秒exit0 → 修正前の通常desktop9.205秒exit1 → **最初と同じv2修正版**2.086秒exit0。旧版は実画面で「音声を停止しました。」となり、取得中を維持するassertionで失敗した。コンパイル・準備の失敗ではない。固定した親子3PIDの生存と解放後の終了、設定・元プロファイル不変も確認した。このタイミング試験のPythonは実COREではない。[観測コード](evidence/probe-settings-cancel-voice.py) [正例](evidence/t3-cancel-positive-v2.log) [旧負対照](evidence/t3-cancel-old-negative-v2.log) [同じ修正版の再実行](evidence/t3-cancel-fixed-replay-v2.log) [旧成果物の識別](evidence/candidate-t3-old-cancel-v1.json)

### 保存競合・後続編集・閉鎖と不明な結果

通常v2の二つの実GTK窓で全体CASの拒否、変更を残した再読込み、保存中に入力した後続草稿の保持を確認。受付済み保存中に閉じると窓を隠して処理を待ち、解放後に保存して正常終了した。既知のロック失敗はファイルを保ち、同じ窓で再試行できた。5.813秒exit0。この保存競合試験の操作はAT-SPIであり、キーボードや焦点の証拠には数えない。[コード](evidence/probe-settings-save-races.py) [生出力](evidence/t3-storage-races-v1.log)

不明な保存結果は、通常desktopを変えず、私有プロセスの私有設定ディレクトリのrenameだけを一度捕捉し、実際のrename成功後にEIOを返して観測した。結果不明で保存を止め、後続草稿を保持し、明示再読込みで実ファイルの最新値を表示してから再試行できた。v2は1.470秒exit0。rootは永続化実装のUnknown境界と、捕捉対象PID・ディレクトリ・ファイル名の制限、Cソース全体を確認した。注入.soは試験専用で配布物に含めない。[コード](evidence/probe-settings-save-unknown.py) [注入ソース](evidence/settings-rename-once-v1.c) [v2生出力](evidence/t3-storage-unknown-v1.log)

最新値は自身の不明保存で更新された可能性もあるため、画面の「別の窓の最新値」を「保存先の最新値」へ修正した。v3はこの表示文2箇所のみの変更であることを全1,829入力比較と逆置換で確認した。Rust制御・テストが同一なので72件を重複実行せず、通常desktopを13.512秒でビルド、fmt check11.242秒exit0、同じ不明保存試験をv3で1.713秒exit0まで確認した。[変更監査](evidence/t3-copy-only-audit-v3.json) [通常build](evidence/t3-normal-build-v3.log) [整形](evidence/t3-format-check-v3.log) [v3生出力](evidence/t3-storage-unknown-v3.log)

最終v3 source1,829入力SHA `a7ddd0a3020366f5a180e95ac3677cb72487c6b40dac0d5e1752c2ec2aa7eb83` は前後一致。通常desktop SHA `f89b2dc67f33828adaa6250622e53c16c1f227d0b0f1a98838d67165b15a48a1`。soda/sodactlはT2の同一通常成果物。関連Rust試験はT2の80件とT3のDraft5件の計85件で、workspace全数ではない。[通常成果物](evidence/candidate-t3-normal-v3.json) [入力archive receipt](evidence/source-t3-native-v3-receipt.json)

T3の実装と独立点検は完了。T4の通常smoke・利用手順と、work全体の正式な別worktree受入・最終レビューは未完了。進捗台帳の受入率はまだ変更しない。

取消の負対照の生出力（末尾のassertion）:

```text
AssertionError: expected ('話者一覧を取得中です。',) and absence of (); observed ['操舵室の設定', '', '接続先URL', '立ち絵の素材', '女性船長', '男性船長', 'ロボット船長', '操舵室アイコン', '立ち絵のサイズ', '動きを抑える', '音声プロファイル', '選ぶ…', '消す', '話者', 'プロファイルの既定', '音声を有効にする', 'ミュート', '話者一覧を取得', '試し聞き', '停止', '音声を停止しました。', '設定は次に開く窓へ適用されます。CLIの明示指定は保存値より優先します。', '変更を取り消しました。', '保存', '再読込み', '変更を取り消す', '閉じる']
```

## T4: 通常smokeの組込み

最初の通常入口 `./scripts/smoke --desktop-preferences` は固定v3の3成果物で16.260秒exit1。source1,835入力SHA `27d1b1546eb715771ab6447177e951002836c0967fb3153f9d68cd1513170813` は前後一致。保存値を使った静的立ち絵の画素・CLI優先・次回起動は成功したが、音声試験は最初のネイティブファイル選択窓のAT-SPI観測で停止した。CORE一覧・試聴まで到達していない。通常のScreenが受ける窓roleと実chooserの情報を切り分ける。これを製品不具合や機能の負対照とは判定しない。[全生出力](evidence/t4-smoke-v1.log) [実行記録](evidence/t4-smoke-v1.json)

```text
File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_preferences_voice.py", line 189, in main
    screen.observe(child.pid, '音声プロファイルを選ぶ')
AssertionError: expected ('音声プロファイルを選ぶ',) and absence of (); observed []
```

ファイル選択専用のAT-SPI観測を加えたv2では、取消と起点への焦点復帰、実ファイル選択、実話者取得・試し聞き・保存・再読込みまで到達した。21.838秒exit1は設定窓の終了時の厳格なstderr検査で発生。子自体はexit0/stdout空だが、私有セッションのGVFS接続警告とGtkのイベント警告が記録されている。これを無視して合格とせず、HOME/XDGの整合と発生段階を調べる。source1,835入力SHA `165e374eb1ce668a5eaf272db0cc0ce3f4f3895965036b24ecf9c8249a82ae11` は前後一致。[全生出力](evidence/t4-chooser-v2.log)

```text
File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_preferences_voice.py", line 282, in main
    screen.close(child)
File "/workspaces/sodashiitsu-rust/scripts/desktop_accessibility.py", line 65, in close
    assert child.returncode == 0 and not stdout and not stderr, (child.returncode, stdout, stderr)
Gtk-CRITICAL **: 15:19:56.807: gtk_widget_event: assertion 'WIDGET_REALIZED_FOR_EVENT (widget, event)' failed
```

v3の私有HOME/XDGとlocal GIOを揃えた音声試験は29.961秒exit1。GVFSの子stderr警告は解消し、Gtk警告だけが残った。位相の時刻から、警告は設定終了時ではなくファイル選択のパス入力中だった。次は場所の入力欄をCtrl+Lで明示してから入力し、暗黙の場所入力開始と連続キーの干渉を切り分ける。stderr検査は緩めない。[生出力](evidence/t4-chooser-v3.log)

```text
2026-12-03T15:21:51.368+00:00 chooser open for selection
Gtk-CRITICAL **: 15:21:51.999: gtk_widget_event: assertion 'WIDGET_REALIZED_FOR_EVENT (widget, event)' failed
2026-12-03T15:21:53.796+00:00 chooser selection complete and focus restored
```

同じ固定入力で、拡張した保存競合（同一項目の最新値表示、keep/discardを含む）は9.107秒exit0、制御した一覧取得中のミュート変更・回収・再試行と閉鎖は6.218秒exit0だった。いずれも別々の私有名前空間で実行し、製品の共有状態はない。source1,835入力SHA `632e2b20831564eec623f6cbce298d846fca97f0f6ba147dab6eed284760d48b` は各実行後も一致。[保存競合](evidence/t4-races-v3.log) [音声所有](evidence/t4-cancel-v3.log)

v4のchooser試験は10.478秒exit1。新しい観測ヘルパーが既存 `fixture.until` の戻り値を使ったが、その関数は値を返さないため、Ctrl+Lの検証前に試験側が失敗した。対象ノードを保持して返す局所修正を行う。機能の負対照とはしない。[生出力](evidence/t4-chooser-v4.log)

```text
fixture.until(lambda: chooser.get_state_set().contains(screen.atspi.StateType.SHOWING))
AttributeError: 'NoneType' object has no attribute 'get_state_set'
```

同じ固定入力のリマインダー試験は56.546秒exit0。**実GTK設定画面で話者2と有効を保存**し、通常リマインダーの新着音声が実COREの期待PCMと一致した。CLIプロファイルの話者8、保存ミュート・無効時の本文確認、設定と元プロファイル不変、端末UUIDの再起動保持も成功。観測された子孫の終了確認であり、短命な全子孫の完全捕捉ではない。[生出力](evidence/t4-reminders-v4.log)

既存の接続先設定smokeも16.919秒exit0。IPv4/IPv6、二つの実サーバーの保存/明示URL、既存窓の接続保持、競合拒否、受付済み保存中の閉鎖、ロック失敗と再試行、閉鎖後の失敗通知、不正形式と明示URLの独立利用を維持した。source1,835入力SHA `e71e23efbe20bab7ba6b78875a77336caa0330829c6ef8c68cfd8bd21ad46258` は全実行後一致。[生出力](evidence/t4-connection-v4.log)

v5はヘルパーの戻り値を修正してchooser表示・WM焦点・場所欄の観測まで到達したが、パス確定後の設定値更新待ちで18.922秒exit1。場所欄の既存文字と実入力文字を観測してから確定するよう試験を修正する。source1,835入力SHA `dccb7f66b14c741b906ff18d683e2c940fc7a62cd949767969ef730335737629` は前後一致。[生出力](evidence/t4-chooser-v5.log)

```text
File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_preferences_voice.py", line 293, in main
    fixture.until(lambda: text_value(screen, child, '音声プロファイル') == str(profile))
AssertionError: private fixture deadline
```

v6のchooser試験は16.290秒exit1。場所欄が入力前は空、確定前は期待する絶対パスと一致することまで観測したが、Enter後の設定値更新待ちで失敗し、追加診断にもText interfaceのNone扱いの誤りがあった。明示の［選ぶ］操作と診断のNone処理を修正する。[生出力](evidence/t4-chooser-v6.log)

```text
2026-12-03T15:26:59.304+00:00 chooser location before input: ''
2026-12-03T15:27:00.388+00:00 chooser location before Return: '/tmp/settings-voice-ui-mv750qdn/audio/profile.json'
AssertionError: private fixture deadline
TypeError: Argument 0 does not allow None as a value
```

既存の静的立ち絵smokeは1.530秒exit0。4素材の実画素・寸法、引数エラーのGTK前拒否、片方を閉じても別窓を保持する経路を確認した。隔離したHOME/XDGを渡す変更で、通常の保存値読込みに必要な環境を保つ。source1,835入力SHA `c184fd64277bc4d98918f73808e033b2778a19ace6f12675f0f501db152f1524` は前後一致。[生出力](evidence/t4-static-regression-v6.log)

v7は明示の［選ぶ］で確定し、場所欄と設定値の一致、焦点復帰、実CORE試聴、保存・再読込みまで成功。30.050秒exit1の理由はGTKイベント警告2行だけだった。[生出力](evidence/t4-chooser-v7.log)

rootはSodashitsuを一切起動しない最小GTKで切り分けた。最初の診断11.718秒exit1は観測対象タイトルをセットし忘れ、chooser以前で停止。指定を直した最小プログラムは2.959秒exit0で、同じ警告2行を再現した。この診断exit0は「警告再現のassertion成功」であり、アプリの終了成功を意味しない（診断の純GTK子は後片付けのSIGTERM終了）。[最小コード](evidence/probe-pure-gtk-chooser.py) [初回失敗](evidence/t4-pure-gtk-chooser-v1.log) [再現出力](evidence/t4-pure-gtk-chooser-v2.log) [一次確認](evidence/root-primary-gtk-chooser-warning.json)

```text
pure Gtk location visible:
pure Gtk return: -15 stdout: b'response -4\n' stderr: b"\n(-c:23): Gtk-CRITICAL **: 15:31:54.525: gtk_widget_event: assertion 'WIDGET_REALIZED_FOR_EVENT (widget, event)' failed\n\n(-c:23): Gtk-CRITICAL **: 15:31:54.525: gtk_widget_event: assertion 'WIDGET_REALIZED_FOR_EVENT (widget, event)' failed\n"
```

D11に従い、該当環境・完全一致の警告だけを局所的に明示記録する。その他のstderr、終了失敗や機能の不一致は合格にしない。

v8はchooserと音声の機能を通過した後、局所終了ヘルパーの版確認で33.235秒exit1。試験側がgi.require_versionなしでGtk4をimportしていた。実製品と同じGtk3を明示して確認するよう修正し、警告の版条件は緩めない。[生出力](evidence/t4-chooser-v8.log)

```text
PyGIWarning: Gtk was imported without specifying a version first. Use gi.require_version('Gtk', '4.0') before import to ensure that the right version gets loaded.
assert (Gtk.get_major_version(), Gtk.get_minor_version(), Gtk.get_micro_version()) == (3, 24, 41)
AssertionError
```

### chooserから実試聴・保存・通常立ち絵まで成功

v9は29.881秒exit0。ネイティブ選択のEscape取消と起点の焦点復帰、Ctrl+Lの場所欄への実キー入力、明示［選ぶ］での確定、実CORE一覧と話者2の草稿試聴、ミュート抑止、停止・再試行、保存・再読込み・再起動を通した。**設定画面で保存した同じ文書を通常の静的立ち絵が読み、ロボット96の実画素を確認した。** 管理接続は0件、元プロファイル不変。再起動した設定窓と立ち絵は従来のstderr空検査を通過した。[生出力](evidence/t4-chooser-v9.log)

D11の既知GTK警告2行は完全一致と版を検査して生出力に記録した。これ以外の警告は許容していない。source1,835入力SHA `685601353c6ad544639e5e15f401a8cdbade7c74464686907a5d4ae62f72345d` は前後一致。本体Rustと通常成果物はT3v3のまま。T4は残る所有中の停止・WM/PTY非干渉の受入を続け、まだ完了にはしない。

### 合成要求中・再生中の所有と回収

制御した私有worker/playerを通常GTKと同梱sodaの実プロトコルへ接続し、合成要求受信後・playerがWAVを受け取った後のそれぞれで、停止・ミュート変更・閉鎖の6ケースを確認した。初回9.644秒exit0は生存しない状態までの確認だったため、既知PIDが `/proc` から消えるまで待つ条件へ強めた。修正版9.651秒exit0。停止後と再試行の正常完了後、観測して保持したCLI、worker、inference、playerとその子が全て消失し、開始ボタンの抑止・古い完了表示の不採用・再試行を確認した。設定ファイルは不変。source1,836入力SHA `361ac9879bc84fade498ffd7f696aa708b67b696220233084b9ec559e56ae9ec` は前後一致。[初回](evidence/t4-ownership-v1.log) [修正版](evidence/t4-ownership-v2.log)

ここは実CORE/実aplayではなく、同期点を制御した試験である。実CORE/ALSAの正常経路の証拠と区別する。観測できない短命な子孫を全件捕捉したとも主張しない。

### WM・会話・PTYと設定の結合確認

初回focus試験は6.054秒exit1。35回のTab操作でコンボ2項目の焦点を記録できず、最初の操作一覧assertionで停止した。Screenの名前→要素辞書が同名の無名内部要素を上書きするため、コンボ内部の焦点ノードを落としている可能性を切り分ける。名前で平坦化せず実ツリーを走査する局所修正を行う。以降の保存・会話・PTY・連動立ち絵のケースは未実行。source1,837入力SHA `ac5694eae1b38bdd0e5cc2d9c30f0b77afa1a7f226e3b210bf95d4e99bedde5d` は前後一致。[生出力](evidence/t4-focus-v1.log)

```text
assert required <= names, (required - names, names)
AssertionError: ({'話者', '立ち絵の素材'}, {'', '接続先URL', '操舵室の設定', '選ぶ…', '音声プロファイル', '話者一覧を取得', '変更を取り消す', '再読込み', 'soda-desktop-assistant', '動きを抑える', '消す', 'main', '音声を有効にする', 'ミュート', '保存', '閉じる', '試し聞き', '立ち絵のサイズ'})
```

focus v2の実ツリー走査でもコンボ2項目のFOCUSED状態は得られず、6.241秒exit1。実ツリーではコンボは有効・表示中だがFOCUSED/FOCUSABLE状態を持たず、内部メニューにも焦点ノードを公開していないことを観測した。名前辞書だけが原因という初回の仮説はこの結果では支持されなかった。全操作欄の要件を維持し、コンボについてはTab後の実キーで選択変更・メニュー開閉を観測するよう変更する。通常の操作欄は従来のFOCUSED観測を続ける。[全診断出力](evidence/t4-focus-v2.log)

focus v3は素材のTab到達と男性選択→女性復元を実際の選択値で確認したが、話者メニューにF4を送った後の表示待ちで14.413秒exit1。rootがGTK 3.24.41の一次ソースを直読し、実際の既定キーがAlt+Downで、F4の登録がないことを確認した。試験入力を実仕様に合わせ、メニュー表示・閉鎖と全操作欄の期待は維持する。source1,837入力SHA `de196d09929b7916f159711354d2706009b91d4199810ba5a3b174f9b6d355d7` は前後一致。[生出力](evidence/t4-focus-v3.log) [一次照合](evidence/root-primary-gtk-combo-bindings.json)

```text
Tab reached portrait combo: male selected, female restored
fixture.until(lambda: speaker_menu_visible(screen, settings))
AssertionError: private fixture deadline
```

focus v4はTabと両コンボの操作確認を通過し、空URLのGUI保存、女性96/抑制→ロボット160/非抑制の保存と既存静的窓保持・次回描画、未保存ダイアログのEscape復帰、実会話の草稿と背景保存完了時の焦点保持、別PTYへの前後入力まで到達した。20.026秒exit1は連動立ち絵の保存済み抑制を手動解除した後、画素変化を待つ箇所で発生。初期抑制のチェックと静止画は観測したが、解除後に確定actorを表示しているかを待っていなかった。実状態の表示と解除状態を追加で観測し、単なる準備不足か製品問題かを切り分ける。source1,837入力SHA `0950f10d790fd8e10e274a634433a3c97663609d3622969450384fca312069fb` は前後一致。[全生出力](evidence/t4-focus-v4.log)

```text
Tab reached portrait combo: male selected, female restored
Tab reached speaker combo: menu opened and dismissed, default retained
File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_preferences_focus.py", line 306, in main
    paint.changing(screen, live)
AssertionError: GTK accessibility deadline
```

### WM・会話・別PTY・保存した連動抑制の結合成功

focus v5は12.554秒exit0。実連動窓の「入力できます（担当 …）」を待ってから、保存した抑制の初期静止、手動解除後の実画素変化、システム設定による抑制と解除後の再開を確認した。先の画素待ち失敗は、確定担当の表示前から検査していた試験の準備不足だった。ソース1,837入力SHA `c6620c3b53116a4748f0180c6e29f4391949fd0d4c0e798991b49f4255d15c0e` は前後一致。[生出力](evidence/t4-focus-v5.log)

同じ一連の実行で、空URLからの設定保存とオフライン描画、GUIから2組の外見を保存した既存窓保持・次回適用、16種の有効操作欄へのTab到達（コンボは実キー操作で確認）、未保存の再読込み/閉鎖確認のEscapeと起点への焦点復帰を確認した。背景の保存完了が実会話のWM/入力焦点と入力中の「beforeafter」を保ち、設定のキー・スクロールがactor入力へ流れず、別の実PTYにも前後の入力を送れた。非アクティブ試聴の完了、前面設定窓のWM閉鎖による元窓への復帰、連動窓を開いたままの別外見保存は追加の確認に残す。

focus v6は非アクティブ設定での制御試聴完了中も会話の焦点・追加入力とactor入力不変を保ち、設定窓を前面にしたAlt+F4終了後に会話へ焦点を戻すケースを通過した。23.305秒exit1は連動画像のcanvas寸法を静的GtkImageと同じと仮定した検査で発生。rootが実描画を読むと、live DrawingAreaの幅はコントロールに合わせて広がり、画像は中央に置かれる。保存サイズの長辺と元画像の画素照合を保ち、canvasそのものの幅と画像幅を区別するよう試験を修正する。ソース1,837入力SHA `ec05e39efbdcdc8ae3043b33d0a1e955bc2fa5f73f6dcee1a60c12d68ab0fdad` は前後一致。[生出力](evidence/t4-focus-v6.log)

```text
File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_preferences_focus.py", line 399, in main
    live_image(screen, live, '立ち絵 女性船長', (46, 96))
AssertionError: private fixture deadline
```

focus v7は16.064秒exit1。実画素を読む前の期待サンプル生成で、alpha255を要求したため女性素材の対象点が0となった。rootが実PNGの同じcrop/縮小を調べ、alpha250以上なら女性39点/26色、ロボット483点/124色、alpha255なら両方0点であることを確認した。既存の静的画像試験も250以上を使っている。元PNGとの実RGB照合、十分な点数・色数、保存サイズの長辺を保ち、縮小後のalphaだけを実データへ合わせる。[生出力](evidence/t4-focus-v7.log) [描画とPNGの一次確認](evidence/root-primary-live-image.json)

```text
assert len(samples) >= 30 and len({rgb for _, _, rgb in samples}) >= 5, (filename, len(samples))
AssertionError: ('captain-female.png', 0)
```

### 非アクティブ試聴・WM閉鎖復帰・連動窓の次回適用まで成功

focus v8は20.195秒exit0。非アクティブな設定の制御試聴完了が、実会話のWM/入力焦点と「beforeafterpreview」の草稿を保った。前面の設定窓への実Alt+F4で通常終了0/stdout/stderr空となり、元の会話と編集欄に焦点が戻った。別PTYへの後続入力も成功した。[生出力](evidence/t4-focus-v8.log)

連動窓を開いたままGUIで別外見を保存した後も、旧窓は女性96と窓内の一時解除を維持し、新窓はロボット160と保存した抑制で起動した。実canvasは幅206で、画像の高さは96/160。元PNGをcrop/縮小した不透明な平坦画素と中央の実描画を照合し、女性39/39点、ロボット483/483点、再表示した旧女性39/39点が一致した。全操作欄、オフライン2組、ダイアログ、背景保存、既存の抑制/解除も同じ実行で成功。source1,837入力SHA `c10b9af886c2d9fa412d92eb895363db77e5bcc0aeaad628454adc670d7bc6e1` は前後一致。残りは実CORE・実aplayの途中回収と正式なwork全体の検証・点検である。

### 実CORE・実aplayの途中停止と再試行

real-cancel v1は28.051秒exit1。実COREのresidentとinferenceが生存し、playerはまだ始まっていない点でGTK停止→既知3PIDの消失→実PCM一致の再試行は成功。実aplayも期待PCMの先頭512 bytesをFIFOへ出したが、残byte数が4096になることを待つ試験で失敗した。rootがpipe(7)の書込み待ちを確認し、byte数だけでなく実playerの待機位置を観測するよう修正した。[初回生出力](evidence/t4-real-cancel-v1.log) [一次確認](evidence/root-primary-pipe-blocking.json)

```text
real CORE worker and inference before aplay: (78, 79, 80)
ok real CORE/ALSA synthesis stop, known PID reap and matching retry
fixture.until(pipe_full, timeout=15)
AssertionError: private fixture deadline
```

v2は18.803秒exit0。COREの再生前停止に加え、**実aplayの実行ファイルを/procで照合**し、先頭PCMの期待値一致、私有FIFO容量4096、残3584とplayerの `pipe_write` 待ちを同時に観測した後、GTKの［停止］でCLIとplayerの `/proc` 消失を確認。通常ファイルへ戻した同じ設定の再試行で期待PCM全体が一致した。音声ハードウェアを使わず、Python資産も変更していない。CORE側の停止位置はPython起動後・再生前であり、特定の内部C合成関数への到達は主張しない。合成要求中の厳密な制御点は前掲の制御worker試験で扱う。[修正版生出力](evidence/t4-real-cancel-v2.log)

```text
real CORE worker and inference before aplay: (79, 80, 81)
ok real CORE/ALSA synthesis stop, known PID reap and matching retry
real aplay produced 512 FIFO bytes and waits in pipe_write: (134, 169) {'remaining': 3584, 'wchan': 'pipe_write'}
ok real CORE/ALSA playback stop, known PID reap and matching retry
```

### 利用不能な音声資産と本文操作

リマインダー5ケースの最新版は48.209秒exit0。追加した正規プロファイルの資産ディレクトリだけを私有の存在しない場所へ向け、有効のまま新着を受けた。画面の音声エラー後も本文を開き確認済みにでき、PCMは発生せず、設定・元プロファイル・端末UUIDの再起動保持を確認した。既存のGUI保存話者・CLIプロファイル・ミュート・無効も維持。source1,838入力SHA `d9b1f46db151cfda022939ebca9fd1571773997d4c62a689710f4d45e3873c70` は前後一致。[生出力](evidence/t4-reminders-v5.log)

T4の候補上の検証と利用手順は揃った。新しいsmoke入口は絶対パスの通常3成果物を要求し、ビルドしない。実CORE・私有ALSA・GUIを要求するため、通常ヘッドレス用のsmokeCommandsへ常時追加しない。正式testではコミット済みの外部worktreeの新入口と関連の接続先設定・静的描画をaidev smokeで実行する。今は全体cross、正式外部smoke、fresh最終reviewは未実施。

T3v3から現在までのRust/Cargo/Python資産入力と通常3成果物のSHA/modeは不変。T4は試験入口と補助スクリプト、利用手順だけの変更で、成功済み85件の関連Rust試験を再実行していない。連動画像の閾値は実測が全点一致だった根拠から98%へ強め、正式smokeでその条件も検証する。[再利用監査](evidence/t4-product-reuse-audit-v1.json)

cross R1の独立横断点検は指摘0。候補上の検証を終えたT4をコミットしてから、coding承認・正式外部worktree testへ進む。

## 正式test — コミット済み外部worktreeの通常成果物

固定commit `61eb941bfde9f8302b85a340530be22105efd97c` を `/tmp/sodashitsu-preferences-smoke-61eb941b` にcheckoutし、aidev smokeから通常の設定結合入口、既存の接続先設定、静的立ち絵の3入口を実行した。175.746秒、exit0。ソース1,838入力とaidev runtime67入力、rootとworktreeのHEAD、通常3実行ファイルのSHA/modeは前後一致。smoke選択の設定は元のbytes/modeへ復元した。製品のbuild/installは行っていない。画像の98%条件も実描画で成功した。[実行記録](evidence/formal-smoke-v1.json) [全生出力](evidence/formal-smoke-v1.log) [実行ドライバー](evidence/formal-smoke-driver.py)

### 起動確認の生出力

```text
smoke: 20261203-native-desktop-preferences
$ cd /tmp/sodashitsu-preferences-smoke-61eb941b && ./scripts/smoke --desktop-preferences
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /tmp/sodashitsu-preferences-smoke" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[17]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /tmp/sodashitsu-preferences-smoke" label="kernel")
dbus-daemon[17]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=18 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 35
ok actual saved artwork pixels and size, per-field CLI override, next-launch application and offline no-child/no-device
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 -B /tmp/sodashitsu-preferences-sm" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[20]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 -B /tmp/sodashitsu-preferences-sm" label="kernel")
dbus-daemon[20]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
2026-12-03T16:12:13.289+00:00 chooser open for cancellation
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=57 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 83
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.GPhoto2VolumeMonitor' requested by ':1.5' (uid=0 pid=57 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.GPhoto2VolumeMonitor'
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.MTPVolumeMonitor' requested by ':1.5' (uid=0 pid=57 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.MTPVolumeMonitor'
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.AfcVolumeMonitor' requested by ':1.5' (uid=0 pid=57 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.AfcVolumeMonitor'
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.GoaVolumeMonitor' requested by ':1.5' (uid=0 pid=57 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gnome.OnlineAccounts' requested by ':1.10' (uid=0 pid=104 comm="/usr/libexec/gvfs-goa-volume-monitor" label="kernel")
goa-daemon-Message: 01:12:13.518: goa-daemon version 3.50.4 starting
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gnome.Identity' requested by ':1.11' (uid=0 pid=109 comm="/usr/libexec/goa-daemon" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gnome.OnlineAccounts'
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.GoaVolumeMonitor'
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gnome.Identity'
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='ca.desrt.dconf' requested by ':1.5' (uid=0 pid=57 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'ca.desrt.dconf'
2026-12-03T16:12:14.093+00:00 chooser cancel with Escape
2026-12-03T16:12:14.221+00:00 chooser open for selection
2026-12-03T16:12:15.381+00:00 chooser location before input: ''
2026-12-03T16:12:16.443+00:00 chooser location before accept: '/tmp/settings-voice-ui-_ntduwlp/audio/profile.json'
2026-12-03T16:12:17.241+00:00 chooser selection complete and focus restored
2026-12-03T16:12:32.083+00:00 closing settings after save and reload
known GTK chooser warnings: 2

(soda-desktop-assistant:57): Gtk-CRITICAL **: 16:12:14.920: gtk_widget_event: assertion 'WIDGET_REALIZED_FOR_EVENT (widget, event)' failed

(soda-desktop-assistant:57): Gtk-CRITICAL **: 16:12:14.922: gtk_widget_event: assertion 'WIDGET_REALIZED_FOR_EVENT (widget, event)' failed
ok GTK saved draft, speaker 2 preview PCM, mute, stop, reload, restart and no management connection
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 -B /tmp/sodashitsu-preferences-sm" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[18]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 -B /tmp/sodashitsu-preferences-sm" label="kernel")
dbus-daemon[18]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=27 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 45
ok saved-speaker: saved controls, arrival, PCM, unchanged config and device restart
ok cli-profile: saved controls, arrival, PCM, unchanged config and device restart
ok saved-muted: saved controls, arrival, PCM, unchanged config and device restart
ok saved-disabled: saved controls, arrival, PCM, unchanged config and device restart
ok saved-unavailable: saved controls, arrival, PCM, unchanged config and device restart
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 -B /tmp/sodashitsu-preferences-sm" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[19]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 -B /tmp/sodashitsu-preferences-sm" label="kernel")
dbus-daemon[19]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=21 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 39
dbus-run-session: ignoring unknown child process 54
dbus-run-session: ignoring unknown child process 77
ok URL-only cancel leaves held speaker lookup active and completes it
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 -B /tmp/sodashitsu-preferences-sm" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[18]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 -B /tmp/sodashitsu-preferences-sm" label="kernel")
dbus-daemon[18]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=20 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 38
dbus-run-session: ignoring unknown child process 44
ok controlled synthesis: stop, ownership and retry
dbus-run-session: ignoring unknown child process 65
ok controlled synthesis: mute, ownership and retry
dbus-run-session: ignoring unknown child process 88
ok controlled synthesis: close, ownership and retry
dbus-run-session: ignoring unknown child process 126
ok controlled playback: stop, ownership and retry
dbus-run-session: ignoring unknown child process 151
ok controlled playback: mute, ownership and retry
dbus-run-session: ignoring unknown child process 174
ok controlled playback: close, ownership and retry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 -B /tmp/sodashitsu-preferences-sm" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[19]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 -B /tmp/sodashitsu-preferences-sm" label="kernel")
dbus-daemon[19]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=55 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 73
real CORE worker and inference before aplay: (79, 80, 81)
ok real CORE/ALSA synthesis stop, known PID reap and matching retry
real aplay produced 512 FIFO bytes and waits in pipe_write: (134, 169) {'remaining': 3584, 'wchan': 'pipe_write'}
ok real CORE/ALSA playback stop, known PID reap and matching retry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 -B /tmp/sodashitsu-preferences-sm" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[27]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 -B /tmp/sodashitsu-preferences-sm" label="kernel")
dbus-daemon[27]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=28 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 46
Tab reached portrait combo: male selected, female restored
Tab reached speaker combo: menu opened and dismissed, default retained
portrait state: 入力できます（担当 ef3eceff）
live source captain-female.png: 39 samples, 26 colors
live image 立ち絵 女性船長: {'canvas': (1054, 647, 202, 96), 'matches': [(78, 39, 39), (78, 39, 39)]}
portrait state: 入力できます（担当 ef3eceff）
live source captain-robot.png: 483 samples, 124 colors
live image 立ち絵 ロボット船長: {'canvas': (1054, 606, 202, 160), 'matches': [(50, 483, 483), (50, 483, 483)]}
live source captain-female.png: 39 samples, 26 colors
live image 立ち絵 女性船長: {'canvas': (1054, 647, 202, 96), 'matches': [(78, 39, 39), (78, 39, 39)]}
ok WM settings controls, drafts, offline saved portraits, conversation/PTy and live reduced motion
A connection to the bus can't be made
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 -B /tmp/sodashitsu-preferences-sm" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[18]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 -B /tmp/sodashitsu-preferences-sm" label="kernel")
dbus-daemon[18]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=20 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 39
ok settings conflict, save during edits, accepted close, failure and retry
$ cd /tmp/sodashitsu-preferences-smoke-61eb941b && /usr/bin/python3 -B scripts/smoke_desktop_connection_settings.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/desktop-preferences-primary/candidate-t3-normal-v3/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/desktop-preferences-primary/candidate-t3-normal-v3/soda-desktop-assistant
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /tmp/sodashitsu-preferences-smoke" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[17]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /tmp/sodashitsu-preferences-smoke" label="kernel")
dbus-daemon[17]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.6' (uid=0 pid=40 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 64
ok GTK saved and reloaded IPv4 and IPv6 addresses, rejected a stale save, and selected two real management destinations
ok closing GTK waited for the accepted write, and restart restored the committed address
ok a timed-out save kept the old document intact and the same window could retry
ok a save that failed after closing GTK reported the error and kept the old document
ok invalid settings stayed untouched and an explicit endpoint worked independently
$ cd /tmp/sodashitsu-preferences-smoke-61eb941b && /usr/bin/python3 -B scripts/smoke_desktop_portrait.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/desktop-preferences-primary/candidate-t3-normal-v3/soda-desktop-assistant
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /tmp/sodashitsu-preferences-smoke" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
ok unknown portraits, invalid sizes and duplicate arguments failed before GTK initialization
dbus-daemon[17]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /tmp/sodashitsu-preferences-smoke" label="kernel")
dbus-daemon[17]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=25 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 42
ok four original assets painted at the expected visible aspect and size in real Gtk windows
ok closing one offline portrait left the other window drawn and able to close independently
smoke: pass (exit 0, 3 本)

```

### 新しい設定画面の旧通常版負対照と同じ修正版の再実行

正式smokeの正例に続け、**同じコミット済み外部worktreeの同じ試験コード**を保存済みの旧通常版へ渡した。旧版は設定窓の起動とURL表示に成功した後、新しい素材欄を必要とする実画面のassertionで14.607秒exit1となった。準備やコンパイルの失敗ではない。その後、**最初の正例と同じ保存済みの通常3成果物のうちsoda/desktopをそのまま**使い、24.471秒exit0。ソース・両HEADと新旧実行体のSHA/modeは前後一致した。[旧負対照](evidence/formal-ui-old-negative-v1.log) [同じ修正版の再実行](evidence/formal-ui-fixed-replay-v1.log) [識別と前後照合](evidence/formal-ui-nc-inputs-v1.json)

```text
AssertionError: expected ('接続先URL', '立ち絵の素材') and absence of (); observed ['操舵室の設定', '', '接続先', '接続先URL', '保存', '再読込み', '閉じる']
```

## 受け入れ基準ごとの最終判定

| 基準 | 判定 | 根拠 |
| --- | --- | --- |
| AC1 | pass | 正式voice/focusで全設定コントロール・ネイティブ選択・実話者取得・保存と再起動。空URLの新規設定も保存。 |
| AC2 | pass | 正式portrait/focusでGUI保存2組・静的/連動の実画素、CLI項目別優先、既存窓保持と次回適用、手動/OS抑制。 |
| AC3 | pass | 正式reminders全5ケースでGUI保存話者、CLI別プロファイル、有効/ミュート、資産不在時の本文確認、設定/UUID保持。 |
| AC4 | pass | 正式voiceで保存前の実CORE期待PCM、管理接続0、元設定/profile不変。cancel/ownershipで旧世代・失敗と再試行。 |
| AC5 | pass | 正式real_cancelの実Python起動後・再生前停止と実aplay書込み中停止、ownershipの合成要求/再生中6ケースで停止/条件変更/閉鎖と既知PID消失・再試行。 |
| AC6 | pass | 正式races/connectionで全体CAS、同一/別項目のkeep/discard、保存後編集、受付済み閉鎖、既知失敗と再試行。T3の同じ通常v3成果物で不明保存の実rename/EIOと明示再読込みも確認。 |
| AC7 | pass | 正式focus/connectionで実会話と別PTYを継続、実2接続先と明示URL、音声処理はローカル明示操作。Rust入力/既存Python資産はT3から不変。 |
| AC-I1 | pass | 通常settings入口、新規/保存済み、未保存変更確認、ボタンと実Alt+F4の閉鎖を実GTKから観測。 |
| AC-I2 | pass | 各保存/取消/再読込み/試聴/停止の画面結果とファイル・PCMを正式入口から観測。 |
| AC-I3 | pass | 16種の有効操作欄を実Tabで到達し、コンボの実選択/開閉、選択/確認のEscape、試聴・保存・閉鎖を確認。主窓Escapeの同じ閉鎖入口への配線はrootのコード読解でも確認。 |
| AC-I4 | pass | 選択/確認からの起点focus、前面設定のWM閉鎖後の元会話focus、保存/試聴結果で編集中focusを維持。 |
| AC-I5 | pass | 正式focusで設定のキー/scroll非転送、別PTY前後入力、非アクティブ保存/試聴完了中のWM/入力焦点と草稿保持。 |

関連Rustは現製品入力に対する85 unique passed / 0 failed。GUI・CLIの利用経路と再実行回数をその件数へ混ぜない。正式3入口は全成功。最終ラウンドでは予期しない失敗は発生していない（旧負対照の失敗は期待どおり）。前掲の試験側の調整と生出力は履歴として残す。

## 未検証の穴・対象外と既知の制約

このwork内の受け入れ基準に未解決の失敗はない。Linuxの隔離X11/Openbox/GTK、CORE 0.17.1 CPU、実aplayの私有ALSA file/null/FIFO出力で確認した範囲であり、物理スピーカー・別デスクトップ環境・実複数モニター・他OSを検証した主張ではない。新規利用者向けで、旧TS設定の引継ぎ・互換読取りは含めない。CORE側の途中停止はPython起動後・再生前の観測で、特定C関数内の到達は断定しない。既知PIDの消失は確認したが短命な全子孫の完全捕捉ではない。GTK 3.24.41のネイティブ選択の特定警告は最小GTKで再現し、D11の狭い条件だけを明示記録している。

設定全体のテーマ・トレイ・窓レイヤー等は対象外の残作業であり、`T10.01.settings-actions` はremainingを維持する。`T10.04.desktop` のLinuxの受入判断は、これらの正式証拠と後続のfresh最終レビューで行う。
