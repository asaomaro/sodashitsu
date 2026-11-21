# テスト結果 · プレビュー起動情報の引渡しと受理

## 実行したもの

- `cargo test --offline --locked -p sodashitsu-protocol --features json --lib web_preview` · 12件。
- `cargo test --offline --locked -p sodashitsu-server --lib preview_ -- --test-threads=4` · 40件。実WSと実Unix mux、制御時計、枠、別所有者を含む。
- `aidev smoke` · 固定コミットの別worktreeで実Chromium・OpenSSH、配布版CLI、候補登録・通知・機器中継の回帰。

## 受け入れ基準ごとの判定

- AC1 通過。現行ヘルパーだけが取得済みの準備に登録でき、表示元だけが起動情報を取得できる。同じログインの別WSと別物理peerは拒否する。オリジン・ポート・チケット・入力形と余計な欄を検証した。
- AC2 通過。準備と起動情報の期限の直前と等号、最大30分、受理済みも含む16件と17件目、期限後の枠の再利用を制御時計で検証した。実WSで未受理の所有者と候補世代を個別に失効させ、受理後の元依頼だけの終了で表示と受理成功が残ることを観測した。
- AC3 通過。実Chromiumの二つのログインと、実OpenSSHの同一peerの別realmを使った。Bの取得応答の依頼・表示先・ヘルパーIDを記録し、要求期限の4秒より前に、該当接続の最初の物理書込みを止めて実SSHを切った。旧フレームがブラウザーに届かず、記録した旧IDは新scopeで拒否、Bの新しい表示は受理・終了できた。Aは元依頼WSを閉じた後も同じ起動情報を取得でき、実アプリの監視ポートへの接続は0件。

## 失敗の証跡

閉鎖時に受付と所有ガードを保持しない版へ戻した負の対照。

```text
$ cargo test --offline --locked -p sodashitsu-server --lib preview_offers_hub_accepts -- --test-threads=2
assertion failed: job.admission.locked_for_test()
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1052 filtered out; finished in 0.07s
```

一覧の各行の証明を外し、現行のヘルパーだけを制御時刻で期限切れにした負の対照。

```text
$ cargo test --offline --locked -p sodashitsu-server --lib preview_offers_hub_accepts -- --test-threads=2
a ready row was past its helper deadline
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1052 filtered out; finished in 0.08s
```

## 起動確認（smoke）

`b233e58e` を固定した別worktreeで、Rust 132件、Vue 80件、Chromium実行4件、起動確認7本が通過した。既存の準備経路と今回の起動情報経路を両モードで実行した。末尾の `76012c2f`、`19421695` は説明書のみの差分。

```text
$ aidev smoke 20261121-native-web-preview-offers
HEAD is now at b233e58e test(preview): observe isolated bootstrap egress over real OpenSSH
      Tests  80 passed (80)
test result: ok. 40 passed; 0 failed; 1 ignored; 0 measured; 1015 filtered out; finished in 2.12s
  2 passed (1.1m)
      Tests  80 passed (80)
test result: ok. 40 passed; 0 failed; 1 ignored; 0 measured; 1015 filtered out; finished in 2.15s
  2 passed (1.2m)
ok preview OpenSSH: separate A/B candidates, no app connection, both physical cut phases
ok preview restart: previous run and candidate refused, fresh registration accepted
ok notifications: real PTY reports, two WS sessions, durable decisions, fresh run after restart
smoke: pass (exit 0, 7 本)
```

専用入口は `scripts/smoke --preview-offers`。実OpenSSH・Chromiumを要求するため、既定の短いsmokeではなく固定版の受け入れで実行した。

## 未検証の穴

ブラウザーPCのループバックゲートウェイ、実アプリのHTTP・WS転送、ブラウザーの実際の起動、ペイン内CLIと自動起動は後続工程。
