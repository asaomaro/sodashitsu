# 調査 · 保存済み座標を自動配置と組み合わせる

## 既存の挙動

固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/graph/GraphMaintainer.ts` は構成を仕切る保存の後、一度にまとめて `reconcileGraphDetailed` を呼ぶ。 `packages/client-core/src/graph/reconcile.ts` はまだ一点も無い各workspaceに最初のノードを配置し、そのあと現在の構成で不足するノードを順に選んで `placeNode` で置く。すでにある位置は保つ。空きがなければ `scope` に含まれる既存の点を同じ量だけ動かす。二回目に構成が変わらなければ操作列は空。 `packages/server/src/graph/updateGuard.ts` は現在位置と候補の組ごとの囲い面積を比べ、重なりが増える一括操作を保存前に拒否する。具体的な矩形・空き升と手動の補正は先行Rustの `crates/domain/src/graph_layout/` に移した。

## 使える現在の入口

- `crates/server/src/runtime/panes/hub.rs::local_graph_settings` は現在の `SessionDocument` を捕捉し、認証済みの通常管理資格で、文書を読み、受け付ける改訂と現在ノードを照合する。書込み成功後だけ `publish_graph_links`。結果不明では読み直して実際の確定を確認する。 `graph_io` の間も認証済み端末の入力とACKを処理する。
- `graph_layout_get` は利用者が保存した位置を操作・照合する入口。 `graph_read` は現在の構成と状態を読み、停止端末とアプリも含む。片方の結果が遅れて更新より古くなる経路があるため、描画には同じ現在構成から派生した位置と枠を投影する経路が要る。通常管理WSと現在の応答資格を使う。
- `crates/domain/src/model.rs` の snapshot はワークスペースとタブのvec、分割レイアウトとペインUUIDを持つ。 `graph_read` と同じworkspace・tabの順を使い、paneの配置では元版どおり分割の葉の順を使う。手動グループをworktreeにしない。Gitのworktree所属は現段階のsnapshotには無い。
- `crates/domain/src/graph_links/positions.rs` と同じ文書上限・ノード数・予約の余白を自動位置に適用する。確定した配置は起動と構成変化から安定し、文書の再読取りでも復元する。自動配置のために既存の利用者の座標を名前で探したり、Node版の保存を読む処理は不要。
- Rustで新規自動位置を出す範囲は先行の座標仕様の未設定を埋める。利用者の明示座標を読める現在の区分を維持するため、必要なら自動位置と利用者保存位置を文書内で区別する。削除済みのIDは両方に採用しない。解除時に古い配置を再利用して重なりを作る場合は現在構成から空きへ戻す。
- 既存 `GraphSettingsRequest::Update` と確定順を再利用する。出力に失効した資格を出さない試験、書き込み・結果不明・古い改訂の順序、通常端末入力、履歴と監督配送用の既存試験を維持する。
- 重い候補探索をHub内の同期ループに載せると通常入力を阻害し得る。対象ノード・改訂・文書を同じ順序で止めてCPUの計算を一つだけ走らせ、確定前に入力のライブ経路を回す。 `graph_io` とHubの採用境界を使い、計算結果の採用前に資格と要求期限を確認する。

## 固定版での初回配置

workspace Aの先頭、BとCの先頭を先に置く順で固定版のplaceNodeから実測した。Aの点は `(40,60),(280,60),(520,60)`、Bは `(40,-100)`、Cは `(40,220)`。固定版のreconcileと同じ2パスの順を使用した。
