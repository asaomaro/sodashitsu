# テスト結果 · Linux端末版で選択ペインを拡大・復帰する

## 固定候補での検証

- AC1 合格。引数なしの `soda` から右ペインを選び、実TTYで右だけの描画と、もう一度押した後の全枠を確認した。元の分割と両runが同じで、選択先も保持した。
- AC2 合格。拡大中と復帰中にそれぞれ外側の出力を止め、キーと貼り付けを送った。再描画まで両方の実PTYで受信なし。再描画後の入力は同じ選択runへ届いた。私有HTTPの試験で、古い分割比・ズーム・runの要求を拒否して最新状態を保持した。
- AC3 合格。明示ペイン・タブは同じrunの入力を続けた。 `soda --state-dir ABS` の描画途中で選択したペインを削除し、別の実行の継続と外側の端末属性を確認した。サーバー停止中にも入力・拡大を再送せず外側端末を復元した。

固定候補 `4e04da90` を独立したdetached worktreeでビルドし、aidev smoke 8コマンドに合格した。Rust78件、実端末40観測。内訳は拡大5、タブ移動6、ワークスペース7、引数なし起動8、複数ペイン再接続14。フォーマットと差分検査も合格。実行記録 `/tmp/soda-native-tui-zoom-fixed-4e04da90.log`。

## 修正前の対照

同じ候補から無修飾 `z` の拡張キー許可だけを一時的に外した。CSI uまたはmodifyOtherKeysの無修飾の `z` をローカル操作に結線できず、追加した単体試験が失敗した。許可を戻し、ファイル一致を確認した後に固定候補の検証を実行した。

```
   Compiling sodashitsu-tui v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/tui)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 5.12s
     Running unittests src/lib.rs (/workspaces/sodashiitsu-rust/target/debug/build/sodashitsu-tui/25d2b46a2d668063/out/sodashitsu_tui-25d2b46a2d668063)

running 1 test
test interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord ... FAILED

failures:

---- interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord stdout ----

thread 'interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord' (976694) panicked at crates/tui/src/interactive.rs:388:13:
assertion failed: matches!(input.read(chord), Some(LocalAction::Zoom))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 70 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```
