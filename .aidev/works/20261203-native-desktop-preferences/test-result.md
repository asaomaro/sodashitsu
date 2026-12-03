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
