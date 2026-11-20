# 検証 · 条件と添付データを持つペイン質問

## T1 条件判定の負対照

任意のテキストの空文字をRustが条件に採用する状態で、共有fixtureを追加して実行した。省略と同じ可視状態を要求する検査が失敗した。

```text
   Compiling sodashitsu-protocol v0.1.0 (/workspaces/sodashiitsu-rust/crates/protocol)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.84s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-protocol/c5ee0879644719d0/out/sodashitsu_protocol-c5ee0879644719d0)

running 1 test
test pane_question::tests::conditions_follow_the_definition_order_and_only_use_accepted_answers ... FAILED

failures:

---- pane_question::tests::conditions_follow_the_definition_order_and_only_use_accepted_answers stdout ----

thread 'pane_question::tests::conditions_follow_the_definition_order_and_only_use_accepted_answers' (304687) panicked at crates/protocol/src/pane_question/tests.rs:58:13:
assertion failed: form.answer_outcome(explicit.clone()).is_ok()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    pane_question::tests::conditions_follow_the_definition_order_and_only_use_accepted_answers

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 50 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-protocol --lib`
```

## T1 結果

- `cargo test --offline --locked -p sodashitsu-protocol --features json pane_question` は12件成功した。
- Vueの質問単体試験は9件成功し、型検査と配布ビルドが完了した。
- ビルドした `soda` と `sodactl` で、実CLIとChromiumの質問8件が成功した。条件付きの試験は無効定義2種、下書きの復帰、欄が消える際のフォーカス、画面を閉じる場合の保留、必須欄不足と隠れた欄を含む直接回答の拒否、最後の有効回答を確認した。試験の中継が送信フレームを書き換える直前にVueの送信値を記録し、書き換え後はサーバーのエラーフレームを照合した。

## T2 コードプレビューの負対照

実CLIから送った長い差分を使い、Tab移動後の本文の維持と、色付け要素数の上限を個別に修正前のChromiumで試した。

```text
  1) tests/pane-questions.spec.ts:222:1 › choice groups and code previews preserve literal text and the actual CLI answer

    Error: expect(received).toBe(expected) // Object.is equality

    Expected: 36000
    Received: 38

    Call Log:
    - Timeout 8000ms exceeded while waiting on the predicate
```

```text
  1) tests/pane-questions.spec.ts:222:1 › choice groups and code previews preserve literal text and the actual CLI answer

    Error: expect(received).toBeLessThanOrEqual(expected)

    Expected: <= 256
    Received:    12001

    Call Log:
    - Timeout 8000ms exceeded while waiting on the predicate
```

フォーカス移動修正後の実ブラウザー確認で、横のコード枠の高さが切り替わる際に、押下位置からボタンが動くことを確認した。

```text
    Error: locator.check: Clicking the checkbox did not change its state
    Call log:
      - waiting for getByRole('dialog', { name: 'ペインからの質問' }).getByRole('radio', { name: '差分' })
        - locator resolved to <input name="v-0" type="radio" data-v-0adf2a10=""/>
        - attempting click action
        - waiting for element to be visible, enabled and stable
        - element is visible, enabled and stable
        - scrolling into view if needed
        - done scrolling
        - performing click action
        - click action done
        - waiting for scheduled navigations to finish
        - navigations have finished
```

## T2 結果

- Rustの質問プロトコル15件とVueの質問単体試験10件が成功した。型検査と配布ビルドも成功した。
- 実CLIとChromiumの9件が成功した。48KiBを超えるコード付き定義の配信と確定、差分の文字・行装飾、インラインと横枠、候補から横枠へのTab移動後の全文、最大256要素、短い候補へのクリックを照合した。
- 発信元のファイルパスやURLを保持する入力用構造から、公開フォームの型を分離した。添付の公開は以降の配信タスクで接続する。

## T3 媒体の型と重複の負対照

```text
failures:

---- runtime::questions::media::tests::fixed_signatures_mime_aliases_and_extensions_agree stdout ----

thread 'runtime::questions::media::tests::fixed_signatures_mime_aliases_and_extensions_agree' (357642) panicked at crates/server/src/runtime/questions/media/tests.rs:107:9:
assertion failed: image_or_audio(nonmedia).is_none()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::questions::media::tests::repeated_image_between_choice_and_view_uses_one_snapshot_at_the_question_cap stdout ----

thread 'runtime::questions::media::tests::repeated_image_between_choice_and_view_uses_one_snapshot_at_the_question_cap' (357646) panicked at crates/server/src/runtime/questions/media/tests.rs:147:10:
called `Result::unwrap()` on an `Err` value: InvalidInput


failures:
    runtime::questions::media::tests::fixed_signatures_mime_aliases_and_extensions_agree
    runtime::questions::media::tests::repeated_image_between_choice_and_view_uses_one_snapshot_at_the_question_cap

test result: FAILED. 5 passed; 2 failed; 0 ignored; 0 measured; 912 filtered out; finished in 0.04s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T3 結果

- `cargo test --offline --locked -p sodashitsu-server --lib runtime::questions::media` は7件成功した。対応する先頭バイト、MIMEの別名、開いたfd、FIFOとデバイスの拒否、1媒体8MiB・1質問24MiB・全体128MiBの境界を確認した。
- 取得処理を開いたfdで止め、呼出元を取り消した。実処理が止まるまで同じペイン枠と容量を再利用できず、回収後には同じ量を確保できた。準備の所有を解いても分割処理相当の媒体参照が残る間は、全体の容量が返らないことも確認した。

## T4 URL検査の負対照

```text
failures:

---- runtime::questions::media::remote::tests::rejects_nonpublic_or_mixed_addresses_and_parses_urls_conservatively stdout ----

thread 'runtime::questions::media::remote::tests::rejects_nonpublic_or_mixed_addresses_and_parses_urls_conservatively' (374653) panicked at crates/server/src/runtime/questions/media/remote/tests.rs:197:9:
https:///@example.invalid
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::questions::media::remote::tests::rejects_nonpublic_or_mixed_addresses_and_parses_urls_conservatively

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 923 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T4 結果

- 発信元の媒体試験13件が成功した。隔離した実TLSで検査済みアドレスの引渡し、元ホストのSNIと証明書照合、資格付きヘッダーの不在、リダイレクトでの再解決と拒否を観測した。
- 実TLSから8MiBちょうど、Content-Lengthでの超過、分割データでの超過を送り、成功と失敗のそれぞれで予約が回収された。受信途中を取り消し、TLSの相手が切断を観測してから同じ容量で予約できることも確認した。

## T5 実CLIと実WSの負対照

相対パスから親成分を取り除く状態では、同じ場所を指す絶対パスと異なる媒体が描画された。

```text
    Error: expect(received).toBe(expected) // Object.is equality

    Expected: 7
    Received: 2

    Call Log:
    - Timeout 8000ms exceeded while waiting on the predicate

```

分割フレームの送信直前の `with_current` だけを外すと、閉じた質問の接続に拒否の代わりに分割の成功応答が届いた。

```text
failures:

---- runtime::panes::hub::topology::tests::reports::pane_question_ws::media_read_is_current_and_its_references_keep_capacity_until_the_final_drop stdout ----

thread 'runtime::panes::hub::topology::tests::reports::pane_question_ws::media_read_is_current_and_its_references_keep_capacity_until_the_final_drop' (418162) panicked at crates/server/src/runtime/panes/tests/pane_question_ws.rs:221:5:
assertion `left == right` failed
  left: Null
 right: "not_found"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::pane_question_ws::media_read_is_current_and_its_references_keep_capacity_until_the_final_drop

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 925 filtered out; finished in 0.08s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T5 結果

- Rustの質問プロトコル15件、サーバーの質問関連33件、Vueの質問単体17件が成功した。実Unix/WS、A/Bの中継、分割と同じIDへの相関、未登録と質問失効、元runの照合、送信直前の容量保持を観測した。
- ビルドした実CLI・サーバーとChromiumの12件が成功した。相対ファイル、インラインと横枠の画像、音声の再生と停止、提供元へのブラウザー要求の不在、分割照合、閉じた後の遅延応答でBlob URLを作らないこと、再表示の新しいBlobを確認した。

## T6 Chromiumの負対照

HTML枠の初期化時にWebRTCの生成を停止する前は、同じChromium試験で以下の差を観測した。

```text
Expected: "parent:blocked cookie:blocked top:blocked webrtc:blocked popup:blocked fetch:blocked"
Received: "parent:blocked cookie:blocked top:blocked webrtc:open popup:blocked fetch:blocked"
```

二回目のloadで元のポートを照合する前は、実際に別文書への要求を出した後も、枠を閉じて移動を知らせる観測が失敗した。

```text
Error: expect(locator).toBeVisible() failed
Locator: getByRole('dialog', { name: 'ペインからの質問' }).getByText('成果物の画面が移動しました。')
Expected: visible
Timeout: 8000ms
Error: element(s) not found
```

## T6 結果

- Vue型検査と配布ビルド、および実CLIとChromiumの16件が成功した。Markdownの文字とMermaidの実SVG、型別タブ、モバイル幅、キーボード、HTMLの枠内実行、WebRTCと外部資源の拒否を確認した。
- 枠を別の文書に移動すると本文の送信は一回で止まり、親の質問は保留された。同一オリジンの実要求にCookieとRefererは含まれず、別オリジンへの移動は `frame-src` で拒否された。
- `sha256sum` で同梱したMarkedとMermaidが `SOURCE.json` の記録と一致した。Mermaid配布元の空白も保持する。
- Rustの配布資産・CSPの試験5件が成功した。

## T7 結果

- 隔離したAと実SSHのBを使うChromium試験が成功した。BにだけあるPNGを2分割で受け取り、WAVとMarkdownを表示し、元のCLIに結果を返した。Aの登録済みWSから同じ質問・run・媒体の組を指定すると `not_found` が返り、本文は返らなかった。実SSH切断後は古いBlobを画像として読み込めず、現在の質問は取得し直した画像とMarkdownを表示した。
- ローカルとSSHのChromiumでTabで音声コントロールへ移動し、Spaceで再生位置が進み、もう一度押すと停止した。どちらの操作でも質問は保留された。
- 実Unix・WSの容量試験は、8MiBちょうどの添付を回答、取消、期限、CLI切断、元run停止で閉じた。各終端で同じ量の容量が戻り、以前の質問からの分割読み込みは拒否された。最後の元run停止の前まで同じ上限で再受付を確認した。

## 受け入れ基準ごとの判定根拠

| 基準 | 観測 |
| --- | --- |
| AC1 | 定義の両側で同じ条件例を使う。実CLIで無効定義を拒否し、Chromiumの下書き復帰と不要欄の除外、実WSの直接回答拒否、有効なCLI結果を確認した。 |
| AC2 | ローカルと実SSHで画像・音声を再生し、サイズ、送信分割、形式、インライン・横枠、画像警告があっても回答できることを確認した。制御したDNSと実TLSで宛先固定、認証ヘッダーの不在、リダイレクト、容量上限と取消を確認した。 |
| AC3 | Chromiumで文字・画像・Markdown・Mermaid・HTMLの描画、外部要求とフォームの拒否、親画面の資格と確定の分離を確認した。別文書には本文を渡さず、同一サービスへの文書移動はCookieとRefererを送らなかった。狭い画面でフォームと成果物が縦に並んだ。 |
| AC4 | ローカル実Unix、A/Bの実SSHと実WSで同じ質問・run・媒体を照合した。接続切替後の旧Blob、別サーバー・未登録・古い質問の取得を拒否した。公開した媒体の全終了経路、開いたファイルの取得中断と外部画像の部分受信中断で、容量が戻る時点を確認した。 |
| AC-I1 | 条件を再表示したときの下書き、画面を閉じて開き直したときの初期値、元CLIで質問が保留されることを確認した。 |
| AC-I2 | 画面の確定と取消がCLIへ届き、再生や成果物からは確定のWS送信を出さないことを確認した。 |
| AC-I3 | Tab、Space、左右・Home・End、成果物内のEscと親フォームへのキー移動を実入力した。音声の再生位置と停止、タブ選択と復帰を確認した。 |
| AC-I4 | 最初の見出し、条件で消えた欄のフォーカス、成果物タブと質問を閉じた後の端末フォーカスを確認した。 |
| AC-I5 | フォームと成果物のキー・ホイール操作が端末へ流れず、767px幅で成果物を操作して回答できることを確認した。 |

## 配布候補で実行したもの

- `63b636d4` の別作業ツリーで `aidev smoke` の8コマンドが成功した。Rustプロトコル68件、サーバー単体919件と統合7件、Vue単体540件、ローカルChromium 16件と実SSHのChromium 1件が通過した。Vueの配布JS/CSSは再ビルド後も追跡ファイルと一致した。
- `cargo test --offline --locked -p sodactl` の98件と `cargo fmt -- --check` が成功した。
- `7a5ef082` の別作業ツリーで、追試した767px幅、フォームと成果物のホイール、キーボードからの実回答が成功した。`63b636d4` とRustソース・ロック・Vueソース・配布資産が同一であることをGit差分で確認した。

## 失敗の証跡

配布候補の試験では失敗が発生していない。修正前の失敗は上の各タスクの負対照に記録した。

## 起動確認（smoke）

既存の `--pane-questions-web` が同じ `sodactl ask` とローカルChromiumを起動する。今回の起動確認はこのコマンドと実SSH経路を隔離先の同じ配布候補で実行した。以下は生出力の実行行と結果。

```text
smoke: 20261120-native-pane-question-rich-content
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && pnpm --dir web build
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && pnpm --dir web test
 Test Files  36 passed (36)
      Tests  540 passed (540)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-protocol --features json
test result: ok. 54 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-server --lib --test runtime -- --test-threads=4
test result: ok. 919 passed; 0 failed; 8 ignored; 0 measured; 0 filtered out; finished in 213.77s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo build --release --offline --locked -p sodashitsu-server --bin soda -p sodactl --bin sodactl
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && SODA_SERVER_BIN=/tmp/soda-native-live-external-omw5fkrr/worktree/target/release/soda SODA_TEST_SODACTL_BIN=/tmp/soda-native-live-external-omw5fkrr/worktree/target/release/sodactl pnpm --dir web exec playwright test --config playwright.pane-questions.config.ts
  16 passed (40.6s)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && SODA_SERVER_BIN=/tmp/soda-native-live-external-omw5fkrr/worktree/target/release/soda SODA_TEST_SODACTL_BIN=/tmp/soda-native-live-external-omw5fkrr/worktree/target/release/sodactl pnpm --dir web exec playwright test --config playwright.machine.config.ts machine-pane-questions.spec.ts
  1 passed (42.2s)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && git diff --exit-code -- web/dist/assets
smoke: pass (exit 0, 8 本)
```

## 未検証の穴

- サーバー単体の8件は既存の除外。開発用SDK・Nodeおよび別の作業先のCLI公開を対象とする。
- ブラウザーの受け入れはLinuxのChromiumで行い、実試聴にはWAVを使った。ほかの対応音声形式はサーバーの形式検査を実行した。
