# 検証記録：通常TUIの連携グラフ

## 現在の状態

T1の実装・関連試験・独立点検を完了。T2ライブ窓の実装・関連試験・独立点検を完了。T3編集・追加は未完了で、現時点の画面ではその入口を無効表示している。T4の通常binary実TTY・Vue/CLI/SSH・負対照・正式smoke、crossと独立最終レビューはまだ実施していない。work全体と台帳のグラフ利用経路は未受入。

## T1 backend中間候補

- author版：1849 inputs、manifest `c7e665c04a01b146c240afb189f71a5e980f1bd6036676b2c0167415b979ab1b`。
- root `cargo fmt`：exit0、5.797秒。 [実行記録](evidence/t1-backend-format-v1.json)。--allは使用していない。
- 整形後：1849 inputs、manifest `ecf3829b2b417f48a84faf2e60971d066fbd8b1fd5225dd1de5709d207b36610`。
- `cargo fmt -- --check`：exit0、20.007秒。[記録](evidence/t1-backend-fmt-check-v1.json)。
- `cargo test --release --locked -p sodashitsu-protocol -p sodashitsu-domain -p sodashitsu-server --features sodashitsu-protocol/json --lib graph`：exit101、520.687秒。domain90/90、protocol3/3、server120/122通過（並列実行）。[記録](evidence/t1-backend-tests-v1.json)・[生ログ](evidence/t1-backend-tests-v1.log)。失敗は既存の `graph_approval_waiting_for_a_working_target_is_cancelled_by_source_resolution`（期待resolvedに対しsource_changed）と `graph_manual_placement_accepts_all_sixty_four_current_panes_on_one_socket`（arrangementがunavailable）。コンパイルは成功した。
- ソース不変更・同じserver試験binaryで上記2件だけを直列で実行：2/2通過、7.694秒。[記録](evidence/t1-backend-failure-isolation-v1.json)・[生ログ](evidence/t1-backend-failure-isolation-v1.log)。関連試験のunique件数は215件で、初回213通過/2失敗→失敗2件の単独通過。初回全体通過とは記録せず、並列時の競合の可能性を最終結合検証に引き継ぐ。旧版負対照の代わりにはしない。
- fmt後の1849 inputsを試験後も再照合し、不変を確認した。TUIの未接続layout/freshness部品はまだmod宣言されず、この試験で検証した扱いにしない。

試験中は全source authorを停止し、product sourceを変更していない。実行終了・source不変確認後、同じT1のTUI結線を再開する。既存のrelease targetを再利用する。コンパイル・setup失敗を負対照にせず、通常binaryの旧実identity失敗と同じ保存済み修正版再通過はT4で行う。

## T1 canvas候補v1

- 全author停止。整形後1850 inputs、manifest `39f537377b28f1def1b8390d937ed6bcf7cbfd6b6ea099f0d4107b11ec62fd14`。試験終了後source不変を再照合した。
- `cargo fmt` exit0、7.302秒。`cargo fmt -- --check` exit0、8.361秒。
- `cargo test --release --locked -p sodashitsu-tui --lib`：exit0、66.334秒、**296/296通過**。 [記録](evidence/t1-canvas-tui-tests-v1.json)・[生ログ](evidence/t1-canvas-tui-tests-v1.log)。通常バイナリ実TTYの受入ではない。
- 独立T1点検R1で、左側宛先への線がノード内部を横断し矢印が切り離される問題を指摘。修正後は影響する描画試験と未実行のserver送出検査を確認する。

## T1修正候補v2

- author停止、root整形後1850 inputs、manifest `9886960ccff83ec6e636d82732b99c62f789572b60b20e937f3a0f3397cd34c6`。
- `cargo fmt` exit0、5.040秒。`cargo fmt -- --check` exit0、10.949秒。
- `cargo test --release --locked -p sodashitsu-tui --lib graph`：exit0、49.617秒、26/26通過。[記録](evidence/t1-canvas-tui-tests-v2.json)・[生ログ](evidence/t1-canvas-tui-tests-v2.log)。左右の接続端・ノード描画後のfork/線、child0/256+、App、拡張キーの入口とタグを含む。全体296件通過から新規3件が加わり、TUIのunique通過は299件。
- 独立T1再点検R2は指摘0。サーバー送出検査変更後の `--lib graph_screen -- --test-threads=1` は実行中。T1完了check/commitはまだ行わない。通常binaryによる実TTY受入はT4で行う。

### T1確定結果

- server `--lib graph_screen -- --test-threads=1`：exit0、427.890秒（リリースビルドを含む）、2/2通過。[記録](evidence/t1-canvas-server-tests-v2.json)・[生ログ](evidence/t1-canvas-server-tests-v2.log)。閉じた送出型・parameterなし・knownzeroと物理grant失効後の公開停止を確認。
- 実行後の1850 inputsを再照合し、上記v2 manifestから不変。
- T1はTUI299件＋backend215件＝514のunique関連ケースを確認した。backend初回2失敗と同一binary単独通過の履歴は上記の通り残す。新しい送出検査を通る2件は修正後も再通過した。単一の514件連続実行が通ったという意味にはしない。
- 独立T1点検R1の1件を修正し、R2は0件。元タブ消失・窓の実入力先などの通常binary受入はT4へ引き継ぐ。

## T2ライブ窓候補v1

- author停止、root整形後1851 inputs、manifest `f55b0880b0237f22897e2f6500b1e85fccea471a6351803a547b1a9d72c1944c`。全実行終了後にsourceの不変を確認。
- `cargo fmt` exit0、5.480秒。`cargo fmt -- --check` exit0、5.947秒。
- `cargo test --release --locked -p sodashitsu-tui --lib`：exit0、56.759秒、303/303通過。[記録](evidence/t2-window-tui-tests-v1.json)・[生ログ](evidence/t2-window-tui-tests-v1.log)。通常CRと修飾窓操作、legacy代替、同一batch・分割paste、window領域のhistory座標、描画世代/target/buffer/寸法の遅延所有と送信済み押下の照合を含む。
- server差分なしのためbackend試験を繰り返さない。T2 taskcheckR1実施中。実TTY・画像/clipboard・同PIDはT4で確認し、この単体試験だけで受入にしない。

### T2修正候補v2・確定結果

- 窓戻り直後にlayout/epochを失効させ、外側loopの最新size取得へ戻す。全author停止、1851 inputs、manifest `cd20e60c965e143b9e2b52ea8d6b57ddb55ad4816dca615904e567b842ce3e5e`。実行後source不変を確認。
- `cargo fmt` exit0、5.286秒、`cargo fmt -- --check` exit0、5.924秒。
- `cargo test --release --locked -p sodashitsu-tui --lib graph`：exit0、48.281秒、30/30通過。[記録](evidence/t2-window-tui-tests-v2.json)・[生ログ](evidence/t2-window-tui-tests-v2.log)。v1全体303件から新規なし、TUI uniqueは303件。
- 独立T2点検R1の1件を修正、R2指摘0。窓resize→close直後の最新graph描画・mouse hitを含む実TTY操作はT4で観測する。描画中リサイズ・資格/transport・画像/clipboardは単体試験だけで受入にしない。
