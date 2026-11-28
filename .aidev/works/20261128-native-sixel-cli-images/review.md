# レビュー · Sixel画像CLI

## タスク点検ログ

- T2 root静的確認: 新しいLiveSession試験の必須ラスタ属性欠落を発見し、実行前に修正した。対応する1:1ラスタを入力へ追加し再凍結した。独立点検の件数には含めない。
- [must] T2 R1: feed以外の応答overflowでもpoison後に画像保留を回収する。flush_expiredの同期再生エラー、update_contextの色通知エラーがcleanupを迂回する。根拠: crates/terminal/src/live.rs::flush_expired/update_context、events.rs::State::update_context。別コンテキストTerraによるCHECK: findings / FINDINGS: 1。修正と再点検待ち。 [conv:-]

- T2 R2: check_healthyでfeed/flushの早期経路も画像保留を回収し、context通知の失敗も回収。DSR上限と同期/配色通知の具体試験を追加。実TerminalPaneの同grid初回fitを実DOMで観測するfixture/specも追加。再点検CHECK: ok / FINDINGS: 0。実試験は全ソース凍結後に行う。

- T1 root静的確認: 毎DCSの不要Vecをiteratorへ替え、owned新規moduleを整形、受信byte分割からPNGpixel/位置/背景/共有資源までのkernel試験を補った。rootは固定TS/DEC/Chafa資料との照合とfulldiffを直読した。
- T1 R1: 別コンテキストTerraによるDCS routing・2pass予算・背景/geometry・期限・共有PNG/Kitty・source試験の点検、CHECK: ok / FINDINGS: 0。実試験前の静的点検。

- T3 root静的確認: 実CLIのSixel rasterを固定36px/2行とせず実16t/PTY寸法とラスタから計算するよう修正、初回metricの有限待機、操作固有marker/sequence/ACK、budgetの実セル全面色でCSS境界pixelの依存を除いた。確認用ソース全体を直読。
- cross R1: 全taskの接続とT3試験/入口の差分を別コンテキストTerraで点検、CHECK: ok / FINDINGS: 0。root fmt preflightでT2の書式だけが不一致だったため対象2fileのみ整形し、全sourceを再凍結した。ここまでCargo compile/実試験は未実施。

- root実結合R1: SSHの再起動は成功していたが、試験がreaddir順の最後のnonceを最新と誤認した。Webの選択試験は選択後の通常キーで選択解除を起こし、画像前の条件を保証していなかった。生出力はtest-result.mdへ修正前に保存。試験だけを修正し、nonce集合差分と、キー操作後・画像解放前の選択を明示した。
- cross R2: ownerのcfg(test)による無入力回収、新runのnonce集合差分と画面marker、Web/GTKの画像解放前後の選択とfocusを別context Terraで点検。CHECK: ok / FINDINGS: 0。owner追加分の先行read-only点検も同じ担当で指摘0だったが、正式R2はCLI start後の今回差分で実施した。実試験の成功判定とは区別する。

- 実装検証完了: vendor構成実行305、端末71（既存ignoredのfixture別実行1を含む）、server関連8、Web単体735、実DOM5が成功。実CLI Chromium4と実X11 WebKitGTK1も同一製品候補で成功。取消callbackと旧同grid guardを個別に戻した負対照はそれぞれ期待どおり失敗し、sourceのcmp復元と保存正例／同DOM再検証も成功。最終の追加server試験後のcargo fmt checkも成功。正式な外部起動・最終レビューは後工程で行う。

## 最終独立レビュー R1

実装とは別の新規contextのTerra mediumが、d6076065以降の全差分とrequirements/design/architecture、規約、実試験・負対照と固定commit外部起動の記録を点検した。CHECK: ok / FINDINGS: 0、must/should/nitはいずれも0。

2passの構文・確保前予算、DCS取消・期限・poison/EOF、共有Kitty/PNG、contextのmutexとresize世代、実CLI/SSH/GTKの観測、検証入口と文書の範囲を確認。外部原典・固定TSは主担当の直接照合に依拠し、点検側では再調査・重複テストをしていない。Linuxの指定表示先での受入であり、全Sixel仕様・他OS・独立TUI外側出力の受入へ広げない。
