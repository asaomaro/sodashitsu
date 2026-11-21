# テスト結果 · 開発Webアプリの準備依頼

## 実行したもの

- `cargo test --offline --locked -p sodashitsu-protocol --features json web_preview` · プレビューの型9件。通常の候補停止・削除とヘルパー要求の型も合わせて検証した。
- `cargo test --offline --locked -p sodashitsu-server --lib preview_ -- --test-threads=4` · 通常WS、実Unix mux、準備枠と期限の34件。外部フィクスチャはテスト単独起動から除外し、配布スモークで実行した。
- `aidev smoke` · コミットを固定した別worktreeで配布ビルド、Chromium・実OpenSSH、付随する候補登録・通知・機器中継の回帰。

## 受け入れ基準ごとの判定

- AC1 通過。配布版CLIを実PTY内で実行して候補を登録した。未認証・管理ポート・余分な欄・別ペイン・候補世代・停止済みと既知のペインの旧runを区別した。複数表示先の明示指定、同じpeerの別realm、別peerとヘルパー無しも照合した。監視ポートの接続は0件。
- AC2 通過。単調時計の25秒ちょうどと16枠、単回取得、元WSだけの取消を検証した。同じヘルパーが応答を1回失ったあとも仕事は再配布されない。依頼元・表示許可・ヘルパー・候補世代の失効を個別に発生させ、別の現在依頼を維持した。同じ許可が期限内に更新された場合は新しい期限を使い、準備期限は固定する。
- AC3 通過。Chromiumのブラウザーと別ログインの配布CLIを実OpenSSHで接続した。Bで確定した依頼・表示先・ヘルパーの各IDを観測し、該当接続の最初の物理書込みの前にSSHを切った。ブラウザーには旧成功が届かず、新scopeで旧IDの更新・取得が拒否された。Bで新しい依頼だけを取得し、Aでは切断前の同じ依頼を取得した。監視アプリA/Bの接続は0件。

## 失敗の証跡

T2の期限判定を保護ガード取得前へ移した負の対照。保護されるべきヘルパーのガードが取得されていないことを実WSの資格と注入時計で検出した。

```text
$ cargo test --offline --locked -p sodashitsu-server --lib preview_preparations_hub_binds -- --test-threads=2
assertion failed: self.helper.locked_for_test()
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1045 filtered out; finished in 0.05s
```

別の物理peerを表示先候補から除く前は、未接続の別peerの表示先を指定でき、その状態がエラーに現れた。

```text
$ cargo test --offline --locked -p sodashitsu-server --lib preview_preparations_ws_b_fences -- --test-threads=2
assertion `left == right` failed
  left: Object {"code": String("preview_gateway_unavailable")}
 right: Object {"code": String("preview_not_found")}
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1048 filtered out; finished in 0.07s
```

同じヘルパーの更新後に、送出の期限だけ旧値へ固定する負の対照。現行の同一IDで更新しても、旧期限で有効な準備を送出できないことを検出した。

```text
$ cargo test --offline --locked -p sodashitsu-server --lib preview_preparations_hub_binds -- --test-threads=2
assertion failed: across_renewal.can_publish_at(old_deadline)
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1049 filtered out; finished in 0.04s
```

配布バイナリの別プロセスで、正当なワークスペースに属するペインの旧runを指定すると、修正前は `preview_changed` の代わりに `preview_not_found` が返った。

```text
$ python3 /tmp/soda-native-preview-prepare-release-cases.py target/release/soda
AssertionError: {'error': {'code': 'preview_not_found'}, 'id': 5}
```

## 起動確認（smoke）

`d8da0b5d` を固定した別worktreeで、Rust 123件、Vue 80件、Chromium 2件と起動確認6本が通過した。通常WSの拒否経路も同じ配布バイナリを使う追加の実PTY試験で確認した。

```text
$ aidev smoke 20261121-native-web-preview-open-ownership
HEAD is now at d8da0b5d fix(preview): distinguish a stale run on its current workspace
      Tests  80 passed (80)
test result: ok. 34 passed; 0 failed; 1 ignored; 0 measured; 1015 filtered out; finished in 1.73s
  2 passed (1.1m)
ok preview OpenSSH: separate A/B candidates, no app connection, both physical cut phases
ok preview restart: previous run and candidate refused, fresh registration accepted
ok notifications: real PTY reports, two WS sessions, durable decisions, fresh run after restart
smoke: pass (exit 0, 6 本)
$ python3 /tmp/soda-native-preview-prepare-release-cases.py target/release/soda
ok preview prepare: current app only, management port and unauthenticated ingress rejected, stopped/old/foreign run refused, live helper scoped, app connections 0
```

専用入口は `scripts/smoke --preview-preparations`。実OpenSSH・Chromiumの隔離環境を要求するため、日常の既定smokeへは追加せず、固定コミットの受け入れ時に実行した。

## 未検証の穴

実アプリのデータ転送、表示の受理、公開済みURLの寿命、自動ヘルパーは後続工程。
