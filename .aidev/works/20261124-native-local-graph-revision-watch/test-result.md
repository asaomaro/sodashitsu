# テスト結果 · 通常管理接続のグラフ確定改訂

固定コミット `edc5fcc6e6b8a6c18131d9023588da3511439d39` を別の作業ツリーからビルドし、Rustと実配布バイナリの計125件を確認した。

- AC1。通常管理の二物理接続で初期応答のUUIDと初期値から登録し、先の通知、異なるIDの解除、重複登録、端末役の別機器からの管理入口を検証した。
- AC2。確認済みの空文書、別画面で保存した線と手動位置、全体の停止・再開と改訂、読戻し、送信待ち中の最新の改訂、通常の端末入力とACK、既存の履歴と上限を実接続で確認した。
- AC3。確定前は通知0件。置換結果不明の通知に候補改訂を含めず、新しい登録の初期値にも未確定の値を含めなかった。読み直した確定値のみ通知した。解除、資格失効と交代の前後で現在の購読だけが受理した。
- AC4。二つの変更を別ツリーで試し、保存前に改訂を送る経路は先着通知の検査で失敗させ、不明時に候補を通知する経路は不明の型と改訂の検査で失敗させた。

## 固定候補の試験

```text
test result: ok. 66 passed; 0 failed; 0 ignored; 0 measured; 17 filtered out; finished in 1.31s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 8 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 1304 filtered out; finished in 0.75s
test result: ok. 53 passed; 0 failed; 0 ignored; 0 measured; 1255 filtered out; finished in 285.16s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1307 filtered out; finished in 0.26s
ok graph revision: two management sockets, durable link and placement, PTY, unwatch and revocation
cb0744ae4880ba3a140d02603b773bc6770ae849becdbe5194448f69b4c4767c  /workspaces/sodashiitsu-rust/target/release/soda
smoke: pass (exit 0)
```

## 負の対照

```text
negative control before-save: detected
negative control unknown-candidate: detected
/tmp/soda-graph-revision-acceptance.07QMtp/control-before-save.log:assertion `left != right` failed: unexpected revision {"event":"graph_settings_changed","state":{"kind":"current","revision":1},"subscription_id":"1d1e87a7-93dd-41f5-8308-16598da24e5b"}
/tmp/soda-graph-revision-acceptance.07QMtp/control-before-save.log:test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1307 filtered out; finished in 0.07s
/tmp/soda-graph-revision-acceptance.07QMtp/control-unknown-candidate.log:  left: Object {"event": String("graph_settings_changed"), "state": Object {"kind": String("current"), "revision": Number(2)}, "subscription_id": String("8b3d4b15-c799-40cf-9354-b7f4c2ad27c6")}
/tmp/soda-graph-revision-acceptance.07QMtp/control-unknown-candidate.log: right: Object {"event": String("graph_settings_changed"), "state": Object {"kind": String("readback_required")}, "subscription_id": String("8b3d4b15-c799-40cf-9354-b7f4c2ad27c6")}
/tmp/soda-graph-revision-acceptance.07QMtp/control-unknown-candidate.log:test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1307 filtered out; finished in 0.37s
```
