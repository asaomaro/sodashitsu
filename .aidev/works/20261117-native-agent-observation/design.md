# 仕様: current owned担当観測

## 概要 / 対象範囲
actual認証sessionからworkspace/pane/runを指定し、owned PTYの実前面と有限のactive画面を読み、種類・推定状態・鮮度を返す。新しいRust観測core、PTYの狭いowned probe、pane owner/Hub/HTTP、Vueの担当情報dialogと検証を追加する。operator/入力制御/hooks導入/会話/usage等のrequirements対象外は追加しない。数十file見込みのためtasksでcore/runtime/UIの単層分割を行う。

## 依拠する既存の事実
- research F1/F2/F3: `Pty`のprivate master/owned childとsafe rustix tcgetpgrp。専用実PTYで前面交代確認済み。他OSの実装は未確認/未検証。
- research F4/F8: proc childrenは走行中欠落があり、Codex実launcherはnative exec/spawn。種類一致は真正性/権限にならない。
- research F5/F6: LiveSessionのborrowed active cell、owner Controlと実settlement待機、Hub SlotのrunとSourceの世代。既存機能を架空のactorへ置き換えない。
- research F7/F9: 旧no-match idleと可変CLI画面。nativeには未接続の実report/モデル状態を捏造しない。
- research F10/UI: actual CallerGrant/current HTTP固定error、WorkInspection/WorkspaceFilesのnative modal、APG/HTMLのfocus規範。

## 設計方針
D2に従いdemand-driven。開く/更新だけIO、1 runにつき1 worker、全体2 worker、待機queue無し（満杯Busy）。runtimeの受理開始は全体8回/秒、同一runは250ms以上空け、超過はBusyで新規IO無し。browser hiddenやcloseで新規観測しない。5秒の鮮度期限は表示を失効させるだけでIOを起動しない。TTL以内でも現在の実状態を保証せず「確認時点の推定」と表示する。将来のcontrolは別の実権限/直前照合を必要とする。

## インターフェース / データ構造
### strict current HTTP
`POST /api/v1/agents/observe`、actual session cookie、same-origin/既存admission、application/json、body上限2KiB。requestは `{workspace_id,pane_id,run_id}` の3 canonical nonnil UUIDのみ。unknown/duplicate fields、PID/path/kind/state/ownerの指定、旧alias、nil、余剰JSONを拒否する。

replyはversion `1`、相関workspace/pane/run、`observed_at`/`expires_at`（safe integer Unix ms、5秒差）、`status`、`agent`。statusは`observed|unrecognized|unknown|not_running|stale|unsupported`。agentはnull、または `{id,kind,state,evidence}` のみ。kindは既存起動kindの`claude|codex|muse|agy|copilot`、stateは`idle|working|blocked|unknown`、evidenceは固定enum `screen_idle|screen_working|screen_blocked|none`。`observed`だけagent非null、noneならstate unknown。他statusではagent null。OS PID/argv/画面/host path/自由例外/会話IDを公開しない。reply上限4KiB、encode時も検査。

`not_running`はactual Slotにactive handle無しの場合だけ。`unrecognized`は有界調査で対応種を識別できなかった意味で「agent不存在」ではない。`unknown`はrace/不読/不完全/曖昧/予算超過。`stale`は観測中のinput/画面/前面/対象変更または期限超過。失敗前のagent/stateをこれらへ残さない。

固定error: 401 authentication_required、400 agent_invalid、404 agent_not_found、409 agent_changed、429 agent_busy、503 agent_cancelled/agent_internal。非稼働/未対応OS/取得不能は上のstatusで説明できる正常な観測結果。未知route/method/media/body/admissionは既存HTTPと同じ境界で先に拒否する。

### 非公開owned材料
PTYからは任意PID constructorの無いowned `Probe`を取得し、master/root lifetimeを保持する。root PIDはspawn時のもの、root proc directoryをpinしstatのstarttime/session/ttyを保持する。safe ioctlで前面PGIDを取得。proc directory-relative openat/readlinkat_raw/fstatを用い、再利用された数値PIDのpathへ既存identityを付け直さない。必要な保持FDはroot＋選択担当の最大2/run、worker中はbudget内。unsupported実装はUnsupportedを返す。

internal identityはrun UUID、前面PGID、担当proc directory inode/device＋starttime＋exe inode/device＋kind。pinした担当proc directoryを保持し、次回もその存続/同一性を照合する。exec/消失/前面交代/不読/unknown/stop時は現在担当recordを破棄し、次の正の観測で新UUIDを採番。同一run/同一identityの連続した正の観測だけUUIDを保つ。通常restart保存にはidentity/PID/担当UUIDを入れない。未観測の交代を検知したとは主張しない。

## 振る舞いの詳細
### current性 / 所有 / 終了
1. actual CallerGrantを認証し、Sourceのcurrent workspace/paneとrunをHubで照合する。run未知/不一致を推測で補わない。Observation専用JobをHubへ有限入場させ、ownerのControlへ直接replyを渡す。Hubはproc IOの終結をawaitして全pane停止を塞がない。
2. ownerがowned foreground stampとactive画面snapshot、input/output revisionを取得してworkerを受理する。actor間のsnapshot運搬をboundedにし、受理前の取消は起動しない。workerが強いowned master/proc/file leaseを持ち、root/foreground/session/tty/ancestryを前後照合する。accepted workerはobserver取消でもownerが追跡する。
3. ownerはworker中もPTY read/feed/input/resize/stopを処理する。完了時にrun/foreground/current Source/caller、snapshot input/output revision、期限を再検査し、違えばstale/changed。workerだけで画面の現在性を判断しない。IO後のcaller失効は401/cancelledでagentを返さない。
4. stopは独立制御でPTYへ即伝達し、新しい観測を拒否する。pending observerは固定cancelledを受けるが、owner/StateFiles leaseとworker joinは実settlementまで保持する。worker panicは固定internal、所有者faultとcleanupへ結ぶ。実IOが終わらない場合、timeout応答をcleanup完了と偽らない。

### finite proc照合
Linuxの`/proc`全走査や任意ユーザーのプロセスを読まない。owned root→前面group leaderのparent chainを最大32 processで照合し、root session/tty/PGIDと世代を検査。leaderが消失/不読ならunknown。

前面leaderと、その同一group/session/ttyに属する子孫を調べる。thread childrenは補助的な候補発見であり完全な一覧ではない。最大32 process、64 thread entry、深さ8、合計128KiB、単一stat/children/argv0 4KiB、exe link 4KiB、soft期限1秒。各IOと候補間でdeadlineを検査。candidate/ancestorを再照合し、欠落/変化/上限/複数独立kind候補はunknownとする。root外/別group/別tty/別session/旧世代候補を採用しない。childrenの無結果だけではabsenceを断定しない。

native executable basename、bounded argv0、既知commの整合でkind候補を選ぶ。一般node/python/shellの引数全文/実行文字列や任意substringからkindを推定しない。wrapper→native子は実子candidateを採る。同kind nestedは最外の対応candidateだけを採り、同じ木にあるという理由で別job/toolの子を担当にしない。native Claudeのversion basenameはargv0による補助を許すが、任意の名前を真正性保証とは呼ばない。

### finite画面判定
terminal ownerからactive visible下部最大24行/256列、合計8192 cell/32KiB、cellのzero-widthを含めて予算を先に検査する。truncation/poisoned/同期update保留/任意promptが可視範囲外ならstate unknown。history/OSC title/hyperlink/attributes/全文projectionを取得しない。

Claude/Codexだけ有限のanchored ruleを実装する。現在prompt位置、cursorと末尾のUI形、busyのtimer/interrupt suffix、permission選択とconfirm/cancelの組み合わせを条件にする。workingとblockerが矛盾する場合はunknown、blockerは明白な現行dialogだけ。idleは現在の空composerと種類固有のfooter/boxを同時に確認した場合のみ。plain `>`/`›`、過去の引用/コードblock、任意文中のworking/yes、画面欠落、transcript/settings/auth/startup/error、中断や変更途中を正のidleにしない。未知版/言語/幅/未対応kindはunknown。rule表とexact正負fixtureはcoreタスクで規則ごとに列挙し、accepted scopeを拡げる変更はdesignへ記録する。

画面入力は信頼されたreportではないため正のstateも必ず推定と明示し、実report=true、ready/completed/visible入力許可/capability/completionSeqを追加しない。screenの要約値だけDTOへ写し、raw材料は判定後解放する。

### Vue / 操作
現在paneの「担当情報」buttonからnative dialogを開き、run無しなら非稼働理由を表示する。1 actual HTTP promise＋最新意図1件だけを保持。開く/明示更新だけ送信、同一pending更新を重ねず、context変更/close時はpublicationを無効化して実promiseのsettlementを保持する。新contextを古いIDへ再bindしない。期限timerはstale表示だけ。切断/logout/対象消失/停止は結果を破棄しclose、pane選択交代は現在dialogをcloseする。遅延応答で再open/再focusしない。

見出しへ初期focus、Tab循環、Enter/Spaceのnative button、Escapeでclose（IME中は閉じない）、copy可能なplain text。開閉時のみfocus移動し、起点が消えれば現存するpane選択/管理起点へ返す。dialog keys/paste/copy/cut/wheelはPTYへ伝播しない。更新でTerminalPaneを再作成しない。別modalと同時に開かない。表示は種類、担当UUID、状態の推定、根拠固定label、確認時点/期限、不明/古い理由で、操作/承認buttonは存在しない。

## ドメイン固有の考慮 / 異常系
UUID/新規native通常restart、Node JS拡張/Python/Vue方針を保持。PJ未設定でもowned pane観測自体は可能だが、workspaceのcurrent bindingを必須とし、PJが必要な後続操作へcwdを代用しない。観測でPTYを起動/入力/停止せず、CLI presenceをreadyとしない。unsafeを増やす必要が出た場合は安全境界を設計追記して独立taskcheckする。

OS error/permission/parse/上限/途中消失は固定unknown、worker内部故障はfixed internal。budget/deadlineはlogical boundでありRSS/OS syscallの強制中断保証ではない。正式性能/他OSを受入済みとしない。試験はprivate HOME/PATH/cwd/PJ/state/port/CLI fixtureのみ。元repo/固定参照/実account/既存PTYには触れない。

## 受け入れ基準との対応
- AC1: actual session/CallerGrant→Hub Source workspace/pane/run→owned Probeの流れ。任意PID/別runtime/旧runをstrict request/内部typed bindingで拒否する。
- AC2: private実PTYのshell/child jobとprocess generation/exec/前面交代から採ったidentity、UUID非再利用・stop/delete/通常restartを正負試験する。
- AC3: private実VT出力/terminal active viewからClaude/Codexのpositive/反例を採り、state/evidence/unknownとcontrol無関係を検査する。
- AC4: 実owner Control/worker/StateFiles leaseから並列・byte・期限/取消/故障/停止を試験。accepted IOの実settlementとPTY応答を確認する。
- AC5: strict request/reply/core enumからfixed error/有限schema/秘密非公開と旧形式拒否を検証する。
- AC6: actual served Rust API→Vue Client/dialog、現在pane/run/phaseを入力として、late/context/失効と端末入力の独立を実DOM観測する。
- AC7: 実guard変異とnamed failure/exact復元、関連回帰、taskcheck/cross/fresh final、committed別target smokeを実行し上位残作業/未検証を台帳へ記録する。
- AC-I1: current pane button/現在runから明示open、close/Escape、非稼働/不明を表示する。
- AC-I2: actual更新buttonとHTTP promiseからのみ再観測し、選択/期限timer/受信と操作権限を分離する。
- AC-I3: native dialog/buttonと実keyboard/copy/IME操作を入力に退出まで検証する。
- AC-I4: actual opener/current selectionと遅延HTTPからfocus先を検証し、受信更新でfocusを移さない。
- AC-I5: actual modalイベントとPTY fixture受信記録からkey/paste/wheel漏れとTerminalPane不要再生成を検証する。
