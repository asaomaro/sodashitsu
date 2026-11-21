# 独立点検 · 開発Webアプリの表示先

## Requirements

R1 should 4。固定版の入力パス、Vueの操作範囲、実ペイン資格と別のWSの拒否、全体32件・90秒・回収の判定を記した。R2の残指摘は0件。

## Design

R1 must 1、should 2。閉じる処理と登録の順序、同じ画面で別runを指定した場合の状態、30秒の更新と失効後に再登録しないことを実Chromiumの観察に加えた。R2の残指摘は0件。

## Architecture

R1 should 3。Aの画面とscopeからBの現在WSを通り、Bのペイン内CLIが実行資格で読む復路を示した。先行の回収と確定直前の資格・run・期待IDの照合を明記した。実ChromiumとSSHの観察結果を追加した。R2の残指摘は0件。

## Tasks

R1 must 1、should 2。被覆検査が読める独立の依存とACの行、確定前後の同期と別接続の観察、旧BのCLI一覧と旧scope拒否それぞれの判定を記した。R2の残指摘は0件。
