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
