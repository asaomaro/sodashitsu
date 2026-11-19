# 接続先の検索に向けた調査メモ

- 参照リポジトリの `docs/remote-work.md` には `sodactl work file search --query TODO` の利用導線がある。Rust版の `workspace-files` は名前と内容のリテラル検索、大小文字指定、最大100結果・5000訪問・深さ24、既存の排除規則と途中打ち切りを持つ。
- 現在の `fs/search.rs` は各ディレクトリとファイルの走査で `parents(context, project, ...)` を呼ぶ。通常の検索は `ProjectSpec` のstatでルートを識別する。元の接続先の物理PJに対する検索では `with_scoped_root` で元の `ProjectInstance` を照合し、保持したルートのFDをすべての訪問に使う。その後に元の名前とPJを再確認する。
- 固定ルートを複数の訪問で用いる方法は借用したルートからディレクトリチェーンを作る案と、同じディレクトリFDを安全に複製して現在の列挙・readへ渡す案がある。 `ParentDir::names` は内側で信頼済みの `openat(fd, ".")` を使い、呼び出しごとに独立した位置で読み直す。FDを複製する場合も深さに比例する既存の上限と失効フラグを保持し、相対位置の実体を名前で開き直さない。
- Bの検索結果は `SearchReply` を再利用する。パス最大4096バイト、snippet最大500バイトで、最大100結果の最悪エスケープ値は既存の416 KiBの枠に収まらない。操作限定の応答枠と、既存部分応答の `limited` で境界に収める方式を設計で比較する。CLI出力は要求した現在のrun・読取りID・検索条件と相関する。
- A/Bの通常ログイン、元BのActor・claim・run・アプリと物理PJ、実行内capability、8秒とBの2秒、同時2件と物理回収までの枠を既存の本文・一覧から共有する。内容検索は文字列をファイル内容として探し、コマンドを実行しない。

- Rustの既存上限、走査、固定ルートの確認、名前の取得の出所を確認した。 [上限](../../../crates/workspace-files/src/limits.rs) [検索](../../../crates/workspace-files/src/fs/search.rs) [固定ルート](../../../crates/workspace-files/src/fs.rs) [ディレクトリの列挙](../../../crates/persist/src/file/directory.rs)
- 検索応答の上限を検索だけで1200 KiBにすると、型に既にある最大100結果を扱える。異常に長い検索では、ファイルシステムの既存タイムアウトと探索上限で部分結果を返せる。AとBで通常の検索の構造と順序を共有し、検索のために本文と一覧への許可を追加しない。 [正規の結果](../../../crates/workspace-files/src/replies.rs) [Aの枠](../../../crates/server/src/runtime/operator_requests/project_read.rs) [Bの共通I/O](../../../crates/server/src/runtime/tasks/operator/machine/project_read.rs)
