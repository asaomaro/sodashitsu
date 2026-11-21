# 検証 · 開発Webアプリのプレビュー候補

## T1 候補型と有界登録

入力の3件と所有状態の2件が通過した。実行先の管理port、同名置換、停止とその再試行、旧世代と別ペインの拒否、ペイン9件目とサーバー33件目の独立した拒否、容量の再利用を確認した。最大エンコードの各候補は772バイトで、8候補の一覧は末尾改行と固定枠を含めた8192バイトに収まる。

名前の空白について固定版と同じNodeのtrim、BOM、U+0085を調べた。旧処理の回帰試験はBOM付きの名前を正規化できず失敗した。修正後は同じ固定版の境界を受け入れた。

```text
assertion `left == right` failed
  left: Some(Name("\u{feff} Web \u{feff}"))
 right: Some(Name("Web"))

test result: ok. 3 passed; 0 failed; 0 ignored
test result: ok. 2 passed; 0 failed; 0 ignored
```

## T2 配布CLIと現在ペインのソケット

隔離サーバーの実PTYで、配布CLIから登録・同名拒否・置換・一覧・停止・削除を実行した。実ソケットは管理portを拒否し、8件の一覧を1KiBより長く8192バイト以内で返した。別の実ペインの資格では旧候補IDを削除できず、元の一覧を維持した。

4つの実runの32件で全体枠を埋め、5番目の実runで容量エラーを観測した。最初の実runを停止してから同じ5番目で登録した。新runで旧候補IDに効果は無く、旧資格は `stale_pane`。別の実ソケットでエンコード後かつ0バイトの時点でrunを停止した。修正前は空応答、修正後は `stale_pane` を返した。稼働状態とrunゲートの順を既存の予約経路に合わせた。

```text
ok shipped preview CLI: real PTY, lookup generation and replacement/stop/remove
assertion `left == right` failed: []
  left: None
 right: Some(Rejected(StalePane))
test runtime::panes::hub::topology::tests::preview_socket::preview_socket_returns_stale_before_any_bytes_if_the_run_retires_after_encoding ... ok
test runtime::panes::hub::topology::tests::preview_socket::preview_socket_follows_the_active_run_and_encodes_a_full_list ... ok
test result: ok. 4 passed; 0 failed; 0 ignored
```
