# 調査 · 実行中のペインから分割して起動した子の連携線

## 固定TypeScript

`176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/surface/methods/pane.ts:25–34` は分割を成功させた後で作成元を記録する。`packages/cli/src/selfGuard.ts:50–56` が同じサーバーを呼ぶときだけoriginを送る。`docs/agent-graph.md:389` は環境のIDの名乗りをサーバーで検証できないと説明する。Rust版はすでに持つ実行毎のローカル資格に結び付く入口を使う。

`packages/server/src/graph/AgentLineage.ts:87–106,121–151,172–205` は両端が開いていることを確認し、作成元と開始元を分け、親を持つ子の最初の検出で登録を試す。ノードが不足して後で揃うケースだけ次の確認を待つ。作成だけでは線を引かない。どちらかの端の終了後に出た古い結果で追加しない。手動解除の後も同じ子に引き直さない。`AgentLineage.ts:211–267` と `packages/client-core/src/graph/defaults.ts:4–7,34–36` で、子から親への監督と承認通知、上限10、承認はnotifyの末尾40行、種別ごとの重複・既存の親・逆方向、線512件の全件判定を確認した。

## Rustの現在の処理

`crates/protocol/src/pane_invocation.rs` のUnixソケットの要求は現在のpaneとrun、run起動時の32バイトの資格を持つ。`crates/server/src/runtime/pane_invocation.rs:143–231` がローカルのUIDと期限、要求の行数と切断を確認する。Hubの `invocation_slot` はrunと資格の現在性を確認する。通常の管理WebSocketの分割は既存 `Edit::SplitPane` に流れ、`runtime/panes/topology.rs:7–19,57–146` が対象の上限、PTY起動、永続化、確定した子のslot挿入、失敗時の破棄を行う。分割の入口でも既存の起動と保存を使う。

`runtime/panes/hub.rs:1935–1982` が、現在実行のエージェント報告を確定する。`graph.rs:15–30` はそれを現在のグラフの担当表示に使う。報告が入る前の素のシェルを子の担当として扱ってはいけない。追加の観測を行うなら、すでに稼働中のPTY観測の上限・期限と親子の現在性を使用する。確認された履歴と生きている実行から判断し、呼び出し時に入力された種類だけを根拠にしない。

`crates/domain/src/graph_links.rs:169–190,411–447,666–694` のpatch、端末集合、線ごとの制約、共有上限を使えば、自動線の追加を一つの文書として扱える。Hubの既存のGraphの状態・ファイル保存・確定改訂の通知・通常端末処理を進める待ちを使う。内部からの書込みには、物理管理接続の資格の代わりに、分割で確定した実行の所有と存続を保存開始時に照合する必要がある。失効し得る状態を保存前の同じ境界で扱う。

## 試験の入り口

固定TypeScriptのCLIのテストは、現在のpaneが画面で選んだpaneと違う場合も操作先を確かめる。Rustの現行pane socketの状態試験、実プロセスのagent report、Graph改訂の物理接続試験、PTYを書ける状態で保存を停止する既存テストを参照する。CLIからの通常分割は、既存の分割結果を使い、その子をPTYで実際に確認する。

## 分割を許可する資格

固定TypeScriptの `docs/sodactl.md:826–844` は、未ログインのソケットがほかのペインやセッション構成を変更しないことを定める。Rustはrunの資格で起動元を証明できるが、ペインを作る管理権限も別に確認する。通常管理CLIが既に読む `SODA_SESSION` を同じローカルサーバーで照合し、実行の資格だけで作る入口は追加しない。
