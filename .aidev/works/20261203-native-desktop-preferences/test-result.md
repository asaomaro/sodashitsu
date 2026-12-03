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
