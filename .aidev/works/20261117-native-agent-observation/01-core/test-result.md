# 検証記録（進行中）

## T1: strict schema / active screen / 限定state
- positive: `cargo test -p sodashitsu-agent-observation`、22 passed / 0 failed。生出力は`t1-positive.log`。`cargo fmt -- --check`成功。
- actual LiveSessionへVTをfeedし、空composer/working timer/permissionの正の推定、typed prompt/別cursor/footer欠落/引用/transcript/auth/error/中断/不正timer/矛盾/他kind/旧history/OSC/alternate/sync/width/wrap/画面範囲/combining byteを確認した。
- strict request/replyのunknown/missing/duplicate/array/UUID/nil/別実体/time/version/enum整合/秘密フィールド拒否、上限、鮮度の半開区間を確認した。
- compiled negative 12 logical/12 variants。各1か所だけ変異し`cargo test -p sodashitsu-agent-observation <完全test名> -- --exact --nocapture`で実build、指定testのFAILED/exit101を確認、finallyでsourceの元bytes/SHA-256を完全復元。生出力は下表のlog。変異後にnormal buildで22 positiveを再確認した。

| Guard | 生出力 |
|---|---|
| canonical UUID | [canonical.log](negative/canonical.log) |
| strict request fields | [request-fields.log](negative/request-fields.log) |
| status/agent整合 | [status-agent.log](negative/status-agent.log) |
| state/evidence整合 | [state-evidence.log](negative/state-evidence.log) |
| version/expiry | [expiry.log](negative/expiry.log) |
| half-open freshness | [freshness.log](negative/freshness.log) |
| actual combining byte budget | [screen-bytes.log](negative/screen-bytes.log) |
| active buffer | [active-buffer.log](negative/active-buffer.log) |
| 未確定sync描画 | [sync.log](negative/sync.log) |
| 無一致unknown | [no-match.log](negative/no-match.log) |
| 引用/auth/中断veto | [veto.log](negative/veto.log) |
| busy/permission矛盾 | [contradiction.log](negative/contradiction.log) |

初期check時のjson feature未指定によるcompile errorと、tests file作成前のfmt errorは開発途中の失敗でありnegative件数に含めない。実PTY/proc/Tracker、actual認証/HTTP/DOM、外部target恒久smoke、最終reviewは未実施で、T1の合格だけではこの子/親ACを完了にしない。

## T2: owned PTY / pinned proc / finite IO
- native positive: 31 unit + 6 Linux integration、[t2-positive.log](t2-positive.log)。unsupported/default-disabled: 5 unit（共通model 3重複）、[t2-unsupported.log](t2-unsupported.log)。T2の異なるtestは39。観測の新規13、既存PTY回帰とunsupported観測の新規1を含む。server checkは[t2-server-check.log](t2-server-check.log)。
- private実PTYでshell/job/復帰、同一PID exec、exec後の子前面、old run/別PTY/stop/deadline、FDの反復解放、process/thread/depth/global byteの実上限を確認した。Pythonは専用fixtureのstdlib process/threadだけ、bashは--noprofile --norcで実設定を読ませない。実アカウント/モデル/稼働PTYは使っていない。
- T2 compiled negative 12 logical/12 variants。Root R1修正後に全12を再build/再確認し、source完全復元。T1と合わせ24 logical/24 variants。重ねた実行を件数へ足さない。原文logは下表。compile error/全test timeoutを負の証拠にしない。

| Guard | 生出力 |
|---|---|
| root初回exeとcurrent candidateの分離（R1回帰） | [t2-root-current.log](negative/t2-root-current.log) |
| 実argument prefixのglobal byte | [t2-bytes.log](negative/t2-bytes.log) |
| 実process数 | [t2-processes.log](negative/t2-processes.log) |
| 実thread数 | [t2-threads.log](negative/t2-threads.log) |
| 実descendant深さ | [t2-depth.log](negative/t2-depth.log) |
| cooperative期限の上限 | [t2-deadline.log](negative/t2-deadline.log) |
| 実closeの観測 | [t2-close.log](negative/t2-close.log) |
| candidate exe再照合 | [t2-exe.log](negative/t2-exe.log) |
| root所有とexecの分離 | [t2-root-exec.log](negative/t2-root-exec.log) |
| exeを含むprocess identity | [t2-identity.log](negative/t2-identity.log) |
| comm括弧/spaceを跨ぐstat parse | [t2-stat-comm.log](negative/t2-stat-comm.log) |
| session/tty照合 | [t2-session.log](negative/t2-session.log) |

開発途中にsynthetic stat fixtureのfield数が不足し失敗したが、fixtureのstandard field配置を直した。これはnegative件数に含めない。T2 taskcheck R1のmustはproductのroot cached exeの誤用で、新しいactual regressionを追加し、修正前のcached candidate再利用でtest名付きFAILEDになることを確認した。actual runtime/HTTP/DOM/Tracker/正式性能/他OSの受入と最終reviewはまだ未完了。

## T3: typed kind / UUID / actual run correlation
- [t3-positive.log](t3-positive.log): core 34 tests（T1の22＋native gutter1＋Tracker actual11）。[t3-pty-regression.log](t3-pty-regression.log): 関連owned観測13。T2固有39とCore34のunionは73（重複するPTY13を再加算しない）。
- 実専用ELF（cat/shのprivateコピー）をkind名で起動し、名前は真正性の証明にならないことを保ちながら、既知5 kindの正の観測/状態不明、version symlink、generic wrapper/最外担当/同kind nested/独立候補の曖昧、矛盾したargv0、同一PID同kindのexe交代、前面交代/復帰、別PTY/別run/closed、stale/future/expiry/clearを確認。actual private VT→LiveSession→Screenとowned kindを結線し、idleはscreen inferenceだけとして返す。
- RootはCodex公式footer/ui_consts/status rowを直読しnative gutterを確認した（decisions D2）。promptや任意statusline全体の互換再現は追加していない。gutter修正後にT3の全変異を再実行した。
- T3 negativeは18 logical/19 variants。footer leading-space invariantをCodex/Claudeの2関数で1か所ずつ別々に変異したため2 variants、それ以外は1対1。子累計42 logical/43 variants。全てactual compile・指定test名FAILED・非zero、exact source SHA復元、normal positive再確認。全体timeout/compile失敗は件数へ含めない。

| Guard | 生出力 |
|---|---|
| current run | [t3-run.log](negative/t3-run.log) |
| owned root / 別PTY | [t3-root-binding.log](negative/t3-root-binding.log) |
| owner closed | [t3-closed.log](negative/t3-closed.log) |
| snapshot age | [t3-age.log](negative/t3-age.log) |
| future snapshot | [t3-future.log](negative/t3-future.log) |
| pure expiry | [t3-expire.log](negative/t3-expire.log) |
| same-kind exec identity | [t3-exec-id.log](negative/t3-exec-id.log) |
| foreground departure clear | [t3-clear.log](negative/t3-clear.log) |
| same process UUID保持 | [t3-stable-id.log](negative/t3-stable-id.log) |
| 最外担当 | [t3-outer.log](negative/t3-outer.log) |
| 独立candidate曖昧 | [t3-ambiguous.log](negative/t3-ambiguous.log) |
| generic runtime argv0拒否 | [t3-runtime-argv.log](negative/t3-runtime-argv.log) |
| executable literal | [t3-literal.log](negative/t3-literal.log) |
| versioned Claude | [t3-version.log](negative/t3-version.log) |
| kind claims矛盾 | [t3-conflict.log](negative/t3-conflict.log) |
| actual screen evidence | [t3-screen.log](negative/t3-screen.log) |
| footer gutter 2 variants | [Codex](negative/t3-codex-gutter.log) / [Claude](negative/t3-claude-gutter.log) |
| busy gutter | [t3-busy-gutter.log](negative/t3-busy-gutter.log) |

actual auth/Hub/owner worker/HTTP/served DOMは兄弟02-runtime/03-uiと親で検証する。Coreはそれらの準備完了/受入済みを表すflagや代替grantを公開しない。恒久external smoke/cross/fresh finalはT4に残る。

## 正式test R1 / 受け入れ基準ごとの判定（子scope）
committed product `8ab40632533d33f4197cd36bc401cf10644a0eee`、別worktree/独立target/private HOME/cwd/PATHで恒久smoke成功。73 unique tests / 0 failed / 0 ignored（実行76のうちmodel3がfeature別で重複）＋actual private example 1 scenario。環境/復元/commit根拠は[external-core-env.json](external-core-env.json)、全生出力は[external-core-smoke.log](external-core-smoke.log)。config28行の元bytes/SHA `334dbc8d1c89e6d81acf8626177f89ecdd3d483f0a7869eef8c27f49b33e00c4`へ完全復元し、externalのtracked sourceもclean。

- AC1: core slice pass — unforgeable owned sample/probe/run correlation、strict UUID/request。actual認証/workspace/Hubは兄弟へ留保。
- AC2: core slice pass — 実前面/復帰/exec/別PTY/closed/世代材料/UUID rekey、旧PIDへの再接続無し。normal server restartは兄弟へ留保。
- AC3: core slice pass — actual VT/owned kinds、正負state/evidence/unknownとモデル/権限の非断定。
- AC4: core slice pass — per-probe byte/process/thread/depth/deadline、反復FD解放。runtime global入場/queue/accepted worker/StateFiles leaseは兄弟へ留保。
- AC5: core slice pass — strict current DTO/fixed error/private非Serialize raw材料。actual HTTP admission/errorは兄弟へ留保。
- AC7: core test portion pass — 42 logical/43 variants、scoped回帰、重要taskcheck、cross再点検、committed external恒久smoke。fresh finalはreview工程。
- AC6 / AC-I1..AC-I5: この子scope外。actual served DOM/入力/focus/IME/接続は兄弟03-ui/親で検証する。

## 失敗の証跡
正式test R1では失敗が発生していない。開発途中のfeature/fixture失敗は上記T1/T2へ区別し、guard negativeの原文は43 logへ記録。crossのsmoke fixture raceは再点検で解消し、product再試行方針は変更しなかった。

## 起動確認（smoke）
以下は実行の生出力の抜粋。76実行の全出力は上記logへ保存。

```text
smoke: 20261117-native-agent-observation/01-core
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-agent-observation に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-observation-core
agent-observation-core: pass (owned PTY, finite snapshot, inference, stable UUID, reaped)
smoke: pass (exit 0)
```

## 未検証の穴
この子はCoreのみ。actual認証/Hub/owned worker/HTTP/保存とshutdownの全結線、served Vue/IME/PTYへの漏れ、CLI/TUI/desktop、operator/追加指示/実hook/会話/usage/graph、他OS/正式PSS/CPU/配布は未受入。兄弟/親と上位workへ引き継ぐ。実CLI/モデル/アカウントを起動せず、Node互換/引継ぎ/初回移行処理を追加していない。73 uniqueは移行全体のテスト数/完了率ではない。
