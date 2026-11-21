# テスト結果 · 許可済みWebプレビューのHTTP転送

## 実行したもの

| 検証 | 結果 |
| --- | --- |
| 最終の配布用コミット `9f9116a2` の別作業ツリー | Rust 86件、Vueクライアント80件、実OpenSSHと起動コマンド6本が通過 |
| 配布用コミット `10c9feba` の別作業ツリー | Rust 84件、Vueクライアント80件、実OpenSSHと起動コマンド6本が通過 |
| `cargo test --locked --offline -p sodashitsu-protocol --features json web_preview` | 15件通過 |
| `cargo test --locked --offline -p sodashitsu-server --lib preview_http_ -- --test-threads=4` | 6件通過 |
| 最終コミット `9f9116a2` のサーバー全単体試験 | 1,050件通過、失敗0件、専用ハーネス等14件は既定どおり除外 |
| サーバー全単体試験、パス修正前の実装 `cc988f1c` と隔離フィクスチャ | 1,048件通過、失敗0件、専用ハーネス等14件は既定どおり除外 |
| 先行配布用コミット `c93e4c4b` の別作業ツリー | プロトコル15件、プレビュー46件、認証23件、Vueクライアント80件、実OpenSSHと起動コマンド6本が通過 |

## 受け入れ基準ごとの判定

- AC1 · 実PTYから登録された隔離アプリで、POSTのパス、本文、指定のテストヘッダー、登録ポートを用いたHostを確認した。未準備、別WebSocket、旧ID、サーバー管理ポート、上流ホスト欄を拒否する。生の山括弧を開始で拒否し、同じアプリにパーセント表現の有効な要求を通す。管理listenポートはペイン内の実CLIで拒否し、正常アプリと監視用の別ポートには拒否操作で接続しないことを確認した。
- AC2 · POSTの全入力が終わる前のSSEと、受理後も同じストリームでの応答を実TCPで確認した。32KiB書込みと1バイト超過、総量と枠の等号、無操作期限、ホップ単位ヘッダーとLocation、EOFの後の枠の再利用を照合した。不正なConnection応答の拒否と、認証保存中の無通信上流ソケットのEOFも観測した。24枠を実ソケットで埋め、25件目の拒否、取消のEOFと旧ID拒否、枠再利用を確認した。25ms間隔で読取りを続け、無通信の上流が30秒で閉じることを実配布用サーバーで確認した。
- AC3 · Bの実アプリが送った本文を返すWSを、実OpenSSHの物理書込み直前で保留した。4秒の要求期限前の切断で旧本文は届かず、元の上流TCPも閉じた。再接続後は記録した旧依頼・ストリームIDが拒否され、新しい転送が成功した。Aは受理前に開いた同じストリームを依頼元終了後とB切断後に読み、同じペイン・run・端末WSで切断前後の別々の出力を得た。通常WSでも候補更新・表示撤回・ヘルパー終了のそれぞれで、旧応答の未着、実TCPのEOF、枠の返却を確認した。

## 失敗の証跡

認証保存が止まっている間の失効通知と、不正なConnection値の拒否を外した負の対照。

```text
$ cargo test --locked --offline -p sodashitsu-server --lib preview_http_ -- --test-threads=2
assertion failed: matches!(response_headers(response.clone(), origin, 5173),
    Err(Failure::Unavailable))
idle upstream was retained while saving logout: Elapsed(())
test result: FAILED. 2 passed; 2 failed; 0 ignored; 0 measured; 1056 filtered out; finished in 3.13s
```

初回WSサイズ判定の修正前。実WSが切断フレームを返し、書込み応答が届かなかった。

```text
$ cargo test --locked --offline -p sodashitsu-server --lib preview_http_ -- --test-threads=4
test runtime::panes::hub::topology::tests::reports::preview_http_ws::preview_http_ws_serves_full_writes_and_fences_a_queued_body_per_authority ... FAILED
called `Result::unwrap()` on an `Err` value: Error("expected value", line: 1, column: 1)
test result: FAILED. 5 passed; 1 failed; 0 ignored; 0 measured; 1056 filtered out; finished in 0.39s
```

パス修正前の型検査と実OpenSSHで、`/<` の開始が成功することを観測した。

```text
$ cargo test --locked --offline -p sodashitsu-protocol --features json preview_http_begin_requires_its_exact_helper_and_origin_relative_request
route "/<"
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 95 filtered out; finished in 0.00s
$ python3 scripts/smoke_web_preview_http.py target/release/soda target/release/sodactl target/debug/build/sodashitsu-server/7812f4c7a6863fc2/out/sodashitsu_server-7812f4c7a6863fc2
AssertionError: {'id': 119, 'result': {'stream_id': 'acd15590-c0c5-4cef-9919-6a5ae905788b'}}
```

初期の実SSHフィクスチャは端末の最後の行の改行を待ってタイムアウトし、別試行では物理切断確認の期限に達した。行単位の端末出力と、切断するSSH接続を最初のB scope作成時に捕捉するよう修正した。修正後は同じ構成で3回通過した。

レビュー修正前の配布用Aでは、本文ゼロの正常な終端が `unavailable` になった。本文を1バイトにした負の対照でも通常WSの共通回数制限で、固定版と同じ周期の読み直しが切断された。

```text
$ python3 scripts/smoke_web_preview_http.py <release-soda> <release-sodactl> <test-backend>
AssertionError: {'error': {'code': 'unavailable'}, 'id': 146}
$ python3 /tmp/soda-native-preview-http-old-rate.py <release-soda> <release-sodactl> <test-backend>
    opcode,data=self.frame();assert opcode==1
                                    ^^^^^^^^^
AssertionError
```

## 起動確認

配布用コミット `10c9feba` を別作業ツリーへチェックアウトし、`aidev smoke` で6本を実行した。起動確認の設定は自動で復元され、配布側の追跡ファイルに変更が残っていないことを確認した。

```text
$ aidev smoke 20261121-native-web-preview-http-streams
HEAD is now at 10c9feba fix(preview): reject invalid upstream paths before allocating HTTP streams
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 81 filtered out; finished in 0.00s
test result: ok. 46 passed; 0 failed; 1 ignored; 0 measured; 1015 filtered out; finished in 2.40s
ok preview HTTP OpenSSH: maximum write, old body quarantined, old IDs rejected, A stream and PTY survive
test result: ok. 23 passed; 0 failed; 0 ignored; 0 measured; 1039 filtered out; finished in 0.02s
ok preview OpenSSH: separate A/B candidates, no app connection, both physical cut phases
ok preview restart: previous run and candidate refused, fresh registration accepted
      Tests  80 passed (80)
smoke: pass (exit 0, 6 本)
```

独立レビューの修正を含む最終コミットでも同じ隔離作業ツリーで実行した。

```text
$ aidev smoke 20261121-native-web-preview-http-streams
HEAD is now at 9f9116a2 test(preview): check bounded polling with the existing capacity response
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 81 filtered out; finished in 0.00s
test result: ok. 48 passed; 0 failed; 1 ignored; 0 measured; 1015 filtered out; finished in 2.74s
ok preview HTTP idle: 25ms helper polling survives but a silent upstream closes
ok preview HTTP OpenSSH: maximum write, old body quarantined, old IDs rejected, A stream and PTY survive
test result: ok. 23 passed; 0 failed; 0 ignored; 0 measured; 1041 filtered out; finished in 0.04s
ok preview OpenSSH: separate A/B candidates, no app connection, both physical cut phases
ok preview restart: previous run and candidate refused, fresh registration accepted
      Tests  80 passed (80)
smoke: pass (exit 0, 6 本)
```

## 未検証の穴

- アプリのWebSocket転送、ブラウザーPCのゲートウェイ、Vueからの実画面の起動、自動起動は後続。正式なCPU・PSSの比較と他OSの配布も上位計画に残る。
