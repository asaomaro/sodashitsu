# テスト結果: native Vue画面からの日常端末操作

## 実行したもの
- `pnpm --dir web typecheck` / `build` — 成功。追跡distの固定HTML/JS/CSSを再生成。
- `pnpm --dir web test` — 63 passed / 0 failed / 0 skipped（model/client/keyboard/public widget）。
- `pnpm --dir web exec playwright test` — 実browser 9 passed / 0 failed / 0 skipped、42.7秒。隔離private state/port/browser、実shell/raw Python fixture。生出力はresearch/browser-nine-final.txt。
- `cargo test --locked -p sodashitsu-server` — default 53 passed / 0 failed、cfgで空のtargetは試験成功件数に含めない。生出力research/server-tests.txt。
- `cargo test --locked -p sodashitsu-server --features test-support --test auth_lifecycle` — 17 passed / 0 failed。research/server-auth-lifecycle.txt。
- `cargo check --locked --workspace --all-targets`、server全target clippy `-D warnings`、`cargo fmt -- --check` — 成功。
- T1のterminal render9/current WS codec1/integration9/実WS待機結果不明1はtest.md参照。serverの重複実行を加算しない。

## 受け入れ基準ごとの判定
- AC1: 実browser login/Cookie復帰/logout/別tab失効、Rust embedded assets/CSP/固定whitelistと未認証public取得を確認。
- AC2: 実browser create/未送信cancel/stop/cancel/start新run/delete/cancel、通常server restartで同UUID/not_runningを確認。
- AC3: 実browser Unicode/IME未確定非送信・確定1回、native選択copy/paste、history/scroll/alt、SGR下線/色の画面・受信frame、raw processへのSGR mouse/kitty修飾・event/text、狭幅390x728 gridを確認。public widget unitでもnative width/style/soft-wrap/history縮小を確認。
- AC4: browser endpoint切断→新CID/snapshot、保留入力不再送、malformed frame→入力停止/明示再接続、別tab失効、失敗起動/過大paste、6回の連続購読失敗停止を確認。
- AC5: unit/scoped/static/release/browser/正負対照/重要task local commitsまで確認。committed外部smokeとfresh finalは未実施。
- AC-I1〜I5: 実browserのform/dialog/Enter/Escape/cancel/current server真値、focus/disabled/端末→UIshortcut、未確定IME中のshortcut非奪取、狭幅/clipboardと入力frameで確認。8番ではkeyboardだけでlogin→dialog/取消→一覧選択→ShiftPageUp履歴→終了後の全選択/copyまで通過した。9番ではordered commit barrierでbusy中の全選択/公開focus経路を確認した。

## 失敗の証跡
coding中の実browser初回/2回目失敗はresearch/browser-suite.txt、browser-suite-second.txt、browser-vt.txtに生出力を保存。D11/D12にtest観測の訂正とproduction修正を区別した。正式test工程の差し戻しはまだ発生していない。

fix-only negative→exact source/asset復元→positive（browserは両側でVue/Rust再build）の生出力とSHA JSONはresearchに保持する。

- input budget: negative-input-budget.txt / positive-input-budget.txt / input-budget-restoration.json。
- direct insertText: negative-browser-direct-text.txt / positive-browser-direct-text.txt / browser-text-restoration.json。
- wrap/history縮小: negative/positive-render-{wrap,history}.txt / 各restoration JSON。
- fit/IME shortcut/delete後focus: negative/positive-browser-{fit,ime-shortcut,delete-focus}.txt / 各restoration JSON。
- functional key/reconnect budget/input coalescing: negative/positive-{keyboard-functional,reconnect-budget,input-coalescing}.txt / 各restoration JSON。
- 初回paint/readonly操作: negative-browser-{paint-ready,readonly-keys}-isolated.txt、positive-browser-keyboard-ready.txtとbrowser-keyboard-ready-restoration.json。first positiveで別の入力job圧迫を検出した経緯はD14とinput-pressure-error-context.md/pngへ残した。
- 公開ready gate: negative/positive-browser-public-ready.txtとbrowser-public-ready-restoration.json。最初の不適切なauto-wait negativeはineffective-browser-public-ready.txtへ残した（D15）。

最初のinput budget negativeが捕まえなかった試験もineffective-input-budget-test.txtへ残し、実際の再選択→遅延reply順へ直して再確認した（D6）。

## 起動確認（smoke）
T1 release HTTP/WS+verified HTTPS/WSS成功。T3/T4も最新Vueを埋め込んだreleaseから実browserが最初に使用できる状態まで到達した。committed外部worktreeでの16入口aidev smokeは未実施。現時点ではtest工程を承認しない。

## 未検証の穴（skip / 環境不足）
- 実施したfrontend63/実browser9/server70のskipは0。Chromium/Linux fixtureの検証であり、全OS/browser/実機IME/実LANの検証ではない。
- 本環境のemoji fontはDejaVu Sansへfallbackし、カニの字形は代替四角形。native文字列・幅・copyは確認した。字形はbrowser OS font依存、実機の見た目は親OS検証へ引き継ぐ。
- 画像/ファイルpaste、ask/display/forms、複雑layout、全設定、agent/remote/services等は親T6以降の別feature work。親T6全体完了とはしない。
- 正式なNode版との同条件performance比較は未実施。Cell/描画cache等の局所値で正式受入を代用しない。
