# テスト結果: 固定renderer / 隔離frame producer

## 実行したもの
- **46 unique passed / 0 unresolved failed / 0 skipped**。T3のpure19/static実DOM7/script実DOM6=32件、T4の実native server/served固定frame browser10件とassets3件=13件、正式testの追加static keyboard1件。再実行を加算しない。
- raw: t3-positive.log（32）、t4-positive-browser.log（10）、t4-positive-assets.log（3）。keyboard-fix-positive.logは修正後static form/追加keyboard/script Escapeの3件を現物Hostから再buildして確認し、他の不変更ケースの証跡を再利用する。同じ46件を1回のコマンドで流したという意味ではない。
- pnpm build/typecheck、cargo fmt -- --check、server全target/feature clippy -D warnings成功。t4-clippy.logと外部source build/typecheck記録。
- 重要T1〜T4の独立taskcheckは各round1指摘0、T4修正round2指摘0。cross round1/修正round2も指摘0。formal fresh finalはreview工程で別contextへ依頼する。
- 32保護を一箇所ずつ変異（T1=7/T2=8/T3=7/T4=9/keyboard修正=1）し、現物IIFE/実Rust rebuildで指定testのFAILED/rawを保存、finally exact bytes/SHA256復元してpositiveを再確認した。旧SHAはその時点のsourceで、最終HostのSHAはkeyboard-fix-restoration.json。負対照中は並行edit/build/review無し。

## 受け入れ基準ごとの判定（本子の単独producer境界）
| AC | 本子で確認できたこと | 次へ残す結合 |
|---|---|---|
| AC3 | 固定static/script CSP/HTTP sandbox/permissions、opaque origin/親DOM・network/eval拒否、source/window/nonce/first-load/port、profile後のHTML/URL/CSS正許可 | backend policy/current grant/実SDK→served Vue全結合は04/親 |
| AC4 | current renderer protocol/blank ready/一render/bounded action/data/closeの実channel、実native配信bundle | metadata→content→backend frame.ready→Vueの順序/たたみ/dismissは04 |
| AC6 | content2MiB/data_json64KiB/action field8KiB/64組、JSON depth8/node4096、static DOM10000/depth64、one pending ping/visible2秒/10秒timeout、固定非本文失敗 | arbitrary JS/DOM parserのOS hard heap/CPUは保証しない。serverとの予算結合は親 |
| AC7 | 46 uniqueと各独立点検、32負対照、committed外部worktree/current build/actual native server/real frame/channel起動 | 新native SDK作者とactual API/UIを通す全結合・全21smokeは04/親 |
| AC-I3 | 静的formの親headからTab到達/Enter送信、trustedボタン/form、script Escapeの先行処理と親head復帰 | Vue disclosure/settings dialog/全keyboardは04 |
| AC-I4 | 作者より先のtrusted Escape、closed realm/旧queued portの拒否、no automatic focus、script初期tab-1/static0の区別 | script明示engage/無断focus3回cooldown/旧Vue callbackやPTY世代は04 |
| AC-I5 | frame分離とEscape capture/preventDefault、native formのpreventDefault、実served DOMからparentへ限定messageだけ | IME/wheel/paste/PTＹ全所有・狭幅/レイアウトは04/親。未実装を本子で合格扱いしない |

## 失敗の証跡
正式test round1で追加static keyboardが失敗。原出力を先に保存してtest sent_back→codingへ戻し、static0/script-1の1行を修正した。同じ行だけを外す負対照もFAILED、exact復元後3件再成功。正式round2では新しい失敗なし。
```text

Running 1 test using 1 worker

(node:2142499) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/display-frame.spec.ts:126:1 › static form is reachable from the parent head with Tab and submits with Enter
  1) tests/display-frame.spec.ts:126:1 › static form is reachable from the parent head with Tab and submits with Enter 

    Error: expect(locator).toBeFocused() failed

    Locator:  locator('iframe').contentFrame().getByRole('textbox', { name: '入力' })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" locator('iframe').contentFrame().getByRole('textbox', { name: '入力' }) with timeout 8000ms
      - waiting for locator('iframe').contentFrame().getByRole('textbox', { name: '入力' })
        20 × locator resolved to <input value="" name="text"/>
           - unexpected value "inactive"


      133 |     await page.keyboard.press('Tab');
      134 |   }
    > 135 |   await expect(field).toBeFocused(); await page.keyboard.insertText('keyboard'); await page.keyboard.press('Enter');
          |                       ^
      136 |   await expect.poll(() => events(page)).toEqual(['ready', { action: 'keyboard', data: { text: 'keyboard' } }]);
      137 | });
      138 |
        at /workspaces/sodashiitsu-rust/web/tests/display-frame.spec.ts:135:23

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/display-frame-static-form--72efd--Tab-and-submits-with-Enter/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/display-frame-static-form--72efd--Tab-and-submits-with-Enter/error-context.md


  1 failed
    tests/display-frame.spec.ts:126:1 › static form is reachable from the parent head with Tab and submits with Enter 

```
開発中の初期type/import/fixture build不備は修正済み。初期health testのtapが非同期bind前に元へ戻っていたため観測0となったが、test fixture lifetimeへ訂正した。製品にtest endpoint/固定成功認可は追加していない。

## 起動確認（smoke）
- committed外部worktree `/tmp/soda-native-live-external-omw5fkrr/worktree`、独立targetを使用。初回91dc71cはsource web build/asset3/native binary build/actual browser10の4入口GO。ソースから再生成したtracked distは一致しexternal clean。
- 修正3474139は新keyboard/旧static form/script Escapeのactual browser3と現在source typecheckの2入口GO。Rust/固定assetsは91dc71cからgit diffが空で、初回外部の実release binaryを再利用した（env JSONに明記）。修正の外部検証をせず初回GOだけで受入していない。
- 既存21入口は恒久的に減らしていない。temporary scoped configは両回とも元bytesへexact復元、SHA256 169880a85d393020b5ee6a7139f006a8c6b7481fdb670e2092952d891cc4d71c。smoke stateはCLIが親へ記録した。新display恒久入口は04/親の実SDK/UI全結合と一緒に追加する（凍結task境界）。

### 初回committed起動確認 raw
```text
smoke: 20261116-native-extension-display/03-renderer
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-extension-display に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree/web && pnpm build
$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
vite v8.3.0 building client environment for production...
transforming...
✓ 36 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html        0.38 kB │ gzip:   0.27 kB
dist/assets/app.css   15.32 kB │ gzip:   4.02 kB
dist/assets/app.js   512.42 kB │ gzip: 144.78 kB

[plugin builtin:vite-reporter] 
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application
- Use build.rolldownOptions.output.codeSplitting to improve chunking: https://rolldown.rs/reference/OutputOptions.codeSplitting
- Adjust chunk size limit for this warning via build.chunkSizeWarningLimit.
✓ built in 472ms
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-server --lib runtime::assets::tests

running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 106 filtered out; finished in 0.00s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo build --release --locked --quiet -p sodashitsu-server --bin soda
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree/web && pnpm exec playwright test display-frame.spec.ts

Running 10 tests using 1 worker

(node:2141849) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/10] tests/display-frame.spec.ts:52:1 › fixed public pages have distinct CSP/sandbox/permissions and no external script bridge entry
[2/10] tests/display-frame.spec.ts:71:1 › actual static opaque frame binds blank once, renders sanitized Markdown, and submits trusted string fields
[3/10] tests/display-frame.spec.ts:86:1 › parent rejects real opaque wrong-window/wrong-nonce/wrong-protocol bootstrap before accepting one current port
[4/10] tests/display-frame.spec.ts:110:1 › actual script frame preserves 64bit data, blocks parent/auth networking/eval, and ignores public-window action forgeries
[5/10] tests/display-frame.spec.ts:126:1 › actual trusted Escape is captured before author code and returns focus to the live parent head
[6/10] tests/display-frame.spec.ts:134:1 › second iframe load closes the current realm and rejects old renderer/data observations
[7/10] tests/display-frame.spec.ts:143:1 › queued old port actions are discarded on close and cannot affect a replacement frame
[8/10] tests/display-frame.spec.ts:152:1 › static excessive DOM reports only fixed render_failed and removes the frame
[9/10] tests/display-frame.spec.ts:158:1 › visible frame ping has one pending ID, exact pong progress, and cleanup on close
[10/10] tests/display-frame.spec.ts:168:1 › visible unanswered ping closes after the real deadline while hidden host keeps no pending ping
  10 passed (34.2s)
smoke: pass (exit 0, 4 本)

```
### keyboard修正committed起動確認 raw
```text
smoke: 20261116-native-extension-display/03-renderer
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-extension-display に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree/web && pnpm typecheck
$ vue-tsc --noEmit
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree/web && pnpm exec playwright test display-frame.spec.ts --grep 'static form is reachable|actual trusted Escape|actual static opaque'

Running 3 tests using 1 worker

(node:2149792) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/3] tests/display-frame.spec.ts:71:1 › actual static opaque frame binds blank once, renders sanitized Markdown, and submits trusted string fields
[2/3] tests/display-frame.spec.ts:126:1 › static form is reachable from the parent head with Tab and submits with Enter
[3/3] tests/display-frame.spec.ts:139:1 › actual trusted Escape is captured before author code and returns focus to the live parent head
  3 passed (2.0s)
smoke: pass (exit 0, 2 本)

```

## 未検証の穴（skip / 環境不足）
- 本子は固定renderer producerとactual HTTP配信/隔離frameの単独契約だけ。実native API/content/current subscription/frame.ready/accepted operationと実Rust/Node SDK作者からserved Vueまでの全結合は04/親で閉じる。
- pane layout/disclosure/dismiss/settings dialog/known ID no replay/fetch abort/IMＥ・wheel・paste・PTY runkey/resize、明示script engage/focus3回cooldownは04。CLI/pane.sock/TUIはnative T8/T9、高度layout/floatはT13、artifact/app/task/desktop/mediaは残T7/T10。
- script/native form submitは提供しない（sandbox allow-scriptsだけ、作者soda.actionを使う）。staticはallow-forms+form-action none+trusted preventDefault。arbitrary scriptとbridgeは同realmであり自己申告を認可に使わない。CPU/heap hard OS上限や全navigation要求の事前封鎖は保証しない。
- Linux/Chromium/private state/loopbackで確認。他OS実機、正式PSS/RSS/Private Bytes/CPU/latency、配布/通常更新はnative T11。全58既存browser/全21smokeは04/親の結合で一度実行する。本子のscoped結果で全Rust化を完了扱いしない。
