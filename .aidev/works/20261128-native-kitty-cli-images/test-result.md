# 検証記録

## T2 局所検証

`web/src/components/AgentTerminalWindow.vue` の既存 `Client` に画像オプトインを追加した。固定run・所属・失効を保つ契約と実窓スモークの購読paramsを更新した。新しい graphics 単体ケースはクライアントの受け渡しと同run入力を確認するもので、実画素の受け入れはT3で行う。

- `cd web && pnpm exec vitest run tests/client.test.ts tests/protocol.test.ts tests/terminal.test.ts`: 230 passed、exit 0。
- `cd web && pnpm run typecheck`: exit 0。
- `cd web && pnpm exec playwright test --config playwright.inline-paint.config.ts`: 既存描画所有/Blob解放/履歴の4 passed、exit 0。
- `scripts/smoke_desktop_agent_webview.py` のPython AST構文検査: exit 0。実WebKit窓はT3の同一候補から検証する。

初回Playwrightは通常configから画像専用specを指定したため `No tests found`、exit 1。専用configへ訂正した結果は上記のとおり。実装失敗や成功件数に混ぜない。アンカー外のconfig探索は1件。新機能追加であり既存不具合の是正ではないため、旧版Rust全体の負対照buildは実施していない。

コマンド・PTY/session/終了情報を含む生ツール記録: `.git/aidev-notification-fixtures/kitty-ui-t2/tool-results.json`。局所結果を全workの受け入れ完了として扱わない。

## T1 実採取の初回失敗（修正前）

Rust側の単純なKittyケースは通ったが、実Chafa PTY採取の同じ固定unit binaryで失敗した。原ログ `kitty-core-t1/chafa.log`、候補とコマンド詳細は同scratch内の実行記録に保持する。実行入力は `SODA_KITTY_FIXTURE=.git/aidev-notification-fixtures/kitty-cli-primary/kitty-opaque-pty-output.bin`、フィルター `--ignored --exact live::tests::captured_chafa_split_image --nocapture`。

```text

running 1 test

thread 'live::tests::captured_chafa_split_image' (2564156) panicked at crates/terminal/src/live.rs:452:9:
assertion `left == right` failed
  left: None
 right: Some((1, 0, 0))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test live::tests::captured_chafa_split_image ... FAILED

failures:

failures:
    live::tests::captured_chafa_split_image

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 15 filtered out; finished in 0.01s
```

rootは実採取の13 APCを再読し、512Bの10本文が非canonical pad bitsを含むことを確認した。末尾 `/w+f7/P=` は復号後に再符号化すると `/w+f7/M=`。本文の意味を担わない末尾bitをRust標準decoderが拒否していた。原入力と元画像を補正せず、受信rawから画素期待を求める方針は維持する。RFC 4648 §3.5、Chafa 1.14.0の `chafa-base64.c:97–103` と固定base64 crateの設定をrootが直接確認した。詳細は研究記録へ追記する。これはcoding中の失敗であり、test工程の合否・差し戻しを先取りしない。

## T1 実装後の局所検証

- 本体のCargoは既存release targetへ集約し、`--release --locked --offline` を使用。先にソースと試験を固定してroot静的確認、T1独立点検R1を通した。D5の変更差分はR2で再点検し、両方指摘0。
- D5後の固定terminal候補: unit 15、integration 34（live 7/native_engine 7/response_role 5/native_parser 4/render 11）、opaque実Chafa採取1が成功。通常runでignoredだった採取ケースは別に明示実行しており、未実行の成功として数えない。
- scratchの固定依存で実物VTEを参照し、`--no-default-features` のcore/ANSIをcompileした。現行ANSI単体は51成功/既存OSC 6失敗、coreの29成功はその部分集合。7e5c96ccのsourceを別scratchで同依存から実行し、baselineのcore 28/ANSI 50成功に同じ6失敗がある。今回の新規lifecycle 1件は両構成で成功。
- kernelは実物sourceのunitを実行し149成功/既存window_title 1失敗。新Kitty 7件は149内。元の上限32と試験の4096期待が食い違っており、rootが7e5c96ccと定数・push/pop・試験のbyte一致を照合した。baselineのkernel再buildは不要と判断した（実行でのbaseline比較とは区別）。
- 初回のD5前server固定unit候補でownerのEOF正常/poison/無出力10秒回収3件と既存WS/Mux画像3件が成功。最新terminal候補と混同しない。decoder修正後の配布サーバーでの実経路確認はT3に残す。
- `cargo fmt -- --check`、`git diff --check`、decoder復元のcmpはexit 0。初回fmtは新owner試験assertの1箇所だけexit 1で、最小整形後に再確認した。PNG/Base64/VTE/Serde/memchr等のscratch lockは本体の使用versionと一致。

Rustの重複を除いた局所成功は250件とD5前server 6件。VTEのcore/ANSIを重複加算せず、kernel7とterminalの絞込み再実行も二重に数えない。既存7失敗を成功へ置き換えず、このworkで追加したKittyと既存PNG/VT/所有の必要検証の結果と分ける。既存のvendor単体試験の追従課題は `.aidev/backlog/native-terminal-verification.md` に2項目で記録した。

### 修正の正負と証跡

D5前の固定terminal-unitで同じ `captured_chafa_split_image` が赤、D5後の候補で元のopaque採取を変更せず同じ試験が緑。製品decoder1行だけを旧設定に戻したsnapshotと、その後の固定copyへの復元cmpを保存。旧binaryの実行と新sourceのsnapshotは区別し、snapshot取得時に再buildしたと主張しない。新しいdecoderのunitではcanonical/noncanonicalの同rawと不正padding/文字集合の拒否も確認した。

生ログ、compile JSONL、固定binary SHA、source snapshot、lock比較は `.git/aidev-notification-fixtures/kitty-core-t1/`。実コマンド・manifest/固定binary・環境・filter・観測済みexit/sessionは `tool-raw-results.json` に補足し、個別 `.exit` を保存した。取得していなかったnested tool返却のchunk_id/wall_timeは復元不能であり、復元可能な履歴と要約を完全なtool返却JSONとは扱わない。初回metadata等で個別exitが未観測だったものはnullとし数値を補わない。

### 追加で観測した失敗

VTE core実行の末尾（ANSIとbaselineでも同じ失敗名・値）：

```text
test tests::unicode ... ok

failures:

failures:
    tests::exceed_fixed_osc_buffer_size
    tests::exceed_max_buffer_size
    tests::fixed_size_osc_containing_string_terminator
    tests::osc_c0_st_terminated
    tests::osc_containing_string_terminator
    tests::parse_osc_max_params

test result: FAILED. 29 passed; 6 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

```

kernel全unit実行の末尾（タイトル上限の静的一致を別途確認）：

```text

failures:

failures:
    term::tests::window_title

test result: FAILED. 149 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s

```

最初のkernel単体buildは既存test fixtureの `CellExtra` に `inline_image` が無くE0063。そのtest初期化1行だけをD6で追従後compileに成功した。最初のoffline metadataは全platformの未cache依存で失敗し、Linux限定で成功。baseline scratchの初回locked実行もlock生成が必要で失敗し、固定依存を確認してから実行した。これらを製品の実行時不具合や成功件数に混ぜない。

1行の透明採取を2行opaque専用の試験に渡した追加実行は入力条件の誤用で失敗した。原ログ `chafa-alpha-fixed.log` を保持し、この実行から透明画像の採否を推論しない。正しいopaque指定の結果は成功で、透明画像のためだけに製品やテストの期待を改変していない。

T1/T2のログ・実行記録・sourceとbinary checksumの持ち運べる控え: `evidence/t1-t2-verification.tar.gz`（SHAと件数は隣のJSON）。実行ファイルと外部Chafaパッケージは含めず、保存済みscratchの固定候補と区別する。
