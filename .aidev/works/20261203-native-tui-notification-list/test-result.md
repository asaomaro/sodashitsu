# 検証記録：ワークスペースをまたぐ端末の未処理通知

## 状態

T1・T2の関連Rust344件と独立点検、およびT3の通常配布候補による実TTY・配布Vue・実SSHの結合検証を完了。正式な外部worktree smoke（v5の5本と変更経路v6）・cross R2・fresh最終R3まで通過。最終指摘2件を修正し、残指摘0。台帳はdeliverで同期する。

## T1 — protocol/server

rootがsourceを読み、実装担当のSTOP後に整形した。整形前freezeはt1-author-v1、整形後候補はt1-formatted-v1（1840 inputs、manifest SHA256 `055c91b1e91edd6b4fab1bcbe14639fa8683f8ed76dc2bfb09e99ea8b927ec0c`）。独立T1 R1は指摘0件。実行中はsource変更なし。

- `cargo fmt` — exit0、7.835秒。整形のためのsource変更として次のfreezeと区別。
- `cargo fmt -- --check` — exit0、8.633秒。 [記録](evidence/t1-fmt-check-v1.json)
- `cargo test --release --locked -p sodashitsu-protocol --features json notifications::` — exit0、33.254秒、関連通知21件pass/failed0。フィルターに一致しない他の試験を実施済みとしない。 [出力](evidence/t1-protocol-v1.log) [実行記録](evidence/t1-protocol-v1.json)
- `cargo test --release --locked -p sodashitsu-server --lib notification` — exit0、513.052秒（最適化build8分22秒、試験9.52秒）、関連33件pass/failed0。既存workspaceの通知、共有判断、横断の取得・解除・置換・ログアウト、global世代の零購読回収を含む。 [出力](evidence/t1-server-notifications-v1.log) [実行記録](evidence/t1-server-notifications-v1.json)

T1の重複を除くRust検証は54件（protocol21 + server33）。実行後にも同一source hash/modeを確認した。通常配布バイナリによる結合受入はT2以降であり、この数に含めない。

## 旧通常候補と今後の結合検証

旧通常バイナリは前workで検証済みのsoda/sodactlをSHA照合して保存した。新規buildではない。 [来歴](evidence/baseline-normal.json) 本workの新しい通常候補はまだ作成していない。T2の製品候補確定後にbuildし、実TTY・配布Vue・登録SSH先の回帰、旧通常候補の実アサート失敗と同じ固定正例の再実行、コミット済み外部worktreeの正式smokeを行う。

## T2 — 初回コンパイル

実装者STOP後、t2-author-v1を固定してroot整形（exit0、6.578秒）。t2-formatted-v1（1842 inputs / manifest SHA256 `4d04fd7f189648fbab9346b81f07957a3f7ab02a0292af6f0461470630996c4c`）で `cargo test --release --locked -p sodashitsu-tui` を実行したが、21.178秒、exit101。新規Inbox::replyのifブロックでbool返却後のセミコロンが欠け、E0308となった。試験はまだ実行されておらず、これを負対照や退行の実アサート失敗と数えない。 [出力](evidence/t2-tui-tests-v1.log) [記録](evidence/t2-tui-tests-v1.json) 実行後source hash/modeは一致。

## T2 — 修正済み候補

新規処理のコンパイル修正に加え、root一次点検で表示IDの衝突識別と解除応答の対象照合を補った（decisions D5/D6）。実装者STOP後のroot整形はexit0、5.000秒。t2-formatted-v2（1842 inputs / manifest SHA256 `a51f6976e3bb089b1e954a6afdb1a874986af6e19f8c860f08adebab10815a73`）で検証した。

- `cargo test --release --locked -p sodashitsu-tui` — exit0、72.383秒、全290件pass/failed0/ignored0（実試験2.45秒）。 [出力](evidence/t2-tui-tests-v2.log) [実行記録](evidence/t2-tui-tests-v2.json)
- `cargo fmt -- --check` — exit0、6.529秒。 [記録](evidence/t2-fmt-check-v2.json)
- T2独立R1 — CHECK ok / FINDINGS 0。検証後もsource hash/mode一致。

重複を除く現在のRust試験は344件（protocol21 + server33 + TUI290）。T1server/protocolの製品sourceにT2で変更はなく、全体試験を重複実行していない。通常バイナリと実PTY・配布Vue・SSHの結合、旧通常の実アサート失敗、正式smoke、cross/fresh finalは引き続き未実施。

## T2の通常配布候補

`cargo build --release --locked -p sodashitsu-server --bin soda -p sodactl --bin sodactl` はexit0、243.278秒。commit `68fd054c`、t2-formatted-v2のsource hash/modeを再確認してから通常のsoda/sodactlを固定ペアへコピーした。 [build記録](evidence/t2-normal-build-v1.json) [通常候補](evidence/candidate-t2-normal-v2.json) 以降の結合検証はこの同じ候補を使用し、T3の試験・案内変更だけで製品を再buildしない。

## T3 — 最初の基本経路の試行

T3 basic v1（1843 inputs / manifest SHA256 `737022671cf24024b14515e28e6bf4cc4c62a9af90505d21c73a07628adb79c9`）を固定し、通常候補t2-normal-v2で実TTY起動。2.397秒、exit1。利用画面に他workspaceの通知1件とw/t/p IDが実描画されたが、nameのアサートは失敗した。原因はfixture.outerの子が48x12を設定する前に親から90x24へresizeしていた競合で、実画面は48x12、観測器だけ90x24となっていた。これは初期寸法のfixture不一致であり、製品の退行や旧通常バイナリの負対照と数えない。 [出力](evidence/t3-basic-positive-v1.log) [記録](evidence/t3-basic-positive-v1.json) 実行後source hash/mode一致、製品sourceはT2から不変。

## T3 — 初期寸法を揃えた固定候補の実TTY

outerの子で初期寸法を指定するようfixtureを修正し、t3-basic-v2（1843 inputs / manifest SHA256 `1ed88a37cd2bd3f44ae96bd1e44896f504f9b5518e1fa392b56f196006ae2caf`）で実施。製品sourceはT2と不変。

- basic正例 — exit0、2.283秒。Bの通常TUIからAの通知・所属を実描画し、Enterで共有判断を変えず、同runと前後のシェルPIDを照合した。Aのprivatefileへ通常入力が届き、Bのreceiptは初期文字のみ。 [記録](evidence/t3-basic-positive-v2.json)
- 第一段full正例 — exit0、2.495秒。新しいA/Bの同名通知を発生順で読み、Betaの正確な通知を先送り・Delete対応済み。狭幅で確定を止め、括弧付き貼付が判断・通常PTYに漏れないことを確認。 [出力](evidence/t3-full-positive-v2.log)
- 旧通常候補basic — exit1、9.642秒。fixtureの起動・現在通知取得・通常B表示後に、新しい横断一覧の表示アサート `outer PTY did not display b'Notifications (1)'` が失敗。setup/compilerの失敗ではない。 [出力](evidence/t3-old-basic-negative-v2.log)
- 同じ保存済み修正候補basic再実行 — exit0。再build無し。 [記録](evidence/t3-basic-fixed-replay-v2.json)

実行後source hash/modeと両候補のbinary SHA/modeを照合した。 [バイナリ照合](evidence/t3-binary-integrity-v2.json) 旧候補での最終負対照は、captionだけの相違に依存しない対象IDアサートでも再確認する。Vue・SSH・再接続等を含むT3全体と正式受入はまだ完了していない。

## T3 — VueとUnix中継の最初の結合試行

候補t3-broad-v1（1845 inputs / manifest SHA256 `75cc122330bbb560225c1bc53ca77c94e1de74670c070e17c33f99301c3a50a3`）、同じ通常固定ペア。実行後source hash/mode一致。

- Vue full v1 — 16.557秒、exit1。実ブラウザーによるTUI→Vue先送り→Vue対応済み、Vue先送り→TUI対応済みまで到達したが、child終了のwaitが10秒でTimeoutExpiredとなった。Node側のreadline/stdinの終了を調査・修正する。全full成功としない。 [出力](evidence/t3-vue-full-v1.log)
- ordinary Unix transport v1 — 18.052秒、exit1。op1 leaseと独立したop2管理WSの物理切断、再接続の新peer/watch、ターゲットconfirm保留中のキーとpaste隔離は通過した。unknown判断のレシートrelease直後のEsc復帰でマーカーを待てず、TUIの新しいフレームと操作の順序を調査する。資格失効シナリオは未到達。 [出力](evidence/t3-transport-v1.log)
- 現在sourceの既存test-only workspace_tab_smoke relay — release build exit0、1.667秒。通常配布ペアの再buildではない。現在TUI libの旧scope回帰用fixtureとして保存した。 [来歴](evidence/current-relay-v1.json)

## T3 — 結合候補v2の未通過記録

t3-broad-v2（1846 inputs / manifest SHA256 `b738fdad2fb03d1c9403304261c14a96ec77dbddfc5965325a96300758692f35`）。全試行終了後にsource hash/mode一致を確認。通常候補はT2と同じ固定ペア。以下はいずれも未通過であり、受入済みには数えない。

- Vue full v2 — exit1、14.311秒。最初の横断表示・同run/PID入力、相互判断、並び・消失・狭幅等は通過。2度目の通常TUI起動後の一覧 `Notifications (1)` の観測でtimeout。 [出力](evidence/t3-vue-full-v2.log)
- transport v2 — exit1、11.524秒。物理再接続、confirm保留中の入力隔離、unknown判断の非再送と解除までは通過。実local資格logout直後のclient送信を一切認めないassertが失敗。server受入/拒否・永続判断・client失効認識の境界を調査する。 [出力](evidence/t3-transport-v2.log)
- membership v1 — exit1、22.599秒。別の通常TUIの起動後、Move paneの画面が開かなかった。移動自体と古い選択解除の受入には未到達。 [出力](evidence/t3-membership-v1.log)

実装担当は試験fixtureのsource読解と修正のみを再開。rootの実行検証と並行して製品sourceを変更しない。

## T3 — 結合候補v3と既存経路

t3-broad-v3（1846 inputs / manifest SHA256 `c1a61f10649befe18c4560cb39f646329f7798cd11cf0ed6dc8e3445a8864162`）、実行後hash/mode一致。同じ通常候補を使用。

- t3-vue-full-v3 — exit1、12.972秒。[出力](evidence/t3-vue-full-v3.log)
- t3-transport-v3 — exit0、12.235秒。[出力](evidence/t3-transport-v3.log)
- t3-membership-v2 — exit1、22.968秒。[出力](evidence/t3-membership-v2.log)
- t3-existing-list-v1 — exit0、7.554秒。[出力](evidence/t3-existing-list-v1.log)
- t3-existing-decisions-v1 — exit0、11.476秒。[出力](evidence/t3-existing-decisions-v1.log)
- t3-ssh-tty-v1 — exit1、12.994秒。[出力](evidence/t3-ssh-tty-v1.log)

transportの切断・confirm前の入力隔離・unknown非再送・local資格logout後の接続終了と判断不変更は通過。既存の現workspace待機一覧、固定tabのscope、現TUIライブラリのrelay、判断保存とserver再起動も通過。fullは今回は初回A復帰後の再OPENで未到達。membershipは第二viewerのouter I/O終了を確認し未通過。SSHの固定実Codex完了1回は確認したが、TUI経路が旧help文字列を期待して停止し、SSH全経路を成功としない。残るfixtureの原因をsourceと実画面から調査中。

## T3 — 描画・入力準備とPTY排出を分けた候補v4

t3-broad-v4（1846 inputs / manifest SHA256 `91e2d8ff71c033205998c5888fd3af89b139fb0d2f60c700b0f3b66b2196ac98`）、試行後source hash/mode一致。製品入力はT2から不変、通常・旧通常・relayのSHA/modeを照合。 [照合記録](evidence/t3-product-and-binary-integrity-v4.json)

- t3-vue-full-v4 — exit0、7.423秒。[生出力](evidence/t3-vue-full-v4.log)
- t3-membership-v3 — exit1、4.793秒。[生出力](evidence/t3-membership-v3.log)
- t3-ssh-tty-v2 — exit0、4.962秒。[生出力](evidence/t3-ssh-tty-v2.log)
- t3-identity-basic-positive-v1 — exit0、2.247秒。[生出力](evidence/t3-identity-basic-positive-v1.log)
- t3-identity-old-negative-v1 — exit1、1.932秒。[生出力](evidence/t3-identity-old-negative-v1.log)
- t3-identity-fixed-replay-v1 — exit0、2.347秒。[生出力](evidence/t3-identity-fixed-replay-v1.log)

配布Vueの自身のWS・DOMによる双方向の判断、TUI通常再起動後の先送りの再取得、実server再起動後の保存判断保持と旧run拒否が通過。固定実Codex0.172.0によるローカル完了1回と通常TUIから同runへ実入力する経路が通過。membershipは実際の移動・旧選択解除と旧r/Enter拒否を通過し、新tab詳細の描画途中でp詳細のassertを行ったため未通過。footerまで待つ試験修正のみを継続。

最終負対照はcaptionより前の実ID・名前アサートで失敗した。旧通常候補は通常起動し、同じhelpを表示したが、他workspaceの対象行が無い。raw出力抜粋：

```text
assert any('SAME_PANE' in line and target['workspace_id'][:8] in line for line in frame), frame
AssertionError: ['Waiting for input (0)', '', ..., 'd defer r']
```

完全な生出力はリンク先に保存。同じ保存済み修正候補で再buildなしに再通過。コンパイル・setup失敗やcaption変更だけを負対照にしていない。

## T3 — 残る結合検証の通過

t3-membership-v4（1846 inputs / manifest SHA256 `ed04b5ec0c77eadd83f88e0ead10d20d34c68f17f8b7c740cc6541739db16e91`）、実行後source hash/mode一致。製品はT2の同じ保存済み通常ペア。

- membership v4 — exit0、4.153秒。別の通常TUIで選択中の実ペインを新tabへ移動。第一TUIで古い選択が外れ、旧r/Enterが判断・入力を変えず、選び直すと新tabの完全なw/t/p詳細から同run/PIDへ入力できた。 [生出力](evidence/t3-membership-v4.log)
- SSH scope v1 — exit0、20.819秒。実 `/usr/bin/ssh` とprivate試験SSH server、隔離した固定実Codex0.172.0・loopbackモデルを使用。attachされた機器の待機live/current/subscribe/state、local完了を公開しないこと、直接通知確認の拒否を確認。 [生出力](evidence/t3-ssh-scope-v1.log)

`--tty`はローカル完了からTUIで同runへ戻る別経路であり、実SSH経路そのものとは区別した。今回の`--ssh`通過をもって登録先の通知scope回帰を確認した。

## 受け入れ基準ごとの判定（正式smoke前）

| AC | 検証 |
| --- | --- |
| AC1 | protocol21/server33/TUI290：有界64件、shape・revision・古い購読・失効・未知時刻・ID/制御文字。実fullで別workspaceの同名・順序・所属を描画。 |
| AC2 | 実fullでd/r/Deleteと配布Vue自身のDOM/WSを相互照合。basicでEnter前後の判断不変。transportでunknown更新の非再送。 |
| AC3 | 実PTYの同run/シェルPIDと入力先、membershipの所属変更による旧選択解除、transportのconfirm前キー隔離・logout後不変。 |
| AC4 | fullの通常TUI再起動と実server再起動、transportの物理WS再接続とlocal資格logout、T1/T2の旧世代・所有単体検証。 |
| AC5 | 既存一覧・判断回帰2本、配布Vueの実画面、実SSH通知scopeとlocal完了TUIの別検証を通過。 |
| AC-I1 | 通常Ctrl+B Shift+O/Escと一覧再取得、T1/T2の初回/解除/不完全/遅延境界、実再接続。 |
| AC-I2 | 実fullの明示判断・行消失・並び替え、membershipの旧確定拒否、transportの受理済みunknown非再送。 |
| AC-I3 | TUI単体に加え、実fullの90×6で1行だけ表示しPageDownで画面外の別workspace行へ、PageUpで元行へ移動。w/t/pと完全footerを確認しEsc取消→通常画面→一覧再表示を実施。 |
| AC-I4 | 実Enterの同run/PID入力、transportのターゲット描画/confirm保留中隔離、membershipの所属変化。 |
| AC-I5 | TUI入力単体に加え、実fullの最初の90×24一覧へSGR press/release/wheel報告を注入し、行選択・w/t/p・共有判断・focusと、実際の通常入力先Bのraw receiptが不変であることを確認。実full/transportの貼付・確認前キー隔離も確認。 |

## 未検証の穴（skip / 環境不足）

- 対象はLinuxのローカル通常TUI。登録先の既存scopeは実SSH回帰で確認したが、遠隔の横断一覧や他OSを新規受入していない。
- 実Codexはprivate HOME、loopbackモデル、--no-daemonの固定0.172.0のみ。実アカウント・外部モデルサービス・稼働中PTY/state/資格を使っていない。
- 性能の新規実測は行っていない。zero-watch時の弱参照回収/走査停止はserverの関連試験で確認した。
- 外部worktree正式smokeと独立cross/fresh finalの結果は次節に記録する。

## 起動確認（smoke）— 初回正式試行は未通過

最初のdriver起動v1はrootがhead引数を誤指定し、head一致の事前条件で停止した。製品・試験は未起動、負対照/検証通過には数えない。正しい完全SHAで再起動したv2は、コミット`37b8d81ebfe9cf3059ab456392dc3078ca129cc7`の外部worktreeを使用。

```text
$ aidev smoke # root driver selects 5 work-scoped external-WT commands
ok cross-workspace visible identity, Enter unchanged decision and input on the same run
ok ordered same-name rows, defer, resize guard, paste fence and Delete
ok TUI restart restored the deferred row; server restart did not revive the old run
ok reconnect replaced inbox watch and fenced input before target confirmation
File "scripts/smoke_terminal_notification_inbox_transport.py", line 142, in main
  end = drawn(terminal, start, 1)
AssertionError: outer PTY did not display b'Notifications (1)'
smoke: fail (exit 1, 5 本)
```

[完全な生出力](evidence/formal-smoke-v2.log) [入力固定とfinally復元の記録](evidence/formal-smoke-v2.json)。25.085秒、aidev exit4。全source/runtime/HEAD/binaryの前後一致とconfig bytes/mode復元は確認。third viewerの起動だけ実input-ready同期が欠けていたためcodingへ差し戻す。既存5本のうち全てを実行した扱いにしない。

third viewer起動でも実B入力のreceipt Cを待つ2行のfixture修正後、transport v4はexit0、11.880秒。同じ通常固定ペア、source hash/mode一致（manifest `5b88dca22e516cb0e89f9783745c7a259bb50c4d4f6ea5d227bd6e58d552bc47`）。[生出力](evidence/t3-transport-v4.log)。製品sourceは未変更。次の正式smokeはこの修正をコミットした外部worktreeで行う。

## 起動確認（smoke）— 修正後の正式通過

commit `f122b98a215ab136c56302161a6d611458faeedb` を作業フォルダ外のdetached worktreeへcheckoutし、同じ保存済み通常ペアで実行。製品の再buildなし。選択した5本はすべて通過、66.712秒。source1846件・aidev runtime67件・通常binary・HEADの前後一致、config bytes/modeのfinally復元を確認。 [実行記録](evidence/formal-smoke-v3.json)

```text
smoke: 20261203-native-tui-notification-list
$ cd /tmp/sodashitsu-inbox-smoke-37b8d81e && ./scripts/smoke --tui-notification-inbox
ok cross-workspace visible identity, Enter unchanged decision and input on the same run
ok ordered same-name rows, defer, resize guard, paste fence and Delete
ok TUI restart restored the deferred row; server restart did not revive the old run
ok reconnect replaced inbox watch and fenced input before target confirmation
ok logout closed the local connection; 0 in-flight writes made no decision; independent login active
ok moved selected pane changed tab, invalidated old selection, and reopened same run
$ cd /tmp/sodashitsu-inbox-smoke-37b8d81e && /usr/bin/python3 -B scripts/smoke_terminal_waiting_list.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/candidate-t2-normal-v2/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/candidate-t2-normal-v2/sodactl
ok live labels and a background update kept the same list, and physical restoration fenced old input
ok Enter selected the same real waiting run across tabs and again within the selected tab
ok a retired wait could not activate an old row and retained the same displayed run
ok an explicit tab kept its scope and ordinary input
$ cd /tmp/sodashitsu-inbox-smoke-37b8d81e && /usr/bin/python3 -B scripts/smoke_terminal_waiting_decisions.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/candidate-t2-normal-v2/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/candidate-t2-normal-v2/sodactl /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/current-relay-v1/workspace_tab_smoke
ok real default TUI and another authenticated screen each deferred and resolved an exact notice, narrow IDs and input fences held
ok idle reconnect retained decisions; a lost receipt kept d/r disabled, another screen still updated the same live view, and ordinary input recovered
ok the three exact waiting decisions persisted across a real server restart
$ cd /tmp/sodashitsu-inbox-smoke-37b8d81e && /usr/bin/python3 -B scripts/smoke_ssh_notification_projection.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/candidate-t2-normal-v2/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/candidate-t2-normal-v2/sodactl /home/asaomaro/.codex/packages/standalone/releases/0.172.0-x86_64-unknown-linux-musl/bin/codex --tty
Codex 0.172.0: completed exactly once for the same workspace, pane, and run
TUI: opened the completed notification and typed into its original Codex run
$ cd /tmp/sodashitsu-inbox-smoke-37b8d81e && /usr/bin/python3 -B scripts/smoke_ssh_notification_projection.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/candidate-t2-normal-v2/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/candidate-t2-normal-v2/sodactl /home/asaomaro/.codex/packages/standalone/releases/0.172.0-x86_64-unknown-linux-musl/bin/codex --ssh
Codex 0.172.0: completed exactly once for the same workspace, pane, and run
attached projection live/current/subscribe/state and direct rejection OK
smoke: pass (exit 0, 5 本)
```

初回失敗のv2記録を保持し、今回の成功で上書きしていない。重複を除くRust試験344件に、smokeの反復を足して水増ししていない。cross R2は指摘0、fresh final reviewは次工程。Linuxローカル通常TUIと既存SSH scope以外の受入範囲は据置。

## 最終レビュー指摘の実PTY補強

page-mouse v1 — exit0、7.450秒。90×6で通知2件のうち1行だけ見える状態を作り、PageDown→画面外のA行、SGR press/release/wheel注入後の選択・判断・入力不変、PageUp→B行、Esc取消→通常A→90×24の一覧へ再表示し、既存Vue/判断/再起動シナリオまで通過した。完全なw/t/pとREADYfooterを受け取ってから解析し、対象runも照合した。 [出力](evidence/t3-page-mouse-v1.log) [記録](evidence/t3-page-mouse-v1.json) manifest `8e05c26aea898c17db18fbcee8602396cd0fdb4cb00c0bfe252e4c4e62b9a602`、実行後source hash/mode一致。製品と通常binaryは同じT2候補。fresh final R1のshould1はこの実検証で修正し、正式smokeとR2再点検へ進む。

## 起動確認（smoke）— ページ/マウス補強後の正式試行

commit `1cb2538c43eaa89c2c07dd2531ed6fc7daf1fca4`、source/runtime/binary/HEAD前後一致とconfig復元を確認。新しい実ページ/マウスを含むfull・transport・membership、既存一覧・判断保存は通過。localCodex TTYの初回起動の入力同期漏れにより、以下で未通過。53.529秒、aidev exit4、最後のSSH scopeは未実施。 [生出力](evidence/formal-smoke-v4.log) [固定記録](evidence/formal-smoke-v4.json)

```text
File "scripts/smoke_ssh_notification_projection.py", line 79, in open_tty
  point = terminal.until(b'd defer r/Delete resolve Enter open Esc close', terminal.until(b'Notifications (1)', start))
AssertionError: outer PTY did not display b'Notifications (1)'
smoke: fail (exit 1, 5 本)
```

対象fixtureのoriginal raw paneでも、初回の実入力receiptを確かめてからOPENするよう修正する。既に通過した各経路を根拠なく再実行するだけでは済ませず、未同期を修正する。

local-TTY v3は通常のraw pane入力receipt後に一覧を開き、移動先の改行なし文字列を実端末画面で観測するまで有界に確認した。exit0、4.341秒、manifest `13504ac8c884150241d56708883727055acad4ded4a6077059e14919dfc717fc`、実行後hash/mode一致。[出力](evidence/t3-local-tty-v3.log)。fixtureの入力準備を補い、製品の入力ガードを緩めていない。

## 起動確認（smoke）— v5正式通過

commit `8132a1fea765237c79a603b750d30f66dd69621a`、67.354秒、5/5本exit0。source/runtime/binary/HEAD前後一致とconfig復元を確認。[記録](evidence/formal-smoke-v5.json)

```text
smoke: 20261203-native-tui-notification-list
$ cd /tmp/sodashitsu-inbox-smoke-37b8d81e && ./scripts/smoke --tui-notification-inbox
ok cross-workspace visible identity, Enter unchanged decision and input on the same run
ok ordered same-name rows, defer, resize guard, paste fence and Delete
ok TUI restart restored the deferred row; server restart did not revive the old run
ok reconnect replaced inbox watch and fenced input before target confirmation
ok logout closed the local connection; 0 in-flight writes made no decision; independent login active
ok moved selected pane changed tab, invalidated old selection, and reopened same run
$ cd /tmp/sodashitsu-inbox-smoke-37b8d81e && /usr/bin/python3 -B scripts/smoke_terminal_waiting_list.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/candidate-t2-normal-v2/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/candidate-t2-normal-v2/sodactl
ok live labels and a background update kept the same list, and physical restoration fenced old input
ok Enter selected the same real waiting run across tabs and again within the selected tab
ok a retired wait could not activate an old row and retained the same displayed run
ok an explicit tab kept its scope and ordinary input
$ cd /tmp/sodashitsu-inbox-smoke-37b8d81e && /usr/bin/python3 -B scripts/smoke_terminal_waiting_decisions.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/candidate-t2-normal-v2/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/candidate-t2-normal-v2/sodactl /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/current-relay-v1/workspace_tab_smoke
ok real default TUI and another authenticated screen each deferred and resolved an exact notice, narrow IDs and input fences held
ok idle reconnect retained decisions; a lost receipt kept d/r disabled, another screen still updated the same live view, and ordinary input recovered
ok the three exact waiting decisions persisted across a real server restart
$ cd /tmp/sodashitsu-inbox-smoke-37b8d81e && /usr/bin/python3 -B scripts/smoke_ssh_notification_projection.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/candidate-t2-normal-v2/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/candidate-t2-normal-v2/sodactl /home/asaomaro/.codex/packages/standalone/releases/0.172.0-x86_64-unknown-linux-musl/bin/codex --tty
Codex 0.172.0: completed exactly once for the same workspace, pane, and run
TUI: opened the completed notification and typed into its original Codex run
$ cd /tmp/sodashitsu-inbox-smoke-37b8d81e && /usr/bin/python3 -B scripts/smoke_ssh_notification_projection.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/candidate-t2-normal-v2/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/candidate-t2-normal-v2/sodactl /home/asaomaro/.codex/packages/standalone/releases/0.172.0-x86_64-unknown-linux-musl/bin/codex --ssh
Codex 0.172.0: completed exactly once for the same workspace, pane, and run
attached projection live/current/subscribe/state and direct rejection OK
smoke: pass (exit 0, 5 本)
```

fresh final R2では、ページ操作は解消したが、マウス注入時の通常入力先はAなのにBのreceiptを確認しており、Aへの漏れを捕まえないとのshould1が残った。v5の成功だけで入力隔離の受入を完了扱いにせず修正する。

## 最終レビューR2の観測先修正

マウス検証は通常入力先がBのraw paneである最初の一覧へ移した。実入力ready receipt `A` の後に一覧を開き、Aの通知行を表示したままSGR press/release/wheelを注入。w/t/pと選択・focus・共有判断・実際の通常入力先Bのraw receipt不変を照合した。その後EnterでAに移り、同run・シェルPIDの通常入力へ続く。ページ移動は別に90×6で確認する。

- active-mouse v1 — exit1、9.760秒。共通helpのprefixより後から同じ完全footerを探してしまいtimeoutしたfixture不備。実行後hash/mode一致。 [生出力](evidence/t3-active-mouse-v1.log)
- active-mouse v2 — exit0、6.817秒。一覧を開いたoffsetから完全footerを照合する1行修正後、実マウス隔離とページ移動、Vue相互判断、通常再起動・server再起動まで通過。manifest `e559a60941f543104435cd42ef9bf020895a66953aadc8a177c32b6ea8a515ea`、実行後hash/mode一致。 [生出力](evidence/t3-active-mouse-v2.log)
- 最終sourceによるbasic正例2.267秒→旧通常の実identityアサート失敗1.730秒→同じ保存済み修正ペア再実行2.711秒の通過を再確認。 [正例](evidence/t3-final-basic-positive-v1.log) [旧実失敗](evidence/t3-final-old-negative-v1.log) [再実行](evidence/t3-final-basic-replay-v1.log) 両候補のSHA/mode一致、再buildなし。

通常入力先との対応は、最初の一覧（B raw）・横断Enter後（A shellPID/file）・membership移動後（同A runtimePID/file）・transportの確認保留前後（B receiptとA shellfile）を区別した。

v5の正式5本から変わったsourceは今回の通知一覧fixtureのみ。他4経路の製品・試験sourceは不変のため、次の正式実行は明示的な `changed-inbox-only` で新入口1本（full・transport・membershipの3実PTY）を選ぶ。v5の残り4本の証跡を保持し、未実行の反復を加算しない。

## 起動確認（smoke）— 最終の変更経路

最終候補 `ee81e387e573a88ae76e71615f357667c6f38775` の外部worktreeで、変更した新入口1本（full/transport/membershipの3実PTY）を正式実行。exit0、23.231秒。通常pair・source1846件・runtime67件・HEADの前後一致とconfig bytes/mode復元を確認。直前v5の他4本の試験sourceは不変であり、その5/5の証跡と組み合わせて受入する。[最終記録](evidence/formal-smoke-v6.json)

```text
smoke: 20261203-native-tui-notification-list
$ cd /tmp/sodashitsu-inbox-smoke-37b8d81e && ./scripts/smoke --tui-notification-inbox
ok cross-workspace visible identity, Enter unchanged decision and input on the same run
ok ordered same-name rows, defer, resize guard, paste fence and Delete
ok TUI restart restored the deferred row; server restart did not revive the old run
ok reconnect replaced inbox watch and fenced input before target confirmation
ok logout closed the local connection; 0 in-flight writes made no decision; independent login active
ok moved selected pane changed tab, invalidated old selection, and reopened same run
smoke: pass (exit 0)
```

最後のfresh独立R3は指摘0件。R1/R2のshould計2件は解消し、残指摘0。重複を除く関連Rust344件、実PTY/Vue/SSHの結合、最終sourceの旧通常実identity失敗と同じ固定pairの再実行、外部worktree正式起動を完了。未検証の他OS・新規遠隔横断・性能の範囲は据え置く。
