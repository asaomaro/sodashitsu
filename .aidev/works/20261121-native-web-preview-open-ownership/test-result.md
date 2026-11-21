# テスト結果 · 開発Webアプリの準備依頼

## 実行したもの

- `cargo test --offline --locked -p sodashitsu-protocol --features json web_preview` · プレビューの型9件。
- `cargo test --offline --locked -p sodashitsu-server --lib preview_ -- --test-threads=4` · 通常WS、実Unix mux、準備枠・期限。
- `aidev smoke` · コミットを固定した別worktreeで配布ビルド、Chromium・実OpenSSH、付随する候補登録・通知・機器中継の回帰。

## 受け入れ基準ごとの判定

- AC1 · 候補世代、現行ペイン、表示先への資格、現行ヘルパーの組合せを照合した。
- AC2 · 期限ちょうど、枠、単回取得、元WSの取消、送出前の失効を検証した。
- AC3 · 配布版を使う外部worktreeのスモークを実行中。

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

結果を検証後に記録する。

## 未検証の穴

実アプリのデータ転送、表示の受理、公開済みURLの寿命、自動ヘルパーは後続工程。
