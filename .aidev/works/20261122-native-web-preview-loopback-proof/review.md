# 独立点検 · WebプレビューヘルパーのブラウザーPC確認

## 要件

- R1 should。発行と消費で照合する接続・機器・表示先と、違う組で正しい証明を消費しないことを記した。
- R1 should。別Originの実ブラウザーと誤Host等のHTTP拒否の観測を分けた。
- R1 should。locatorの公開値、確認画面のメッセージ、消費への入力を記した。
- R1 should。接続と寿命の上限、停止方法、回収を確認する役を記した。

要件R2の残指摘は0件。

## 設計

- R1 should。生成した証明待受のOriginと認証済みの親Originの利用箇所を分けた。
- R1 should。パディング・非正規の末尾を拒否し、復号した固定長のbytesを定数時間で照合する。
- R1 should。HTTPの8192・8193バイトと接続から5秒の等号に対する条件を記した。
- R1 should。所有を破棄した場合に試験管理役が待受と接続タスクの終了を観測する方法を記した。

- R2 should。正しい証明のまま表示先または親Originだけを差し替える消費試験を指定した。

## 構造設計

- R1 should。管理Originの親、ループバックiframe、証明の消費者を分けて示した。
- R1 should。消費条件に元の組・期限・証明を記し、物理writeと状態確定の順序を固定した。
- R1 should。明示停止が待つ場合と、試験管理役がDrop後の待受完了を観測する方法を分けた。

構造設計R2の残指摘は0件。

## タスク

- R1 should。型が受理・拒否するUUIDとURL、Base64、secretを含まない公開値を明記した。
- R1 should。物理入出力の上限と、書込み直前の失効・全文終了を観測する点を記した。
- R1 should。別親の実ブラウザーの結果、標準入力でのRust照合、外部の物理回収試験を記した。

タスクR2の残指摘は0件。

## タスク点検ログ

### T1

R1の残指摘は0件。プレビューのプロトコル回帰26件が通った。公開値の三項目、正規OriginとUUID、パディングと末尾ビットの拒否、既存EndpointのOrigin判定を確認した。

### T2

- R1 must。親Originに既存の文字種・長さ検査を適用し、URLの正規形との両方を確認する。
- R1 should。実GETのHyper応答を最初の物理writeの手前、または接頭部を書いた直後で止め、失効後は新しいバイトが届かないことを実TCP側で確認する。

R2の残指摘は0件。9件が通過。ちょうど8192バイトは上限でのEOFをHyperのhalf-closeで扱い、応答を許可する。8193バイトでは本文が届かない。物理ソケットの期限と証明期限を各々照合した。

修正箇所だけを戻した各試験の結果。修正を戻したことを `cmp` で確認し、9件を再実行した。

#### origin

```text
   Compiling sodashitsu-preview-helper v0.1.0 (/workspaces/sodashiitsu-rust/crates/preview-helper)
warning: unused import: `helper::origin_text_valid`
  --> crates/preview-helper/src/probe.rs:17:5
   |
17 |     helper::origin_text_valid,
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^
   |
   = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-preview-helper` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-preview-helper --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.62s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-preview-helper/748a5818a6aed9e8/out/sodashitsu_preview_helper-748a5818a6aed9e8)

running 1 test
test probe::tests::binding_only_accepts_a_single_canonical_management_origin ... FAILED

failures:

---- probe::tests::binding_only_accepts_a_single_canonical_management_origin stdout ----

thread 'probe::tests::binding_only_accepts_a_single_canonical_management_origin' (829812) panicked at crates/preview-helper/src/probe/tests.rs:390:9:
assertion failed: Binding::new(OWNER, Route::Local, VIEWER, parent.to_owned()).is_none()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    probe::tests::binding_only_accepts_a_single_canonical_management_origin

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 40 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-preview-helper --lib`
```

#### write

```text
   Compiling sodashitsu-preview-helper v0.1.0 (/workspaces/sodashiitsu-rust/crates/preview-helper)
warning: unused variable: `live`
   --> crates/preview-helper/src/probe.rs:323:13
    |
323 |         let live = this
    |             ^^^^ help: if this is intentional, prefix it with an underscore: `_live`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-preview-helper` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-preview-helper --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.97s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-preview-helper/748a5818a6aed9e8/out/sodashitsu_preview_helper-748a5818a6aed9e8)

running 1 test
test probe::tests::revoking_at_physical_write_does_not_leak_the_buffered_body ... FAILED

failures:

---- probe::tests::revoking_at_physical_write_does_not_leak_the_buffered_body stdout ----

thread 'probe::tests::revoking_at_physical_write_does_not_leak_the_buffered_body' (829989) panicked at crates/preview-helper/src/probe/tests.rs:427:9:
unexpected HTTP bytes after revocation
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    probe::tests::revoking_at_physical_write_does_not_leak_the_buffered_body

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 40 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-preview-helper --lib`
```

#### head

```text
   Compiling sodashitsu-preview-helper v0.1.0 (/workspaces/sodashiitsu-rust/crates/preview-helper)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.79s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-preview-helper/748a5818a6aed9e8/out/sodashitsu_preview_helper-748a5818a6aed9e8)

running 1 test
test probe::tests::both_header_lengths_and_the_read_deadline_are_physically_bounded ... FAILED

failures:

---- probe::tests::both_header_lengths_and_the_read_deadline_are_physically_bounded stdout ----

thread 'probe::tests::both_header_lengths_and_the_read_deadline_are_physically_bounded' (830169) panicked at crates/preview-helper/src/probe/tests.rs:127:9:
assertion `left == right` failed: unexpected status for 8192 request bytes: None
  left: false
 right: true
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    probe::tests::both_header_lengths_and_the_read_deadline_are_physically_bounded

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 40 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-preview-helper --lib`
```

### T3

開発用ビルドで実Chromiumが別親に対するframe-ancestorsの違反と一致するメッセージ0件を観測した。許可した親への1件はRustが一度だけ消費した。同じ取得値は標準入力にだけ渡した。

### 横断点検

- R1 should。Rustの標準出力と標準エラーを試験内で受け、ブラウザーから取得した証明がどちらにも含まれないことを確認する。報告形式を拒否する場合も値を表示しない。

負対照として試験fixtureの標準エラーにだけ同じ証明を出す行を入れて再ビルドした。実Chromiumの試験は失敗し、ログに証明は現れなかった。元のfixtureとの一致を `cmp` で確認し、再ビルドと合格を確認した。

```text
node:internal/modules/run_main:111
    triggerUncaughtException(
    ^

AssertionError [ERR_ASSERTION]: the Rust fixture exposed the proof in process output
    at file:///workspaces/sodashiitsu-rust/web/tests/preview-loopback-proof-browser.mjs:105:3
    at process.processTicksAndRejections (node:internal/process/task_queues:104:5) {
  generatedMessage: false,
  code: 'ERR_ASSERTION',
  actual: false,
  expected: true,
  operator: '==',
  diff: 'simple'
}

Node.js v26.13.1
```

## 最終レビュー R1

- [should] ChromiumはIPv6リテラルをCSPの `frame-ancestors` のHostソースとして扱わない。IPv6リテラルの親を受付すると、同じ親でもブラウザーで証明が得られない。待受の作成前に拒否して手動等の案内を可能にする。 — 根拠: `probe.rs` のBindingとCSP組立て、`probe/tests.rs` のIPv6受理例 [conv:-]

外部のreleaseで `http://[::1]:<port>` の実親ページと実確認待受を起動した。Chromiumは親ページを読み、iframeのloadを観測したが、証明に一致するメッセージは0件。可変URLを除いたChromiumの出力。

```text
Framing '<probe>/' violates the following Content Security Policy directive: "frame-ancestors 'none'". The request has been blocked.
```

独立レビューは自己署名の隔離HTTPS親でも同じCSP拒否を観測した。HTTPとHTTPSの両方をBindingの段階で拒否し、配布外の単体試験でIPv6待受の作成前に止まることを確認した。次は拒否行だけを外した負対照。元のファイルと一致することを `cmp` し、戻したあとで対象10件が通った。

```text
   Compiling sodashitsu-preview-helper v0.1.0 (/workspaces/sodashiitsu-rust/crates/preview-helper)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.83s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-preview-helper/748a5818a6aed9e8/out/sodashitsu_preview_helper-748a5818a6aed9e8)

running 1 test
test probe::tests::ipv6_literal_parent_has_no_representable_frame_ancestor ... FAILED

failures:

---- probe::tests::ipv6_literal_parent_has_no_representable_frame_ancestor stdout ----

thread 'probe::tests::ipv6_literal_parent_has_no_representable_frame_ancestor' (877697) panicked at crates/preview-helper/src/probe/tests.rs:404:9:
assertion failed: Binding::new(OWNER, Route::Local, VIEWER, parent.to_owned()).is_none()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    probe::tests::ipv6_literal_parent_has_no_representable_frame_ancestor

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 42 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-preview-helper --lib`
```

## 最終レビュー R2

最終候補 `96997c4b` の残指摘は0件。HTTPとHTTPSのIPv6リテラル拒否、DNS・IPv4の受理、負対照、配布候補のRust230実行と実Chromium・OpenSSHを確認した。
