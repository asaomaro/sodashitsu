# テスト結果: 作業状態と連動するネイティブ立ち絵

## 検証範囲と実行方針

rootが実装担当STOP後に一次読解・fmt・製品/試験sourceのSHA/mode固定を行い、既存release targetで実行する。立ち絵の状態監視、GTK表示と操作、普通配布物の実WM/GTK/PTY経路を検証する。固定TSや稼働server/PTY/実資格情報は不変更。

## 調査段階の実現性確認

隔離user/mount/net/pid/DBus/X11で、private展開したOpenboxとxcompmgrが起動し、WM property、compositing、RGBAvisualを確認した。[probe](evidence/research-wm-probe.json)。これは製品検証ではなく、受入やテスト件数には数えない。

## T1の検証前読解

GET専用followは既存のframe/welcomeと限度を利用し、会話本文readerを起動しない。GTKへの型は操作票を含まない。既存のmutation用call本体は不変更。rootはdeadline・receiver消失・HTTP拒否・旧接続の遅延と応答上限の検証を同じT1に追加するよう依頼した。まだ実行しておらず、T1未受入。

## 未検証の穴

現在は実装/局所検証の途中。通常配布物と実WM/GTK/PTY、正式外部worktree smoke、cross/fresh finalは未実施。進捗段階を受入へ変更しない。

## T1 初回の局所検証

1821入力をSHA/mode固定して `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui` を実行し、56件成功、失敗0、44.501秒。入力は前後一致。[生ログ](evidence/t1-native-tests-v1.log)。独立点検R1で、正常GETとRPC errorの同じ表示状態を区別できないproducer型の欠落が1件見つかった。この時点のテスト成功をT1受入にしない。修正と回帰試験の対照をこれから実施する。

## T1 修正後の受入

`cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui` は57件成功、失敗0、29.405秒。正常Unknown/Changedと同じ世代・ラベルのRPC errorが異なるUpdateとなり、次の成功で元の確認に戻る。初回からの再実行や対照を件数に加算しない。source v2は1821入力、SHA `e1a5101b52e3ab60745edbc754c78974ffb61d182cd6e9f1f2ae5c8b611ed9e7` で前後一致。[生ログ](evidence/t1-native-tests-v2.log)。

固定正例libtestを保存してから、実v1のproduction prefixと同一v2のtest suffixだけを組み合わせ、同じcaseを通常release/lockedでbuildした。17.870秒で狙ったassert_neが失敗（compile成功、実行2.02秒）。新fieldの参照や旧実装を模したstubはテストに含まない。元のsource/モードへ復元して1821入力一致を確認し、保存済みの**同じ修正済みlibraryバイナリ**で53件全体を11.012秒で再成功。GTK側4件は先の57件実行で成功済み。この対照はlibtestであり、通常配布物のGTK対照とは区別する。[対照生ログ](evidence/t1-confirmed-get-old-control.log) / [同一正例の再成功](evidence/t1-confirmed-get-old-control-fixed-replay.log) / [照合](evidence/t1-confirmed-get-old-control-audit.json)。

失敗の原文:

```text
   Compiling sodashitsu-desktop-assistant v0.1.0 (/workspaces/sodashiitsu-rust/crates/desktop-assistant)
    Finished `release` profile [optimized] target(s) in 15.76s
     Running unittests src/lib.rs (target/release/build/sodashitsu-desktop-assistant/0d7e639b5c390b64/out/sodashitsu_desktop_assistant-0d7e639b5c390b64)

running 1 test

thread 'conversation::status::tests::successful_unknown_and_changed_are_distinct_from_rpc_errors' (1911791) panicked at crates/desktop-assistant/src/conversation/status.rs:582:13:
assertion `left != right` failed: successful GET and RPC error must be distinguishable
  left: Update { generation: 1, observation: Unknown }
 right: Update { generation: 1, observation: Unknown }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test conversation::status::tests::successful_unknown_and_changed_are_distinct_from_rpc_errors ... FAILED

failures:

failures:
    conversation::status::tests::successful_unknown_and_changed_are_distinct_from_rpc_errors

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 52 filtered out; finished in 2.02s

error: test failed, to rerun pass `-p sodashitsu-desktop-assistant --lib`
```

独立taskcheck R2は指摘0。fmt checkとdiff checkも成功。GET直列/周期、全wire状態とactor無し、8秒deadline、旧接続応答、receiver消失、401/403とRPC拒否での終了、8KiB超過、既存会話操作の分類と読取りも検証済み。T1を受け入れ、T2へ進む。GTK・通常配布物・正式外部smokeの未検証範囲は維持する。
