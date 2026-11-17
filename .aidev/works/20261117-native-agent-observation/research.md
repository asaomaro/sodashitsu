# 調査: owned PTYの担当と状態の観測

## 調査の問い
- Q1: current pane/runと実前面のプロセス世代を、任意PIDを受け付けず確認できるか。
- Q2: Claude/Codexの種類と状態について何を根拠にできるか。推定・実report・実行許可をどう分離するか。
- Q3: 履歴複製と常時高頻度pollを避け、終了と取消を壊さず観測できるか。
- Q4: current DTO/認証と最小Vue表示はどこへ接続するか。既存modalとUI規範は何か。

## 判明した事実（変更前）
- F1: `crates/pty/src/linux/mod.rs::Pty`は所有するleader PID、private SharedMaster、入力queue、単一output reader、独立stop、ExitObserverを持つ。前面取得APIは無い。`owned.rs::spawn`は子でsetsidとcontrolling terminal設定を行う。`supervisor.rs`と`owned.rs::GroupGuard`がleaderのreapとgroup signalの所有を扱う。raw FDや任意PIDをserverへ渡す必要は無い。
- F2: lock済みrustix 1.1.6の`src/termios/tc.rs::tcgetpgrp`はsafe AsFd APIでTIOCGPGRPを行い、PTYでPID 0が返ればOPNOTSUPPにする。Linux manualは前面process groupの取得、statのsession/tty/tpgid/starttimeの意味を定義する。starttimeはbootからのclock ticksであり、PID単独とは異なる世代材料になる。ただし複数readはatomic snapshotではない。[tcgetpgrp](https://man7.org/linux/man-pages/man3/tcgetpgrp.3.html)、[proc stat](https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html)。
- F3: Rootの隔離probe `/tmp/soda-agent-observation-research.py`はprivate HOME/cwd/PATH、専用PTYと`/bin/sh -i`/`/bin/sleep`だけを起動した。masterのTIOCGPGRPでshell→child job→shell、statのsession/tty/starttime照合をassertしexit 0。自分のgroupだけkill/reapした。これはLinux実現性確認でありRust製品の受入/他OS検証ではない。
- F4: `/proc/<pid>/task`はthreadの一覧、各threadのchildrenは子task一覧。しかしchildrenは走行中の子が終了すると生存中の子も欠落し得るとmanualが明記する。列挙を完全性証明や「担当なし」の断定に使えない。exe linkも権限/終了により読めず、削除済みsuffixが付く。[task](https://man7.org/linux/man-pages/man5/proc_pid_task.5.html)、[children](https://man7.org/linux/man-pages/man5/proc_tid_children.5.html)、[exe](https://man7.org/linux/man-pages/man5/proc_pid_exe.5.html)。
- F5: `crates/terminal/src/live.rs::LiveSession::view`と`view.rs::{View::active,BufferView::{rows,columns,cursor,cell},CellRef::{character,zero_width,width}}`はborrowed active画面を読む。historyはnegative row、visibleは0以上。`View::projection`は全visible cell・属性・linkを所有化するためO(cols*rows)で、状態推定のためには過大。`panes/owner.rs::run`がPTY output、feed、sync deadline、publisher、input/resize/stopを一つのowner loopで扱う。
- F6: `panes/owner.rs::{Control,Handle}`の現在観測はTextSnapshot全体かrender receiver。controlsは32件、try_sendのBusy/Closedとreplyを持つ。`Handle::finish`はowner taskだけでなくExitObserverとleaseの実完了を待つ。`panes/hub.rs::Slot`がrun_id/handle/terminal/exitを所有し、Sourceのdocument/instance/workspace versionがcurrent実体を扱う。新観測IOをreply取消でdetachするとこの所有関係を壊す。
- F7: 固定参照の`agent/ManifestEngine.ts::evaluate`はno matchをidleとし、`AgentTracker.ts::update`は起動猶予3秒、working→plain idleの保留を設ける。`AgentMonitor.ts`は画面60行、active500ms/idle1000ms/fast100ms/heartbeat100msを定義する。これらは旧実装の事実でありnative仕様として採用しない。`third_party/herdr/agent-detection/{claude,codex}.toml`にはprompt/working/blockerの具体例があるが、OSC title非空だけのidle等もあり、許可の根拠にはならない。
- F8: installed `/home/asaomaro/.local/bin/codex`は`@openai/codex/bin/codex.js`への入口。Rootがコードを直読し、native binaryへexecve、未対応環境ではspawn+signal forwardすることを確認した（同file `findCodexExecutable`、行236以降）。Claude入口はversions/2.1.319へ解決される。実アカウント/モデルを起動していない。wrapperの名前だけで実担当を確定できず、commの短縮やargvの可変性もある。識別は認証/真正性保証ではない。
- F9: Codex公式`StatusIndicatorWidget`はbusy composer上のstatus row、経過時間、任意のinterrupt hintを描画する。hint非表示・幅による切詰めもあるため「表示無し→idle」は成立しない。[公式source](https://raw.githubusercontent.com/openai/codex/main/codex-rs/tui/src/status_indicator_widget.rs)。Claude/Codexの公式hooksにはSessionStart/UserPromptSubmit/Stop等の実eventがあるが、Claudeのidle通知には遅延条件、Codexにはfeature/configの条件と非安定transcript形式がある。現在nativeに接続した実reportは無い。[Claude hooks](https://code.claude.com/docs/en/hooks)、[Codex hooks](https://developers.openai.com/codex/hooks)。画面推定をhook reportと偽らず、hook導入/転記は後続機能とする。
- F10: `runtime/http/work.rs::{preflight,input,response,sanitize}`はactual session→CallerGrant、strict JSON/body limit、namespace/method検査、固定errorの現行例。`panes/mod.rs::Operation`のInfo/Status/Observeはactual Hubへ届く。readonly観測でも現在caller/run/pane/workspace/stopを確認する必要がある。work/file資料のgrantを新たな入力許可にしてはならない。

## UI規範の突合せ
- WAI APG modalは明示open、内部初期focus、Tab/Shift+Tab循環、Escape close、起点（消失時は合理的fallback）へfocus返却。[APG](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/)。HTML標準のdialog/showModalはtop layerと背景inertを提供する。[HTML標準](https://html.spec.whatwg.org/multipage/interactive-elements.html#the-dialog-element)。
- 現行`web/src/components/WorkInspection.vue`はnative dialog、見出し初期focus、cancel/close同期、IME保護、キー/貼付/コピー/wheelのPTY伝播停止、遅延結果でfocusしない構造。`WorkspaceFiles.vue`もnative modalの比較対象。AppのmanagementOpenと選択/接続の同期は共通の入力境界。規範と一致するためこの型を候補とする。実DOMの観測は後続E2Eで行う。
- 操作はcurrent paneで開く→担当/根拠/確認時点とunknownを読む→更新または閉じる。確定/入力送信は存在しない。buttonはnative Enter/Space、EscapeとIME確定は分離する。実結果受信・pane変更では見出しへ再focusしない。APGの一般論に製品固有のPTY遮断/late結果防止を補う。

## 影響範囲 / 実装アンカー
- A1: `crates/pty/src/linux/{mod,owned,supervisor}.rs` / unsupported実装 — 所有masterのsafe前面観測、閉鎖と実IOのlease。
- A2: `crates/terminal/src/{live,view}.rs` — borrowed active下部の有限抽出。履歴/projection/OSC title全文の複製は不要。
- A3: `crates/server/src/runtime/panes/{owner,hub,mod,source}.rs` — actual run/世代/観測snapshot、current採用、終了。caller/lifecycle/storageの既存所有を維持。
- A4: `crates/server/src/runtime/{http.rs,http/work.rs,caller.rs,lifecycle.rs}` / Server::start/Shared — current HTTPと固定error/入場/停止。観測専用DTO/判定core/ownerの配置はarchitectureで確定。
- A5: `web/src/{client,App,protocol}.ts`（Appは.vue）と`components/WorkInspection.vue`、private browser harness — bounded actual HTTP/epoch/選択/表示/キーボード。新担当component/clientの配置は未確定。
- A6: `.aidev/config.yml`、`scripts/smoke`、`docs/migration/progress.md` — permanent actual fixture検証/独立target smoke/上位未完了台帳。

## 実現性 / リスク / 実装時の注意
- Linux owned前面probeは実現できる。procのrace/欠落/権限/予算超過はunknown/changedとして扱い、走査の不完全性をabsenceへ変換しない。PGID leaderが消える例、wrapper/native子、same-kind nested、process exec/前面ABAを正負fixtureに含める。PID+starttimeだけで同一PID内のexecは検出できないため、exe等の実識別材料も再照合する。
- 画面の文字はユーザー/子プロセスが描ける。モデル状態の完全証明・真正性・入力許可にはならない。根拠のないready/completed、前回値の無期限保持、no match idleを追加しない。
- 実HOME/config/資格情報/会話/transcriptを探索しない。private fixtureの画面だけを受入に使い、APIへ画面本文/argv/絶対path/自由例外を出さない。source参照はread-only、Node互換を作らない。
- Rustの新API/IOはprivate/typed所有で渡し、lock中I/Oやowner loopのblockingを避ける。実settlementまでleaseを保持し、単なるdeadline/receiver取消で完了扱いにしない。他OSと正式PSS/CPU/性能比較は今回未検証。

## designへの申し送り（変更後の方針候補）
- bounded owned proc tree＋前面PGID/tty/session/世代の前後照合、同一run内担当UUID、missing/ambiguous/changed/unsupportedとstate evidenceを分ける案。全/proc全走査、任意PID API、全文cmdline保存を避ける。子一覧の欠落を安全側へ落とす。
- demand-drivenの明示観測/有限更新を優先し、常時全pane100ms pollを導入しない。画面は有限のactive下部だけを読む。cache/bytes/rows/cells/並列/queue/deadline/freshnessの数値と途中出力/無出力/foreground交代の失効規則をdesignで固定する。
- Claude/Codexのみ状態の正のrulesをまず定義し、他kindは種類が分かってもstate unknownを許す。literal/anchored有限ルールとlive画面領域の両方で引用/履歴/中断/認証/permission/設定画面等の反例を扱う。公式UI文字列はstable APIではないため、screen inferenceと明示する。
- 数十file見込みのため、core/owned観測、actual runtime/API、Vue/統合を単層に分割する候補。新しいcontrol/operator/remote/hooks/usage/conversation等は上位残作業のまま保つ。
