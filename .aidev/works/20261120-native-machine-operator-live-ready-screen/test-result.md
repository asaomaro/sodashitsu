# 検証 · 実行中の空の入力欄

## T1 · 現在の画面と前面

観測クレートの37件が成功した。従来の短い入力欄、現行のClaude CodeとCodex、Codexの警告付きと警告なしを実VTで観測した。現行入力欄を残したまま認証・許可・作業中の行を重ねると、Idleは出なかった。Claude Codeの旧入力行と現行フッター、その逆の混成もUnknownになった。前面を離れて戻るケース、実行・観測時刻・画面の上限の試験も通った。

独立したコピーでCodexのdim照合を省くと、通常の同一文字列もIdleになり試験が失敗した。Claude Codeの記号直後の非改行空白を許可しないコピーでは、現行の空の入力欄がUnknownになり失敗した。

## T2 · 実エンジンの空欄とドラフト

現在のClaude CodeとCodexをRust・Node.js両SDKで動かす試作では、四件とも操作元Aの通常ログインで空欄をscreen_idleとして観測できた。同じ対象の公式報告はunreportedだった。実端末に手入力したドラフトを画面で確認すると、同じエンジンの観測はIdleから変わった。実行を保持したまま、モデルへの追加リクエストがないことを観測する試験を組み込んだ。

## 配布用の実行確認 R1

外部worktreeの `b079ae4` を独立targetと専用HOMEで確認した。観測クレート37件とサーバの観測経路50件が通過した。画面専用と既存の実入力をそれぞれClaude CodeとCodexで実行し、実OpenSSHの4系統が通った。画面専用では両SDKの4件について、通常のAログインで同じworkspace・pane・runのIdleとscreen_idle、公式報告unreported、手入力後の非Idleを確認した。手入力したドラフトは最後の確認から2秒間、モデルに送られなかった。従来の実入力では両実エンジンの初回4件とClaude Codeの追加2件も確認した。通常設定52本を復元し、外部worktreeの追跡ファイルは変更なし。 [集計](external-live-ready-screen-r1.json) [生出力](external-live-ready-screen-r1.log)

## T3 · 初回応答の観測と負対照の生出力

同じrunの端末にモデルの応答マーカーが表示されたことを観測してから、空欄の判定と手入力を行った。両実エンジンと両SDKの四組で通過した。開発ホストの24 CPUを使った観測で、Codex本体55、Node起動元11、子2の計68スレッドになり、既存の観測上限64を超えてUnknownだった。画面専用の治具プロセスは使用可能なCPUを最大4にして、既存の有界観測に収まる実行を検証した。製品コードと既存の実入力モードは同じ実行条件を使う。

Codexの装飾検査を外した隔離コピーでは、同じ内容の通常文字がIdleになった。

```text
running 1 test
test detect::tests::current_codex_composer_requires_dimmed_placeholder_and_native_footer ... FAILED

failures:

---- detect::tests::current_codex_composer_requires_dimmed_placeholder_and_native_footer stdout ----

thread 'detect::tests::current_codex_composer_requires_dimmed_placeholder_and_native_footer' (3322875) panicked at crates/agent-observation/src/detect/tests.rs:302:5:
assertion `left == right` failed
  left: ScreenIdle
 right: None
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    detect::tests::current_codex_composer_requires_dimmed_placeholder_and_native_footer

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 36 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-agent-observation --lib`
```

Claude Codeの非改行空白を許可しない隔離コピーでは、空欄がIdleにならなかった。

```text
running 1 test
test detect::tests::current_claude_auto_mode_requires_its_empty_prompt_and_footer_together ... FAILED

failures:

---- detect::tests::current_claude_auto_mode_requires_its_empty_prompt_and_footer_together stdout ----

thread 'detect::tests::current_claude_auto_mode_requires_its_empty_prompt_and_footer_together' (3322906) panicked at crates/agent-observation/src/detect/tests.rs:308:5:
assertion `left == right` failed
  left: None
 right: ScreenIdle
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    detect::tests::current_claude_auto_mode_requires_its_empty_prompt_and_footer_together

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 36 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-agent-observation --lib`
```

コピーの変更を戻し、製品の判定ファイルと `cmp` で照合した。

## 配布用の実行確認 R2

外部worktreeの `2a4753c` で、対象の画面スモークを再実行した。両SDKと両エンジンの四組で、初回応答が同じ端末に表示されてからIdleを確認し、ドラフト入力後にIdleが消えた。R1から製品・依存に差分がなく、R1のRust 87件と既存の実入力回帰はそのまま有効。通常設定52本を復元し、外部worktreeの追跡ファイルは変更なし。 [集計](external-live-ready-screen-r2.json) [生出力](external-live-ready-screen-r2.log)
