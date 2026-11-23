# 調査 · Linux用サーバーとTUIの配布

## A1 · 成果物と組込み画面

`crates/server/Cargo.toml` の `soda` はサーバーとTUIを同じバイナリで提供する。`crates/server/src/runtime/assets.rs::lookup` は追跡済みの `web/dist` と決め打ちのリソースをコンパイル時に組み込む。Rustの `cargo build --locked --release --bins -p sodashitsu-server -p sodactl` ではNodeやViteを実行する必要がない。開発時のVue変更は既存のWebビルドと配布assetsの更新を使う。[Webのビルド](../../../docs/web.md#ビルドと試験)

## A2 · 起動、状態と復旧

`crates/server/src/bin/soda.rs` は `soda serve --state-dir ABS` とLinuxで引数なしのTUIを受け付ける。同ファイルで `current_exe` と同じディレクトリの `sodactl` をペインに関連付ける。パッケージ内の二つは隣接させる。CLIは通常ログイン・状態を現在のHTTPで扱う。 `scripts/smoke_terminal_default_launch.py` は独立状態で初回TTY、保存、復元、誤った状態の拒否を検査する。サービス停止と再起動、ペインUUIDと新runは既存の受入から維持する。[起動とCLI](../../../docs/server-runtime.md)

## A3 · 配布方式

固定TypeScriptの `scripts/package.mjs` は各OSの展開可能なtar.gzとzipを作り、実行時JavaScript資産を同梱する。Rustでは二つのELFに現在の起動パスと組込みVueがあり、同じローカル展開形を二バイナリで使える。成果物の対応OSとCargoのターゲット差をWineやクロスコンパイルから推測せず、WSL2の現在のGNU x86_64環境で検証する。
