# 固定Node版の配布用ビルドを再現する

固定ソース `176b20258b2082fa92b70abebc07e08e3023caef` を読み取り専用で使った。ビルド時のNode.jsは26.13.1、ABI 147。凍結ロックのpnpm 9.15.9とTypeScript 5.9.3でソースからビルドした。既存のソース作業ツリーの `dist` と稼働設定は参照していない。展開直後にサーバー/TUIの `dist` がなく、pnpmが315パッケージをオフラインで再利用した。 [実行物の識別子](evidence/node-reference-build.json)

比較の再現には同じNodeバイナリと、ロックで必要な全パッケージを持つpnpmストアを用意する。次のコマンドはRustリポジトリから実行する。

```sh
rust_repo=$PWD
node_reference=/workspaces/sodashitsu-main-live-assistant-agents
node_binary=$(readlink -f "$(command -v node)")
node_dir=$(mktemp -d /tmp/soda-node-reference.XXXXXXXX)
mkdir "$node_dir/source"
git -C "$node_reference" archive --format=tar 176b20258b2082fa92b70abebc07e08e3023caef > "$node_dir/reference-source.tar"
tar -xf "$node_dir/reference-source.tar" -C "$node_dir/source"
(
  cd "$node_dir/source"
  test ! -e packages/server/dist/main.js
  test ! -e packages/tui/dist/index.js
  pnpm --version
  pnpm install --offline --frozen-lockfile --store-dir "$(pnpm store path)"
  pnpm --filter @sodashitsu/server build
)
python3 "$rust_repo/tools/perf/node_reference_artifact.py" \
  --archive "$node_dir/reference-source.tar" --source "$node_dir/source" \
  --node "$node_binary" --out "$node_dir/provenance.json"
```

実行物のJSONは固定アーカイブ、pnpmロック、Node、Linux x86-64用node-pty、サーバーとTUIを含む6つの生成ディレクトリのSHA-256を保持する。生成ディレクトリは配下の通常ファイル名と内容のSHA-256をソート済みJSONにまとめてハッシュする。試行で開く設定と計測対象のPIDは測定側で記録する。
