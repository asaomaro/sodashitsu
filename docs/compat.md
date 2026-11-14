# Rust binary frame の互換検証

現在の Rust 成果物は診断用コーデックと CLI のみ。Rust サーバ、既存 sodactl 全コマンド、TUI/desktop は未実装。
既存 `soda`/`sodactl` への置換インストールはしない。実利用の state-dir や pane を操作しない。

開発には Rust 1.100.0（rust-toolchain.toml）、fmt/clippy が必要。smoke の検証側には Python3 を使う。
現行 oracle の再採取だけ Node.js 26 と固定した参照 worktree が必要で、Rust binary の実行に Node/Python は不要。

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
cargo build --release --locked
./scripts/smoke
./target/release/sodactl compat frame-inspect --hex 0200500018004869
# {"cols":80,"paneId":"","rows":24,"text":"Hi","type":2}
./target/release/sodactl compat frame-inspect --file /path/to/frame.bin
```

`--hex` は空白なしの偶数桁 ASCII hex、`--file` は raw binary。診断入力の上限は16 MiB。
正常時は stdout に1行 JSON、エラーは stderr の JSON。終了コードは正常0、IO1、codec/引数/上限2。
この上限は CLI だけで、wire/library に新しい上限を追加したものではない。
`--help` は開発用の範囲を表示する。

library は INPUT/OUTPUT の raw body を借用し、不正UTF8を変更しない。
文字列である pane ID/snapshot は現行 TextDecoder と同じ置換と先頭 BOM 除去を行う。
ID は255 UTF-8 bytesまで。UUID/寸法のdomain検証は後続server層で行う。
Rust encode API は有効 UTF-8 の str と u16 寸法が入力で、JavaScript内部のNumber coercionや孤立UTF16は再現しない。

[fixtures/binary-frames.json](../fixtures/binary-frames.json) は旧ソースを実行したdecode288/encode12ケース。
元commit/hash/Node/正規化範囲を含む。固定seed byte列、BOM/不正UTF8、ID境界、エラー優先順も比較する。
採取をやり直すときは次を使う。参照ソースの hash が変わった場合は自動的に拒否する。

```sh
node .aidev/works/20261114-binary-frame-compat/capture-oracle.mjs
```

検証済みOSはこの作業時点では WSL2/Linux x86_64 のみ。Windows/macOS の build/実機検証は未実施。
この結果から server/TUI/desktop の互換性や性能改善を達成済みとは判断しない。

## 拡張NDJSONの行診断

```sh
./target/release/sodactl compat line-inspect --hex 7b7d0aff0a
# {"bytes":2,"kind":"line","text":"{}"}
# {"bytes":1,"kind":"bad_utf8"}
./target/release/sodactl compat line-inspect --file /path/to/extension-stdout.bin
./scripts/smoke --lines
```

stdoutは行ごとのframingイベントを1行JSONで返す。既定の行上限は4 MiB。
不正UTF8/長すぎる行も診断結果としてexit0。hex/IO/引数の失敗はframe-inspectと同じ終了コード。
この入口では入力fileを1chunkとして扱う。未完成の末尾はEOFでflushせず、結果を出さない。
BOMを除去するがbytesには含める。CRLFはCR除去後の行長を数える。

[行fixture](../fixtures/extension-lines.json) は現行LineReaderの148ケース/2,199ステップ。
Rustテストではpush/next/drainごとの結果とheldBytesを照合し、分割で変わる境界挙動も維持する。
`capture-oracle.mjs`（extension-line-codec work）でhashを確認して再採取できる。

現在のextension-host crateは行codecのみ。JSONのメソッド検証、拡張の起動/停止/承認/scope/流量/逆圧/再起動は未実装。
完成行のqueue全体をこのcodecだけで制限するものではない。上限管理とprocess制御は次のhost実装で扱う。
