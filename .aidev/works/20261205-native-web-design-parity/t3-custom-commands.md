# T3 独自コマンドの現行接続

現在の到達点: T3候補の配線と限定実操作・対象試験を完了。下の差分表は着手時の照合記録で、実績と残検証は`tasks.md`/`test-result.md`/D23を正とする。正式配布と独立最終reviewは継続。

対象は設定［キー］で管理者定義のコマンドに割り当て、フォーカス中の端末から `shell`、`pane`、`popup` を実行する一連の操作。T3 の設定と端末操作で扱う。対応する受入は requirements F1/F2、AC2、AC-I1〜I5。対象の棚卸しは [t3-settings-completion.md](t3-settings-completion.md) を参照。

## 固定 TS の契約

- `packages/server/src/commands/commandConfig.ts:12–16,35–90,130–161,183–241` は状態ディレクトリの `commands.json` 一件を読み、64 KiB、100件、ID は小文字・数字・`-`・`_` の最大64文字、ID 重複と未知項目を拒否。コマンドは空白のみ不可、改行を除く制御文字不可、最大4096文字。説明は任意、最大200文字。popup の寸法のみセル数 1–1000 または整数 1–100%。欠損は空一覧。無効ファイルは全件無効にして理由を出す。Unix は通常ファイル・所有者・書込権限を照合し、他者の読込み権限は警告。公開 DTO は実行文字列を除く。
- `CommandService.ts:86–188,190–302` は起動時と明示的再読込みで一覧を置き換え、遅い先行読込みの上書きを防ぎ、全接続へ更新を配る。実行時は pane・tab・workspace・cwd をサーバーから引き、cwd の確認待ちを挟んだ後にも ID を引き直す。表示専用 pane は拒否。引数は固定のシェル起動形式に管理者定義だけを渡す。`commandLaunch.ts` の Unix は PTY 用 `/bin/sh -c`、バックグラウンド `/bin/sh -lc`。Windows の node-pty 専用 quoting は当時も実機未検証。
- `shell` は標準入出力なし、最大16本、終了の通知なし。起動後は要求元の接続やサーバーの停止から独立する。 `pane` は右に分割、起動元の寸法で拡大表示し、元 pane・元 zoom を一時記録する。終了または明示閉鎖で戻し、既に移った利用者のブラウザフォーカスは応答で奪わない。再起動では通常 pane として復元する。原典 `SessionService.ts:1045–1082,1128–1154,1673–1691` と `SessionModel.ts:458–489`。
- `popup` は接続ごとに1個、tab に保存しない。元ブラウザだけが表示・入力・明示閉鎖でき、切断で停止する。 `CommandPopup.vue`、`popupSize.ts`、`CommandPopupSession.ts:48–128` は領域と実セルから寸法を計算（既定は半分、UI 最小10×3、要求範囲2–500）、起動応答前の終了を受け取り、待機中に閉じた場合は遅い成功で再表示せず止める。Esc・Tab・prefix も popup PTY に届く。終了コードの非0は通知。閉じる先が別ダイアログに変わった場合は端末へフォーカスを戻さない。

## 現行の入力と起動

**定義と一覧**。管理者の新規設定として `commands.json` と原典の宣言型の形を採用する。単一 schema の厳格な UTF-8/JSON、一意の ID、種類別の寸法と上限を Rust で検査する。 `runtime/storage.rs::StateFiles::work/read` と `BoundedFile/ReadPolicy` の親ディレクトリ・開いた file の検証を流用。実行可能設定を Unix で原典に合わせるなら、この読取りに限り所有者一致・他者書込み不可（`0o022`）、他者読込みありを警告し、既存の private state の読取り政策をそのまま保つ。読み直しは既存の state I/O に乗せ、Hub で一つの catalogue を差し替え、順序管理と watch を使う。拒否時は空と値を含まない理由、missing は通常の空。起動失敗・警告・監査ログ・公開応答に定義本文を入れない。

**wire と認証**。通常 native WS に `custom_commands_list`（接続中の一覧変更も購読）、`custom_commands_reload`、`custom_command_run`、`custom_command_popup_close` の小さな typed 契約。変更通知には最新の一覧または改訂を含め、再接続時は list を取り直す。run は定義 ID と、表示時に得た一覧改訂、既存 `terminal_launch::Source` 相当の起点 pane/run/稼働状態を受け取る。popup の場合に限り測定済み rows/cols と閉鎖に使う起動照合 UUID。応答は種類、pane/run や popup の端末 ID・寸法、または既存の拒否・結果不明。依頼に実行文字列・任意引数・cwd・環境指定を許さない。 `ws.rs` の普通のブラウザ接続を `ConnectionGrant::normal_session` と actor 経路外の条件で確定し、Hub の実際の Job/owner でも conn と source を再確認する。 `terminal_launch.rs::launch_source` の既存 cwd 照合を小さく共用し、開いた場所や起動時既定へ戻る通常の規則を使う。接続・source run と定義世代は待機後の実 spawn 手前でも照合する。 `run_environment` を基礎に認証用の継承値を落とし、起点の UUID・cwd・コマンド ID をサーバーで組み立てる。通常 pane 固有の capability と環境はモデルに追加される `pane` 種だけに与える。

| 起動種 | 流用する所有経路と残る実装 |
|---|---|
| `shell` | 現行 task の受付・起点照合と bounded なブロッキング起動の形を使う。予約・ProjectExec の履歴、出力 capture、deadline は持ち込まない。Linux ではセッションを分離した子、固定 `/bin/sh -lc`、標準入出力 null で起動し、OS spawn の成否が分かった時点で報告。候補は最大16本の許可を先に確保し、起動と `Child::wait` を担当する短い関数に渡すこと。待ち手には daemon の async runtime が止まるのを待たせない bounded OS thread を用い、稼働中の子は回収し、daemon プロセスが終了すれば独立した子は OS に引き継がれる。 `ChildGroup::finish/Drop` は group を停止するため shell の所有には使えない。直接 `Child` を捨てるだけでは daemon 稼働中の子を回収できない。server shutdown を待つ/kill する方式を選ぶ場合は原典との差として明示する。 |
| `pane` | Hub で元 pane と元 zoom を控え、domain の split と zoom を一つの `Change` 候補に適用。 `panes/topology.rs::apply_change_inner` にこの一件の内部 `SpawnSpec` を渡し、`owner::PreparedStart::activate_checked` の PTY 起動と rollback、既存 `StateFiles` publish を使う。通常の保存モデルには復元用の cwd・通常 shell と UUID を置き、実行本文や起動引数を保存しない。元の寸法を `Geometry` から取る。初回 spawn が確実に失敗した場合は split を公開しない。原典の起動猶予中の早期非0は起動失敗、即時正常終了はレイアウトを残さない。通常 owner の `completion()` watch と同じ run の一時記録で終了・閉鎖を一回処理する。 `ClosePane` の候補へ同じ tab に残る源と以前の zoom を戻す処理を合成し、一回保存。新たな別 tab/workspace 選択を global focus で巻き戻さない。明示 pane/tab/workspace close と競合したら既存の停止・保存経路を勝たせ、一時記録を回収。 |
| `popup` | Hub に起動元の物理接続単位の1枠（starting/live）を置き、既存 spawn 許可・render budget と `owner::Handle` を共有。普通の pane UUID/run 形式だが snapshot のモデルや通常 restart/resize/transfer 操作には載せない。既存 WS の `PaneSubscribe` と `PaneInput` が ephemeral endpoint を引く箇所だけ、同じ接続・pane/run を照合して既存 `observe/input` に渡す。ACK・rows・描画 FIFO と確定入力キューは現行と共用。owner の終了を既存 watch で受け、出力の購読前でも終了通知を起動元に一回届ける。closed イベントが応答より先でも原典の早期通知控えで閉じられるよう、同じ起動照合 ID を通知に含める。応答を待つ間の閉鎖や開始結果不明後の閉鎖はこの ID で対象を限定。切断・権限失効・shutdown は既存の connection stop signal と owner の stop/join を使う。 `PaneSubscribe` の跨ぎ、通常ビューのマップへの登録、別接続への通知を許さない。 |

PTY の 2–500 の起動寸法は `Geometry` と terminal 側の上限で二重に確認し、popup には launch 後の resize 権限を付けない。先着の起動と終了を認証済み Job が所有し、HTTP/WS の待機取消や失敗した応答で後始末を落とさない。検証前の拒否と受理後の `outcome_unknown` を区別し、未知の run を自動再実行しない。 `pane` の publish 後に保存確認が不明でも既存 `AppReport` に従い、存続する run を勝手に二重起動・rollback しない。 `shell` の detached は OS spawn を確認して成功を返し、終了はブラウザへ公開しない。

一時 `pane` の明示閉鎖と exit では同じ復帰候補を使う。tab/workspace 全体の閉鎖や古い run の終了は復帰を起こさない。元 terminal の寸法は既存 owner の frame から取得し、停止中など観測できない場合は通常の既定寸法を使う。原典の起動猶予は早期終了の分類を参照し、Node の待ち時間は移植しない。 `SessionService::isTransientPane` と同様、一時 run は通常のグラフ投影で新ノードの対象から外す。popup の初期 `QueryContext` は起動元の通常ブラウザが報告済みの配色を既存テーマ経路から使う。

**採用 Vue**。 `native-main.ts` の `refreshCommands` 呼出し、 `KeySettings`、keymap の catalogue、 `ActionDispatcher::runCommand/reloadConfig` と設定保存を活用し、candidate の port を上の現行 wire に結ぶ。 `pane` は現行ドキュメント/ビューの照合と既存 `holdInput` で新 pane が現在も存在するときだけ入力・フォーカスを引き渡す。 `CommandPopup.vue` と `CommandPopupSession` は引き続き寸法と接続中の opening/closed、UI の入力隔離を所有する。描画は `web/src/client.ts` の非通常ビュー用レンダーコールバック（移動の provisional attach と同様に ready/paint/ACK を監視）と `NativeDisplay` に渡す。既存 `Client.input/inputEntry` は通常 `active` pane を要求する。popup 専用 port が発行した現在の attach/connection/run と paint の組に限って同じ FIFO に通し、通常 `active` や resize 資格の変更は避ける。閉鎖時は未送信入力と購読を破棄し、既存の復帰先が今も有効で同じ dialog のときだけ focus する。

## 実装アンカーと受入

- Rust は `crates/protocol` の独自コマンド型、 `runtime/storage.rs` の読み口、 `runtime/ws.rs` と `panes/{mod,hub,topology,terminal_launch,owner}.rs` の既存公開・起動・停止・送受信。専用の定義・起動処理を一つの runtime モジュールへ置く。元 `commandConfig.test.ts`、 `CommandService.test.ts`、 `commandLaunch.test.ts`、 `composeServer.commands.integration.test.ts`、 `SessionService.test.ts` の起動/即時失敗/戻り先群を契約に使う。現行 `panes::terminal_launch`、 `revision_state_tests`、 `owner::task_tests` の起点交代・spawn/保存/停止の fixture を再利用する。
- Web は `web/src/client.ts`、 `web/candidate/native-connection.ts`、採用 `CommandPopupSession.ts` の描画 port と `ActionDispatcher.ts` の結果投影。元 `KeySettings.test.ts`、 `ActionDispatcher.test.ts`、 `CommandPopupSession.test.ts`、 `CommandPopup.test.ts`、 `popupSize` の該当ケースを現行入力と早期終了へ対応させる。
- 代表実操作は隔離状態ディレクトリに三種類の無害な定義を置き、通常ブラウザで一覧→キー割当→実行。 `shell` は起点 cwd/環境の目印を private fixture に一度だけ出す。接続を切っても実行完了し、原典どおりなら通常の server 停止後も完了する。 `pane` は別 pane/run の実出力、右 split と zoom、exit 後の元フォーカス/zoom を観測。 `popup` は実寸法・実出力・Esc/Tab/prefix の入力を観測し、元 pane に漏れないこと、別接続の入力・閉鎖拒否、起動元切断で回収、即時終了と待機中閉鎖で次に起動できることを確認する。再読込みでは削除・不正ファイルの空一覧を別接続でも観測し、古い割当や改訂で spawn しないこと、本文が応答に出ないことを確認する。
