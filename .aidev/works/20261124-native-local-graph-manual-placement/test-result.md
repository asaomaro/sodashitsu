# テスト結果 · 連携グラフの手動配置

固定製品コミット `919bc636359ca2be04e17685aff548f463b2327a` で、外部作業ツリーを使って確認した。

## 受け入れ基準

- AC1。現在のペインと改訂だけを受理した。完全UUID、重複、範囲外の値を拒否し、別機器の端末接続は配置の取得・移動とも拒否した。
- AC2。三つの囲いを使い、既存の自動点を含めて離隔が足りる位置に補正した。別の二点を小数位置の共通移動で確定し、無関係な点と相対距離を保持した。通常再起動で二つの通常管理接続から確定値を復元した。
- AC3。生の位置指定で囲いが重なる更新は線が同時に送られていても全件を拒否した。合法の線と位置は同じ改訂で永続化し、CLIでも取得できた。計算・保存中の通常PTY入出力が通った。
- AC4。物理接続が同じ改訂から送った場合は一回だけ確定した。候補計算中の期限切れと、保存受理後の資格失効を分けて確認した。結果不明の保存は次回取得で確定値を回復した。確定前の既知失敗と応答予算超過では未確定の配置を返さなかった。

## 負の対照

自動位置を候補の基準から除いた場合と、生の位置指定の重なり条件を無効にした場合を個別に確認した。各変更はテストで検出され、ソースを復元して固定版と一致することを確認した。

```text
test graph_links::tests::direct_movement_rejects_the_whole_mixed_update_when_any_frame_pair_increases ... FAILED
 right: Err(FrameOverlap)
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 79 filtered out; finished in 0.00s
test graph_links::tests::corrected_movement_uses_automatic_positions_and_stores_only_the_selected_panes_as_manual ... FAILED
  left: Point { x: 40.0, y: -100.0 }
 right: Point { x: 40.0, y: -260.0 }
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 79 filtered out; finished in 0.00s
```

## 固定配布版の起動と検証

ドメイン80件、通常管理WebSocket50件、端末接続の権限1件、配布バイナリ6場面の計137件が通過した。このラウンドの固定版で失敗・スキップは発生しなかった。

```text
ok graph manual placement: direct rejection, corrected movement, fractional spacing, two sockets and PTY
ok graph manual placement: restart restores exact manual and automatic positions
ok graph arrangement: two management connections, current panes, saved positions, PTY input and CLI
ok graph arrangement: restart retains automatic coordinates and frames without advancing revision
ok graph positions: independent sockets, exact bounds, conflict, stopped pane, deleted pane, ordinary CLI
ok graph positions: restart keeps the exact fractional coordinates and excludes cleared and closed panes
a6dc9aba4813f076a39dfc1cc3ad9f48083a7d7310faa1c968e5c849362b5ad5  /workspaces/sodashiitsu-rust/target/release/soda
96378700a0f7bfafe84ab4743af320d1993df2f326d8efc9e664f92a10e6290c  /workspaces/sodashiitsu-rust/target/release/sodactl
smoke: pass (exit 0)
```

同じ固定配布版で、既存のChromium 3場面も通過した。停止中と稼働中の選択、古い応答と再取得、拡大の解除とログアウトを確認した。

## ラウンド2 · 独立レビューの修正

修正後の固定製品コミット `b0d780389db726571ee835e41c68714789b3ccd8` で、外部の別作業ツリーから再ビルドした。要求順の補正、補完と手動移動の単一改訂、手動移動が空けた場所、64件を一回で送る通常管理接続が通過した。初回の手動移動を先に行い、別接続と通常再起動から同じ確定座標を取得した。

修正前の固定候補に同じテストを追加した際の失敗出力。

```text
test graph_links::tests::corrected_movement_uses_the_first_existing_point_in_request_order ... FAILED
test graph_links::tests::corrected_movement_finishes_initial_arrangement_in_the_same_revision ... FAILED
test graph_links::tests::corrected_movement_fills_space_opened_by_the_move_in_the_same_revision ... FAILED
expected a graph test message, received Some(Ok(Close(Some(CloseFrame { code: Policy, reason: Utf8Bytes(b"closed") }))))
    assert saved["revision"] == 1 and not saved["unplaced"]
AssertionError
```

ドメイン83件、通常管理WebSocket51件、端末接続の権限1件、配布版7場面の計142件。固定版に失敗・スキップは発生しなかった。

```text
ok graph manual placement: direct rejection, corrected movement, fractional spacing, two sockets and PTY
ok graph manual placement: restart restores exact manual and automatic positions
ok graph manual placement: one revision completes initial positions and survives a second reader and restart
ok graph arrangement: two management connections, current panes, saved positions, PTY input and CLI
ok graph arrangement: restart retains automatic coordinates and frames without advancing revision
ok graph positions: independent sockets, exact bounds, conflict, stopped pane, deleted pane, ordinary CLI
ok graph positions: restart keeps the exact fractional coordinates and excludes cleared and closed panes
8fbf1331a624fbbb520762a1f3066227d2adc09368bb28033523543d7bb07228  /workspaces/sodashiitsu-rust/target/release/soda
15899e27427d2e8cbc90dbb7f88b8578e6226fdabe1c68fca2c2f19228380628  /workspaces/sodashiitsu-rust/target/release/sodactl
smoke: pass (exit 0)
```

修正後の固定配布版でも既存Chromiumの3場面が通過した。
