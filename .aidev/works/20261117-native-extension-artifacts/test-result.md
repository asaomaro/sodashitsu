# 親統合検証

## R1失敗の証跡
全子review後のcommitted独立target d309234で恒久--artifactsを実施。NodeはPASS、Rustはclose直後のGET pollが200の本文取得中に正常失効し、abortedを失敗扱いにした。assertを弱めず本文無しのHEADで失効を待つ。rawは試験専用bearer/sessionだけ伏字化（private原本は/tmp/soda-artifact-family-r1-private.log、mode600、実資格情報なし）。

```text
smoke: 20261117-native-extension-artifacts
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --artifacts
Rust artifact example: actual stdio; exact filesystem stamp; current main/view; known close; stale display version rejected; failed open status; clean EOF: pass
Node artifact example: actual stdio; exact filesystem stamp; current main/view; known close; stale display version rejected; failed open status; clean EOF: pass

Running 2 tests using 1 worker

(node:1241662) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/artifacts-integration.spec.ts:25:44 › actual Rust artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes
  1) tests/artifacts-integration.spec.ts:25:44 › actual Rust artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes 

    Error: apiRequestContext.get: aborted
    Call log:
      - → GET http://127.0.0.1:33597/display-artifacts/[fixture-bearer-redacted]
        - user-agent: Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) HeadlessChrome/153.0.8010.12 Safari/537.36
        - accept: */*
        - accept-encoding: gzip,deflate,br
        - cookie: soda_rust_session=[fixture-session-redacted]
      - ← 200 OK
        - content-length: 5243989
        - content-type: text/html; charset=utf-8
        - cache-control: no-store
        - connection: close
        - content-security-policy: sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; connect-src 'none'; worker-src 'none'; webrtc 'block'
        - referrer-policy: no-referrer
        - x-content-type-options: nosniff
        - permissions-policy: camera=(), microphone=(), geolocation=(), clipboard-read=(), clipboard-write=(), display-capture=(), fullscreen=(), payment=(), usb=(), serial=(), hid=()
        - date: Tue, 17 Nov 2026 05:34:14 GMT


      70 |  // Opaque nested Escape cannot bubble. Move out with real keyboard traversal.
      71 |  await page.keyboard.press('Shift+Tab');await expect(close).toBeFocused();await page.keyboard.press('Space');await expect(outer.locator('iframe[title="成果物"]')).toHaveCount(0);await expect(outer.getByRole('status')).toHaveText('閉じています');
    > 72 |  await expect.poll(async()=> (await page.request.get(soda.url+path)).status()).toBe(404);
         |                                                  ^
      73 |  await page.keyboard.press('Escape');await expect(region.getByRole('button',{name:'操作を始める',exact:true})).toBeVisible();expect(wire.bytes().length).toBe(before);
      74 |  await input(page).click();await command(page,'printf "ARTIFACT_AFTER\\n"','ARTIFACT_AFTER');
      75 |  // A current main app uses the same real producer on a different instance.
        at /tmp/soda-native-live-external-omw5fkrr/worktree/web/tests/artifacts-integration.spec.ts:72:50
        at /tmp/soda-native-live-external-omw5fkrr/worktree/web/tests/artifacts-integration.spec.ts:72:2

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/artifacts-integration-actu-ff1af-tworking-closes-and-revokes/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/artifacts-integration-actu-ff1af-tworking-closes-and-revokes/error-context.md


(node:1242210) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[2/2] tests/artifacts-integration.spec.ts:25:44 › actual Node artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes
  1 failed
    tests/artifacts-integration.spec.ts:25:44 › actual Rust artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes 
  1 passed (34.7s)
smoke: fail (exit 1)
```

## R2 親統合の受入と子の残穴
全子再review完了後のcommitted独立target @be174a137cb910abcfac6f650581f76b29f8907cで恒久--artifactsを実施、実SDK stdio2と実Rust/Node→Authority/Source/CoreIO→native HTTP→served Vue browser2がPASS。正式親母集団はactual browser結合2、補助stdio2を主要母集団に足さない。子のCore36／server201／SDK-browser215の合格と37有効な一保護負対照（9+18+10）は参照して継承し、単純加算・repeat/filtered/Nodeversionの水増しはしない。Coreは7b53d18以後、server runtime Rust sourceは0a0a8fe以後にdiffが無いことも確認した。

| AC | 親で確認した結合／根拠 |
| --- | --- |
| AC1 | actualRust/Node NDJSONのstrict stampから実RunContext/Source/UUID main-view/project、Core Open/HTTPへ接続。無許可/別owner/未binding等の拒否は02 actual Controller試験とsource照合で閉じる。実Browserのsame-session grantをUnit ClientLeaseで代替しない |
| AC2 | Coreの実FS14/IO9/値13と02の実SelectedFile consumerを継承。component/race/symlink/FIFO/正確metadata/独立offsetが同じCore open/stat/readへ渡ることをroot直読し、実大ファイルHTTP/browserで閉じる |
| AC3 | parent実closeとscript off後HEAD404、02のproject/script ABA、view削除/stop/expiry/caller取消とSource世代/scriptversion/currentguard、owner→CoreIO.join→StateFiles leaseまでroot直読。旧参照復活無し |
| AC4 | actual5MiB超HTML/HEAD長さと本文0、02 nativeHTTP GET/HEAD/405/namespace/Host/Origin/409→404、全byte/chunk64KiB/stream4/5秒/15秒/既存20秒を継承。失効中のGET中断を成功200として隠さず、状態待ちだけHEADにする |
| AC5 | Core IO4/queue8、open4/run8/rate10/stream4を実試験、global128分岐はstate guard内のlen+pendingとatomic pending→entryをコード照合。秘密redaction/失敗/取消/回収を継承。性能実測の代用とはしない |
| AC6 | 実served nestedDOMとactual別run bearerでfetch/子frame/通常WS/API/worker/eval/parentDOM拒否を観測。直接HEADと自己navigationは許可される所持者の限界。WebRTC未遮断を合格扱いせず信頼境界をdocs/既存設定文へ明記 |
| AC7 | 全子review、37負対照とexact復元、committed独立targetの新恒久入口、SDK/Node24/26/package/HTTP/TLS/既存118回帰の証跡を継承。親cross R1/R2ゼロ。親final独立reviewは次工程 |
| AC-I1 | named open/closeと実失敗status、close後参照404。大きい本文をNDJSONへ載せない実stdIOも確認 |
| AC-I2 | actualcurrent bindingとdisplay id/version、Script nonce/epoch、不明open自動再送無し。02 pending取消/late chunk抑止と03 late consumerDOMを同じproducerへ接続して閉じる |
| AC-I3 | Enter/Space/実Tabでopaque子から外側へ戻る/Escape、内部key/pasteがPTYへ漏れない。子Escape非伝播の限界を記載 |
| AC-I4 | 遅い応答と破棄frameで新focusを奪わない実DOM。作者例はnestedframeへfocusを呼ばず既存FocusLeaseを使う |
| AC-I5 | 実clipboard keyboard paste/入力/wheelでbrowser送信PTY bytes不変、通常PTY再入力。既存browser118は116＋修正対象2の合格を継承、package/SDK回帰もGO |

## 起動確認（親R2）
24恒久configを一時的にcommitted外部入口へ絞りfinally exact bytes/SHA83e43ac1d4619a8fde4564355d537d4c9d0f8fc0296e7a3be1150bea0d223ca5へ復元、外部tracked clean。R1原失敗rawはr1-external-smoke.log（fixture秘密のみ伏字）、R2 rawとprovenanceはexternal-smoke.log／external-env.json。

```text
smoke: 20261117-native-extension-artifacts
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --artifacts
Rust artifact example: actual stdio; exact filesystem stamp; current main/view; known close; stale display version rejected; failed open status; clean EOF: pass
Node artifact example: actual stdio; exact filesystem stamp; current main/view; known close; stale display version rejected; failed open status; clean EOF: pass

Running 2 tests using 1 worker

(node:1262587) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/artifacts-integration.spec.ts:31:44 › actual Rust artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes
[2/2] tests/artifacts-integration.spec.ts:31:44 › actual Node artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes
  2 passed (43.5s)
smoke: pass (exit 0)
```

## 未検証の穴（scope外）
本familyの01→02→03の保留結合は上表で閉じた。Linux以外の実OS／実機GUI、正式な同条件PSS/CPU/latency、上位T7のtask/desktop routingとT8〜T13は未受入。全ネットワーク遮断やOS sandbox、immutable file snapshot、戻らないkernel IOの絶対停止時間は保証しない。人間review／remote pushも未実施で、全タスク完了時に履歴を維持して行う。
