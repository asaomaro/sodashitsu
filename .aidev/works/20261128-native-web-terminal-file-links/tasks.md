# タスク: 端末のファイルを開き、取得し、元の場所を使う

## 実装方針

端末出力から対象ファイルを確かめ、開くか取得し、ドロップ時には条件に応じて元パスを使う操作を一つのworkで受け入れる。五つのタスクをそれぞれ検証できる差分にし、既存の認証、PTY、SSH、入力FIFOを通して結合する。個別の部品だけで利用を受け入れられる境界はないため、別work・subworkへの分割は行わない。

[設計](design.md)の公開契約と[構造設計](architecture.md)の責務・所有を実装の基準とする。実装者は対象欄の既存Rust/Vueを直接読み、固定TypeScriptからは [調査](research.md) の機能アンカーに対応する箇所を読んで現行Rustへ結線する。新旧の互換や出力バイト一致を条件にしない。各タスクの検証と必要な独立点検の後に、rootがチェック更新と1タスク1ローカルコミットを行う。T5の固定コミットによるスモークは、そのコミット後のtest工程で消化する。

## 作業順序と依存関係

下の `依存:` に従う。共通DTO・対象所有・台帳を前提に、OS起動と配信の効果を確認してから、利用者の明示操作を配布Vueへ結線する。配信は直接HTTPの既知長と最終flushを先に成立させ、その同じ所有規則をSSHに通す。取得まで結合した配布候補で、一連操作を受け入れる。

## リスク / 留意点

- 対象識別・lookupと保持FDの読み取りを分ける。通常shellのcwdをエージェント報告に依存させない。元の論理名を照合し続け、変化後に別実体を読み替えない。既存の成果物・PJファイルの認可やパス型を広げない。
- 受付済みのOS起動とダウンロードを、HTTP応答・画面の切替・子の後日の終了だけで巻き戻さない。本文の生成、Bからの送出、Aからの送出、ブラウザー保存を区別する。Aの取消はBで検証した対象と所有WSを照合してから自身の配信を止める。
- UIの表示と入力先を現在のrun・接続・操作に結び付ける。元パスの照合と既存コピーは一つの入力ジョブで処理する。実行済みか確かめられないGETやopenerの自動再送を発生させない。
- 元リポジトリ、固定参照、稼働server・PTY・実state・実資格情報を変更しない。検証は隔離状態と専用fixtureで行う。

## テスト方針

- T1〜T4では変更に直接関係する試験だけを流す。Rustは既存release targetで `cargo test --release --locked` のcrate・テスト範囲を指定する。Webは該当する単体試験を選ぶ。タスクごとの全体cargo再ビルドや全体試験は行わない。整形確認は `cargo fmt -- --check` を使う。
- Web全体のunitと変更に関係するRust crateのunit・配布build・typecheckはT5の最終候補で一回にまとめる。`web build` に含まれるtypecheckを単独で再実行しない。配布用Web assetは一回の最終ビルドから生成し、コミット対象のassetとサーバーが実際に配信した内容を照合する。同じ差分の検証結果はtest・reviewでも再利用する。
- 不具合を修正して回帰試験を加える場合だけ、該当する修正箇所を戻して必要な試験で負の対照を取る。生の失敗出力、修正後の復元確認、正対照を記録する。負の対照で再ビルドする前に正対照のバイナリを保存して再利用する。新機能の正常・拒否の試験すべてをmutationで再実行する手順にはしない。新しいdebug・全量targetは増やさない。
- 実Chromiumの表示、操作、フォーカス、要求、ダウンロード管理と保存実体でE2Eを判定する。実PTYとB側の観測は対象と効果の照合に使う。固定待機やテスト用クライアントの受信だけで利用者側の反映を判定しない。[E2E規約](../../conventions/e2e-observe-browser.md) [回帰試験規約](../../conventions/regression-negative-control.md)
- T1〜T4は実装境界の独立 `taskcheck` を掛ける。T5の文書・テスト・スモーク入口と生成assetの照合は `cross` で扱う。T5の結合検証とcrossの後に最終候補をローカルコミットする。その後のtest工程で固定コミットを作業フォルダ外の別worktreeにチェックアウトし、候補に対応するrelease配布物で起動・対象経路のスモークを行う。同じ全体テスト一式をそこで重ねて流さない。最後に別コンテキストで全差分をレビューし、修正があれば該当差分を再レビューする。

## タスク

- [x] T1: 現在の端末が示す候補とドロップ元パスをサーバーで確かめる。DTO、通常shellを含む対象run/cwdの捕捉、候補lookup、アクション台帳と、通常ファイルの保持FDを提供する。
      対象: 新規 `crates/protocol/src/terminal_files.rs`、`crates/server/src/runtime/terminal_files/{mod,lookup}.rs`、`runtime/http/terminal_files.rs` の共通制御。既存 `panes/hub.rs::report_read`、`panes/owner.rs::Handle::directory_probe`、`panes/work_binding.rs::BindingScope::publish_run`、`crates/pty/src/linux/observation.rs::working_directory`、`crates/persist/src/operation.rs::OperationPool::start`、`crates/artifacts/src/{file,io}.rs::SelectedFile/IoOwner`、`runtime/http.rs::bounded_body` / 根拠: research A4, A5, A6, F24
      依存: なし
      AC: AC1, AC3, AC4
      検証: 実通常PTYのcwd、パス・URI・DTOとserialized応答上限、現在の認証・runを失った候補の拒否、URIと内容の照合、lookup2枠とFD枠の独立、preparedの用途・期限・終端枠、論理名の差替えと通常ファイルFDの読み取り、FIFO等を本文用に開かないことを、該当crate・実PTYの試験で確認する。実行中のlookup取消後も実収束まで枠を保持することを確認する。
      点検: taskcheck。現在の権限、実体の同一性、名前とFD、台帳とIO枠の所有。

- [x] T2: 同じマシンで対象ファイルとディレクトリを開く。実TCPに基づく自動判定と手動設定、用途検査、ローカルopenerの受付から子回収までを結ぶ。
      対象: 新規 `crates/server/src/runtime/terminal_files/opener.rs` と `runtime/http/terminal_files.rs` のinfo/open。既存 `runtime/transport.rs::accepted/connection`、`runtime/http/preview_origin.rs::AcceptedPeer`、`runtime/panes/operator_jobs.rs`、`runtime/panes/owner.rs::activate_owned`、T1のアクション台帳 / 根拠: research A2, A4, A8
      依存: T1
      AC: AC2, AC3, AC-I2, AC-I4
      検証: 隔離openerで通常ファイル・検索権付きディレクトリを一度開き、手動localとautoの違い、実行ビット・実行種別・対象差替えを確認する。未受付取消、受付後の応答喪失、2秒時点の非終端、spawn失敗と終了、4枠と停止後の独立回収を分ける。spawn未試行の `open_unavailable` と他の503・失敗を局所試験で区別する。
      点検: taskcheck。受付の境界、外部起動、取消・独立回収と結果分類。

- [x] T3: 手元とSSH先の通常ファイルを、対象固定の配布HTTPで有界に取得する。A/BのJSON制御、専用GETと物理チャネル、最後の書き込みと取消を結ぶ。
      対象: 新規 `crates/server/src/runtime/terminal_files/download.rs`、`runtime/machines/terminal_file_download.rs`、`runtime/http/terminal_files.rs` の専用GET。既存 `runtime/{transport.rs::serve/HttpDeadline,http/machines/relay.rs,machines/proxy.rs::request_once,bridge/dispatch.rs::admit/serve,bridge/stream.rs::MuxStream,bridge/mux.rs::PhysicalWrite}`、`crates/machines/src/control.rs::ChannelKind/CAPABILITIES`、T1の保持FDと台帳 / 根拠: research A5, A6, A7, F23
      依存: T1
      AC: AC2, AC3, AC-I2, AC-I4
      検証: 小型JSONと専用GETの許可、物理pin・Bの対象とWS、異なる対象での取消拒否、ヘッダー待ち・部分本文・B送出後A最終flush前の各取消を試す。空本文のヘッダーflush、固定長と中断、TLS後の公開HTTP guard、Bのmux最終flush、IO・idle・全体期限、停止と実収束を観測する。A側中断とB側送出結果を区別し、通常ファイルは本文の全量確保なしでattachmentになることを関連試験で確認する。
      点検: taskcheck。直接・A・Bの認可、書き込み・flush、取消、輸送結果、停止と枠の所有。

- [x] T4: Vueで端末の候補を選んで開くか取得し、手元の元パスまたはコピーを現在の端末へ渡す。通常端末と専用窓に同じ操作をつなぐ。
      対象: 新規 `web/src/terminal-file-links.ts`。既存 `web/src/terminal.ts::NativeDisplay/safeLink`、`protocol.ts::cells/Row`、`client.ts::inputDroppedFile/prepareFile/pump`、`dropped-file.ts::droppedFilePaste`、`machine-scope.ts::MachineTransport`、`main.ts` のdrop guard、`web/src/components/{TerminalPane,PaneView,WorkspaceSession,AgentTerminalWindow}.vue` / 根拠: research A1, A3, A7, A9, F22
      依存: T2, T3
      AC: AC1, AC2, AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: native幅・折り返しとOSC 8、HTTP(S)との分離、同一マシン設定、修飾クリックとキーでの確定、anchor一回、owned modalのfocusと元bindでの取消を関連試験で確認する。URIだけのdir、曖昧な同名・同サイズの組、copyへの切替、20秒・8192 byte、入力順・無Enterを試し、失効した応答や対象へ貼付・再送しないことを確認する。
      点検: taskcheck。画面・run・操作世代、明示gesture、取消とフォーカス、FIFOの入力所有。

- [x] T5: 配布版で一連の操作を受け入れ、利用手順と再実行用の検証入口を整える。
      対象: 新規 `web/tests/terminal-file-links.spec.ts` と隔離opener・大容量配信用fixture。既存 `web/tests/{machine-file-transfer,terminal-dropped-file,terminal-clipboard}.spec.ts`、`web/playwright.machine.config.ts`、`scripts/smoke` と `scripts/smoke_machine_ssh.py` の隔離起動、`docs/{web,machine-bridge}.md`、配布ビルドとその生成asset。全体検証の最小是正として `runtime/http.rs::edit_displayed_terminal_tab`、`runtime/bridge/local_tui/tests.rs`、`runtime/panes/tests/notification_ws.rs`（D23）、`web/src/client.ts::prepareFile` と対応unit（D24） / 根拠: research A1, A3, A6, A7, A9, F22, F23、実全体unit失敗とD23/D24
      依存: T4
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: 実Chromium、隔離OpenSSH・PTY・openerで、同一マシンのファイルとディレクトリ、AとBの同名別内容、SSHまたはremote設定での保存、空・256 MiBの本文、HTML非実行、元パスとコピーを確認する。保存の名前・サイズ・SHAを実体から確認し、256 MiBの検査も分割読み取りを使う。実キー・フォーカス・HTTP(S)と通常の端末入力、配信中の取消・停止・別対象、旧接続／認証の失効と再送抑止を確認する。全体試験・build/typecheck結果を記録する。固定コミットの別worktreeでの起動スモークは、T5を検証・cross後にコミットしてからtest工程で実施し、同じworkのtest-result.mdへ結果を追記する。
      点検: D23の共通HTTP是正とD24の元パス上限是正はtaskcheckを掛ける。文書・テスト・検証入口・生成assetの照合とタスク横断の不変条件はcrossに含める。他の製品修正が必要なら該当する実装タスクの差分として検証し、必要なtaskcheckを掛ける。
