# 調査 · WSL2の初回と通常再起動を比較する

## A1 · 固定の予算と既存の採取

[親AC14](../20261115-native-sodashitsu/requirements.md) と [比較方法](../../../docs/migration/performance.md) の起動条件は1・9・32ペイン、履歴5000、各30、p95 nearest-rank。温度はアプリ状態として記録し、OSキャッシュの完全な初期化を仮定しない。予算は [固定設計](../20261114-rust-migration/design.md#性能予算--比較方法) の `max(1.10B,B+50ms)`。 `tools/perf/protocol.py::validate` は startup と cold/warm を既に扱う。 `tools/perf/linux_paired_idle.py` は隔離名前空間、固定実行物のhash照合、交互順、ログ、機種・OS・電源の記録を持つ。既存の打鍵測定は外側TTYで入力・応答を観測し、`linux_direct_viewer.py::verify_connections` は採取の前後に直結先を実プロセスから照合する。

## A2 · Rust版の実行経路

`crates/server/src/runtime/mod.rs::start_owned` は現行の保存と認証を読み、`runtime/panes/mod.rs::Hub::start` と `hub.rs::State::new` がレイアウトから端末スロットを作る。保存済みスロットは初期状態ではrunやhandleを持たない。通常管理操作の `POST /api/v1/panes/{id}/start` を使い、現行状態の同じペインを起こせる。既存の `tools/perf/linux_tab_idle.py` が実PTY配置、寸法保持、正規のRust TUIを起動する。 `scripts/smoke_machine_ssh.py::server` は隔離起動のreadyと初回トークンを標準出力・標準エラーから取得する。

## A3 · 固定Node版の実行経路

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/composeServer.ts::listen` は、新規状態なら最初の作業を作成し、既存状態なら `session/SessionService.ts::restore` を呼ぶ。復元した端末は版の現在の経路で起動する。 `main.ts` と `startupBanner.ts::startupLines` が待ち受けと初回認証の表示を出す。既存の `tools/perf/linux_node_idle.py` と `node_reference_layout.mjs` が正規の実TUIと寸法保持を動かす。温起動で作成用の分割処理を再実行せず、復元された構成に対して寸法だけを設定する。双方の普通の起動操作を観測し、保存データは別々に作る。

## A4 · 実画面に届いた時点の記録

`scripts/smoke_terminal_viewer.py::Outer` の実読取りと `screen` はPTYからのバイトと可視画面を観測する。 `scripts/smoke_terminal_tab.py::INNER` は各シェルの寸法と受信バイトを実ファイルへ書く。このfixtureを起動用の世代印とキー応答に再利用する。以前の画面や新しいshellが出す前の状態では計時を止めない。Nodeの操作画面を即時計測器で通り、承認なしの操作、時刻をごまかす製品側のフック、追加の観測WSを使わない。

初回の実Node下見では実PTYが指定のキー `j` を受け、最終画面も変わった。しかし旧試験の受入印は末尾の1セルだけが異なり、差分描画はその文字だけを送った。正式採取器では同じ長さのまま全セルを異なる文字に置き換え、全応答印を含む実受信片を両版で採る。製品コードは変更しない。

複数ペインの初回画面では、一部のNode初期マーカーが全字連続の形で再出力されなかった。132×43で復号した最終可視行には全ペインが存在した。そこで両版共通のストリーミング端末観測器を区間の前に起動し、未処理のPTY片だけを渡して各片の可視セルを判定する。終端の時刻は観測器が返った時刻ではなく、その表示を完成した実読取りの記録を使う。
