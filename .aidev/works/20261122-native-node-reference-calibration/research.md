# 調査 · 固定Node版の比較用ビルドとアイドル校正

固定参照は `176b20258b2082fa92b70abebc07e08e3023caef`。このチェックアウトは読み取り専用として扱い、Gitからのアーカイブを一時領域へ取り出した。Node v26.13.1、pnpm 9.15.9、TypeScript 5.9.3で既定の `pnpm --filter @sodashitsu/server build` が成功した。pnpmの既存ストアから凍結ロックの315パッケージをオフラインで導入できた。ビルド入口は固定ソース `packages/server/package.json`、依存するTUI等は `packages/server/tsconfig.json` の参照でビルドされる。現行の配布サーバーは `packages/server/dist/main.js serve`、同じ入口を引数なしで使うか `--state-dir` を指定すると通常のTUIになる。 [固定条件](../../../fixtures/perf/conditions.json)

Node TUIの `packages/tui/src/term/PaneRegistry.ts` は表示する分割の寸法を `client.view` で送信し、`pane.subscribe` を開始する。サーバーの `packages/server/src/clients/SizeAuthority.ts` は、最初に同じタブの寸法を届けたデスクトップ接続を所有者にする。操作のない間は、その接続が残っていれば次に来るTUIへ所有権を移さない。この通常の経路で合成試験の外部接続が全ペインの132×43を保てる。Node側で残す接続は比較条件に記録する。 `packages/tui/src/model/PrefsModel.ts` では端末の履歴設定が `auto` の場合にサーバー上限を使用する。

新規Node状態では初期タブとペインを生成する。NodeとRustで同じ合成プログラムを使えるが、Nodeは通常の操作可能な画面や関連サービスを初期化し、現時点のRust複数ペイン表示は読み取り専用。短時間校正で得た数値にはこの差が含まれる。 [Rust側の校正](../20261122-native-linux-idle-calibration/test-result.md)

新規TUIの購読と枠は起動してすぐ揃うが、最初の「はじめる」ダイアログがペインの上に重なって複数の本文を隠す。実画面の再現でダイアログを観測した。通常のEnterで進むとエージェント連携設定が開くので、Escで閉じてから各ペインの本文が実際に見えたことを確かめる。既存利用者の設定や初回状態は用いない。

`packages/server/src/composeServer.ts` の通常の待ち受けの後段（固定ソースの1288〜1356行）ではサブエージェント監視、グラフ維持、Gitポーリング、エージェント監視、予約スケジューラーを起動する。今回の合成状態はGit管理外で、対象エージェントや予約は登録していない。通常起動のその他のマネージャーも設定された対象が空の状態で動く。
