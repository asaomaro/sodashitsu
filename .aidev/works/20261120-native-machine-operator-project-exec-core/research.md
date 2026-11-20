# 調査メモ — 担当から接続先で非対話コマンドを実行する

- 元の接続先作業の実行はBの現在のPJから行う非対話シェルで、用途はBでビルド・テスト・スキルの付属処理を行うこと。応答待ち320秒、実行最大300秒、各出力64 KiB、キャンセルとタイムアウトを別扱い。利用者の長期実行と対話は通常ペインを使う。 [利用手順](/workspaces/sodashitsu/docs/remote-work.md:28) [ExecService](/workspaces/sodashitsu/packages/server/src/exec/ExecService.ts:21) [仕事用の受付](/workspaces/sodashitsu/packages/server/src/surface/methods/work.ts:52)
- Rustの担当用ファイル経路は、元のBの端末Actor、固定した実行・アプリ・物理PJ、Aの保持ログインと回線を持つ。変更を伴う保存には受付と結果照会、未送信・結果不明の区別、実処理が完了するまでの所有がある。開始やキャンセルに失敗した場合も同じコマンドを無条件に再送しない規則を流用する。 [Bの既存保存](/workspaces/sodashiitsu-rust/crates/server/src/runtime/tasks/operator/machine/project_edit.rs) [Aからの編集中継](/workspaces/sodashiitsu-rust/crates/server/src/runtime/machines/proxy/operator.rs)
- Rustの物理PJのハンドルは `ParentDir::spawn_in` から子の作業位置へ渡せる。Git固有の隔離を一般のシェル環境の保証として使わない。作業位置と対象の認証、実行が持つOS側の権限、利用可能な状態の境界は設計時に明示する。 [FDによる起動](/workspaces/sodashiitsu-rust/crates/persist/src/file/directory.rs:50)
- 分ける候補はBの非対話プロセスと出力・時間・停止の実体、Bの依頼・runに束縛する受付／状態／停止、AのペインCLIと保持ログイン、専用MCPのツール結線。固定プロジェクト認証を違える経路や、Aの同名シェルへの代替は作らない。
- 検証では実プロセスのcwd・標準出力／標準エラー・終了値・枠、子グループの物理回収、回線切断の中断、結果が未確定なときの再送拒否を観測する。旧形式の設定や状態の引継ぎは使わない。
- 現行Gitの `runtime/git_history/process.rs` は `waitid(WNOWAIT)` で先頭PIDを保持し、グループ停止後に `Child::wait` で実親が回収する。同じ原理を共通の子グループ型に切り出せる。実行に必要なPATHとHOMEはBの実行環境から明示的に渡す候補とし、接続資格や一括の環境継承は行わない。
- `OperationPool` はインスタンスごとに1〜2枠を管理する。コマンドを現行の短時間ファイル処理の枠に入れると停止・状態操作を塞ぐため、実行用の独立インスタンスを使う候補がある。`Operation::wait` は期限・キャンセル時に物理完了より早く応答し、結果値を破棄する。その場合は `Cancellation::settled` と所有する出力値で消費側への物理完了を区別する。
- POSIXのプロセスグループで捕捉できる範囲と、実父として `wait` できる子を区別する。BのOSユーザー権限と別セッションに離脱したプログラムまでを隔離する機能ではない。既存の対話・常駐用途はペインの経路が担う。
- 結果の保持は、実行用 `OperationPool` の側で実子を回収してから専用の結果チャネルへ送る形を検討する。`Operation::wait` が先に期限や取消を返した場合も `Cancellation::settled` を使い、所有している仕事の物理終了と出力を判断できるようにする。短時間のファイル読取りの枠とは分ける。
- 出力の読み取りは、非ブロッキングの2本のFDを一つの `poll` で公平に読む。一定量ごとに中断・期限を調べる。子への環境はビルドやテストが依存するBのPATH・HOMEなどを許可項目として扱い、サーバのセッションやトークンの一括継承を避ける。
