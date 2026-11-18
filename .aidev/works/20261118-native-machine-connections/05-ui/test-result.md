# テスト結果: 接続先のVue画面

## T1 公開契約と管理クライアント
- `vue-tsc --noEmit` と9件の関連Vitestが成功した。接続先・起動・物理接続と操作の照合、既知拒否と結果不明、8 KiB送信上限、重複形式と不正SSH宛先を検証した。
- 回帰の境界8件を個別に変えて型検査通過・指定ケース失敗・元bytes/SHA復元を確認した。生ログは `negative/t1/` と `negative/t1-r2/`。
- root WebSocketと実ブラウザーへの結線、接続先ビューの切替は後続タスクで確認する。

## T2 接続元と選択中のワークスペースの所有
- `vue-tsc --noEmit`、Vitest 491件、Rust HTTP 4件が通過した。typecheck・buildを含め、接続元購読の拒否と不正ACK、古い応答body、復旧中の新しい物理接続、realmの一致を確認。
- 実SSH + Rust 2台 + CLIで、scopeの物理IDを省略したHTTPの拒否、誤った物理IDでのread・変更の拒否、通常経路を確認。Aで照合に使うヘッダーはBへ転送しない。
- 5件の制限を変えた試験で型検査通過・指定FAILED・元bytes/SHA復元を確認した。記録は `negative/t2/` と `negative/t2-r2/`。
- 初回の接続復旧検証では、同一realmに復旧しても端末DOMの比較が失敗した。表示用の前回runを、現在の入力権限と分けて保持するよう変更した。失敗の生ログを `t2-terminal-identity-failure.log` に記載。
- 現行buildのserved Chromiumで4件が通過した。実A/Bの同UUIDで接続先を分離し、元peer/realmに再接続しても端末DOMを維持し、前後の入力がBだけに届いた。JS/CSSの配信バイトはbuildと照合。既存localのログイン、IME・貼り付け、切断時の非再送、ログアウトも確認した。

## T3 接続先とワークスペースの切替
- `vue-tsc --noEmit`、配信ビルド、Rustリリースビルド、Vitest 497件が通過した。
- served Chromiumで実OpenSSHとRust A/Bを使い、同一のpane UUIDを分離し、Bの実一覧から明示したワークスペースを開いた。キーボードでフォーカスを循環させ、IME中のEscapeを抑え、閉じると元のボタンに戻った。確認で「戻る」を既定にし、取り消した編集が元のファイル画面へ戻った。確定して移ると他の画面へ本文を持ち込まなかった。
- 実Aへファイル保存を1回送り、成功応答のみブラウザーに届かない状態を作った。サイドバー経由も確認を要求した。Bへ明示切替後に元のPCと実リクエストのIDだけを保留一覧に表示し、本文・パス・再送はなかった。実Bへの入力と同一peer復旧後の端末DOMを維持し、served JS/CSSはビルドとバイト一致した。既存localのブラウザー回帰3件が通過した。
- 64件の境界、期限、機器ごとのキー、承認した内容・peerと現行の照合をVitestで検証した。旧表示操作では照会への取消通知と実終結を区別し、書込・照会の遅い結果を採用せずに回収を待った。型検査に通して指定試験を失敗させる変異6件と元bytes/SHAの復元を `negative/t3/` に記録した。R2後の修正は最終crossにも渡す。

## T4 接続先の管理
- `vue-tsc --noEmit`、Vue配信ビルド、Rustリリースビルド、Vitest 503件が通過した。管理操作の競合、照会・取消の相関、ログインの失効、8件上限、15分期限、期限を越えた応答の保留解除を検証した。
- served Chromiumと実OpenSSHで、名前・SSH宛先・状態フォルダを入力して登録した。既定の取消、Tab/Shift+Tab、Enter/Space、IME中のEscape、SSH宛先欄への貼り付け、復帰フォーカスを確認した。端末への入力フレームは増えなかった。
- 実登録の202応答だけを切断し、管理画面を閉じても元のIDから照会して成功を表示した。別操作でrevisionが変わったとき、元の確認のまま変更を送れなかった。無効化で復帰を選ばない場合は実Bの失効した画面に留まり、選択した場合は閉開後の明示照会で成功を確認してからこのPCへ戻った。新しい管理フォームを書いている間に届いた応答はその入力やフォーカスを変更しなかった。
- 型検査を通した変異でVitestの指定ケース5件を失敗させた。管理フォーム保護だけを外した配信ビルドで同じE2Eが新しいドラフトの値を見失い、元ソース・JS/CSSのSHAとRust実行物を復元した。結果照会テストは表示結果を観測してから必要な操作を繰り返す形に改め、元の配信で再度通過した。証拠は `negative/t4/`。

## T5 接続先のワークスペースと読取ツール
- 型検査、配信ビルド、Rustリリース、Vitest 506件が通過した。相手先の時計を前後にずらした観測と規約一覧、読み取り専用の編集・保存・保存状況照会の拒否を検証した。4つの判定の変異で型検査通過・指定テスト失敗・元SHA復元を確認した。記録は `negative/t5/`。
- served Chromiumの実A/B試験で、Bの明示したプロジェクトから同名ファイルのB側の本文、本文検索・行位置、Bのスキル本文、Bの対象実行の担当情報を確認した。ブラウザーが送った全ツール操作に現在のB scopeと物理IDがあり、編集・保存要求は発生しなかった。PJ未設定と保護タブの操作不可の理由も画面で確認した。
- Bのワークスペース作成と画面への追加、PTYの入力とresize応答、物理接続だけの復旧、Bプロセス再起動で新規peerになった際の入力停止と明示選び直しを確認した。元のscopeとローカルの同UUIDへ引き替えず、新scopeを表示した。試行時はフィクスチャの新peer照合とモーダル終了待ちに不備があり、実bridgeに基づく照合とブラウザー側の終了観測に改めた。現在の同一配信成果物で31.4秒で通過した。

## 正式test 初回の差し戻し

独立worktreeでの起動確認は、実行場所に `packageManager` の宣言が無いためCorepackが先に別バージョンを選び、Vue試験が始まる前に停止した。画面コードの修正後のローカルブラウザーは31.3秒で通過済み。

```text
smoke: 20261118-native-machine-connections/05-ui
note: 起動確認は work 全体の性質なので、記録は親 20261118-native-machine-connections に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-web
Downloading the pnpm 12.21.0 binary for linux-x64...
Error: ERR_PNPM_BAD_PM_VERSION

  × This project is configured to use 12.10.1 of pnpm. Your current pnpm is
  │ v12.21.0
  │ Corepack invoked pnpm with this version, and pnpm does not switch versions
  │ when running under corepack.
  help: Align the "packageManager" field in package.json with
        "devEngines.packageManager", or invoke pnpm directly (without
        corepack) so it can switch versions automatically.
        If you want to bypass this version check, you can set the "pmOnFail"
        configuration to "warn" or "ignore" (e.g. via --pm-on-fail=ignore). If
        using "devEngines.packageManager", you can set its "onFail" to "warn"
        or "ignore"

smoke: fail (exit 1)
```

恒久スクリプトはVueパッケージのディレクトリでpnpmを起動するよう修正する。

## T6 と正式再検証

対象はコミット `8adb62f`。独立worktreeと独立Cargo target、隔離HOME・Corepackキャッシュ、実OpenSSHとChromiumで `aidev smoke` の恒久 `--machine-web` を実行した。関連Vitest 108件、型検査、Vueビルド、Rustリリース、実A/Bブラウザー1件、通常のローカル回帰3件が成功した。Vue全体は同じ実装を使用する506件が成功済みで、独立worktreeの108件はその内数。独立worktreeの追跡ファイルと34本のsmoke設定はバイト単位で確認した。配信されたJSとCSSもブラウザー試験で成果物と照合した。詳細は `external-web.log` と `external-web.json`。

| 基準 | この子での確認 |
| --- | --- |
| AC1、AC2、AC8 | ネイティブな登録・状態照会・取消の境界、無効化、明示切替、結果不明と同じIDの扱い、古いrevisionの送信拒否。 |
| AC3、AC4、AC7 | 接続元の実認証とBのscope・物理ID・実PTY。物理再接続の端末保持と、実B再起動後の旧scope入力停止・明示再選択。 |
| AC5、AC6、AC9、AC10 | Bでのworkspace作成・入力・resize・PJ読取、ローカルの回帰、有限台帳と旧応答の回収、恒久smokeと配信成果物の照合。 |
| AC-I1、AC-I2、AC-I3、AC-I4、AC-I5 | 実ブラウザーの開閉と復帰、同じIDの明示照会、通常ワークスペース内の切替失敗時の元PJ・ドラフト復元、Tab・Enter・Space・IME・clipboard・wheel、他フォームのフォーカスとPTYの境界。 |

同じ切替・管理のブラウザー試験を変異した配信でも流した。元ペインの復元だけを外すと元PJの表示を確認できず、別操作による旧結果の再評価を復活させると新しい操作結果の画面が消えた。各ケースの出力とソースSHAは `negative/cross/` に記載。Bの通常終了ではPTY停止の通知も届き得るため、新peerへ暗黙移動していないことは旧ワークスペース画面の要素を観測した。同一peerの物理再接続では端末要素の同一性を引き続き観測した。

## 未検証の穴

親の統合testで、レジストリ・OSピア認証・AのOpenSSH所有・A/B中継・CLI・served Vueを通した全15ACを照合する。この子の実SSH試験は同一OSユーザーの隔離環境で行った。他OS、実際に別UIDで動くプロセス、正式なPSS・CPU比較はこの子の判定範囲外。

## 独立最終R1からの修正検証

- 型検査とVueビルド、Rustリリースビルド、Vue全体506件が通過。現在のBが失効するのを監視で確認し、WebSocketのclose通知と本文の2回目のハッシュ計算を遅延させ、Bで取得済みの旧本文が表示されないことを実Chromiumで確認した。確認画面に移動先の名前を表示し、再起動後のBで旧ワークスペースが消えた場面でも既定の選択で同じ接続先へ戻れた。
- 一時的な一覧購読拒否は同じこのPCのWebSocketで復旧し、一覧の再試行を表示した。実A/Bブラウザーは33.9秒で通過。設定のブラウザー試験では追跡終了の取消・確定、フォーカス復帰、再送や再照会を起こさないことを確認した。
- ハッシュ待ち中の同期失効と同じWebSocketでの再試行を個別に外すと、配信したコードの指定ブラウザー観測が失敗した。アプリ・表示では追跡の削除を無効にすると新規操作に必要な枠が戻らず、指定Vitestが失敗した。元のbytesとSHA、Vue資産とRust実行物を復元済み。証跡は `negative/review-r1/` と `negative/review-r1-unit/`。
- コミット `6240e8a` の独立worktreeで恒久 `--machine-web` を再実行した。関連Vitest 134件、実A/Bブラウザー1件、通常ローカル3件、表示設定の追跡終了1件が通過。元の34コマンド設定のSHAと独立worktreeの追跡ファイル一致、配信したJS・CSSのビルドとの一致を確認した。結果は `external-web-r2.log` と `external-web-r2.json`。

## 独立最終R2からの修正検証

追跡を終了できる条件を、実際の送信と照会の終了、最後の記録の状態、残りの自動照会から判定する。最後が受付済みでサーバー側の記録を失った操作、終結済みの結果不明、結果が返らず照会を終えた操作を扱う。送信中・照会中・自動照会が残る受付済み・成功確定の記録では終了操作を提供しない。Appと表示の `not_found` を使った回帰に加え、以前の受付済みガードを戻した2変異で型検査通過・指定Vitest失敗・元SHA復元を確認した。Vue全体507件が通過。証跡は `negative/review-r2-unit/` と `review-r2-vue-units.log`。

## R3再検証の差し戻し

`f96cf09` の独立環境で関連135件と実A/Bブラウザーが通過した。通常ローカルの試験は、意図的に不正フレームを受信させるテストで入力欄が消え、キー入力の待機を続けた。実際にブラウザーが送った端末入力の後に不正応答を注入し、ブラウザーのエラー状態を観測するようテストを修正する。

```text
[1/1] tests/machine-workspace.spec.ts:30:1 › the served Vue workspace sends terminal input through the selected machine scope
  1 passed (32.2s)

Running 3 tests using 1 worker

(node:296832) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/3] tests/browser.spec.ts:9:1 › login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry
[2/3] tests/browser.spec.ts:47:1 › network reconnect gets a new connection and never replays an old input batch
[3/3] tests/browser.spec.ts:56:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
  1) tests/browser.spec.ts:56:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab

    Test timeout of 30000ms exceeded.

    Error: locator.press: Test timeout of 30000ms exceeded.
    Call log:
      - waiting for locator('.pane-surface[data-active=true]').getByLabel('端末への入力', { exact: true })
        - locator resolved to <textarea tabindex="0" autocorrect="off" spellcheck="false" aria-label="端末への入力" autocapitalize="off" aria-multiline="false" class="xterm-helper-textarea"></textarea>
      - elementHandle.press("a")
      - element was detached from the DOM, retrying


      57 |  let malformed=false;
      58 |  await page.routeWebSocket('**/api/v1/ws',route=>{const server=route.connectToServer();route.onMessage(message=>server.send(message));server.onMessage(message=>{const frame=JSON.parse(String(message));if(malformed&&frame.event==='terminal_begin'){malformed=false;route.send(JSON.stringify({...frame,cols:'bad'}));}else route.send(message);});});
    > 59 |  await login(page,soda);await create(page,soda);malformed=true;await input(page).press('a');await expect(page.getByRole('status')).toHaveText('更新エラー');await expect(page.getByRole('alert')).toContainText('画面の更新を検証できませんでした');
         |                                                                                  ^
      60 |  await page.getByRole('button',{name:'再接続',exact:true}).click();await expect(page.getByRole('status')).toHaveText('接続済み');await expect(input(page)).toBeFocused();
      61 |  const other=await context.newPage();await other.goto(soda.url);await expect(other.getByRole('status')).toHaveText('接続済み');await page.getByRole('button',{name:'ログアウト',exact:true}).click();
      62 |  await expect(page.getByLabel('ログイントークン')).toBeFocused();await expect(other.getByLabel('ログイントークン')).toBeFocused();
        at /tmp/soda-native-live-external-omw5fkrr/worktree/web/tests/browser.spec.ts:59:82

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-malformed-current--dc76b-ogout-revokes-the-other-tab/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-malformed-current--dc76b-ogout-revokes-the-other-tab/error-context.md


  1 failed
    tests/browser.spec.ts:56:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
  2 passed (38.8s)
smoke: fail (exit 1)
```

再現した競合はテストの注入開始位置にあった。実際にブラウザーから送った `pane_input` を確認してから次の `terminal_begin` を 1 回だけ壊し、注入回数も明示的に検証するよう変更した。独立 worktree でビルドした f96cf09 の起動バイナリで、該当のブラウザーテストを 2 回繰り返し、両方通過した。

## 独立配信 R4

コミット `45cc4fc` を独立 worktree・独立 target・隔離 HOME で `aidev smoke 20261118-native-machine-connections/05-ui` の恒久 `--machine-web` から確認した。対象 Vue unit 135 件と実ブラウザー 5 件（A/B 1、ローカルの端末 3、表示設定 1）が通過した。製品差分の直前の全 Vue unit は 507 件で、R4 の差分はテスト注入の同期だけ。通算の受入は 507 unit と 5 browser の 512 件とした。

Rust から配信した JS と CSS が Vue ビルドと一致し、独立 worktree の追跡ファイルに差分なし。起動確認設定 34 件は SHA-256 `fa00aa6429bfc46888c95301b6017b393ce4dd446b0d3849c14e2e52308692a0` に復元した。証跡は `external-web-r4.json` と `external-web-r4.log`。

## 親横断点検からの UI 修正

A の現行接続の HTTP エラーを B のファイル・規約・担当情報の専用エラーの前に照合する。送信前503は接続不能、送信後502は結果不明、読み取りの世代変更は失効として扱い、混雑は対応するビューの既存の状態へ渡す。本文の余分な項目、重複、型、ステータスの不一致から送信前を断定しない。接続失効で変更結果を確認できない場合は結果不明のまま保持する。

中継エラーの適用、読み取りの分類、厳密な JSON を個別に外すと、同じ対象試験が3ケースとも指定の値で失敗した。ソースは各ケースの後に完全復元。記録は `parent-negative-*.log` と `parent-negative.json`。

コミット `a2fb7b4` の全Vue単体508件と実 A/B ブラウザー1件が通過。型検査・配信 JS/CSS の照合も成功した。ブラウザーで固定503と502を各1回注入し、表示を区別し自動再送せず、その後に新しい意図を明示してBで作成できることを確認した。以前のコミットのローカル3件と表示設定1件は親の正式結合で同じ製品から再検証する。

親横断 R2 の再現では、409 に結果不明の JSON を乗せると確定競合に分類された。通常の A 中継エラーと B の固定エラーについて、HTTP ステータス、JSON メディア型、本文の厳密な照合を確定拒否の条件にした。既知の B の409は競合として扱い、409の不一致JSONとHTMLは結果不明を維持する。通常のローカル HTTP と既存 B 専用読み取りエラーの解釈は維持する。

JSON 不一致と非 JSON のそれぞれで、ステータスだけで判定する変異を適用し、指定の回帰が失敗することとソースを完全復元したことを確認した。ポジティブは Vue 全33スイート508件、型検査、Vueビルドを通過。根拠は `parent-r2-*.log` と `parent-r2-restored.sha`。

コミット `1167b4e` の実A/Bブラウザーは成功。配信 JS/CSS を照合し、503・502・矛盾した409を順に提示した結果、接続失敗と結果不明の表示を区別し、各操作は一度だけ送られた。最後の利用者の新規操作は B で正常に成立した。

## 親最終 R1 からの成功応答の修正

作成・構造変更・削除・開始・停止・サイズ変更の共通経路で、スコープ付き応答の成功ステータス・メディア型・現行スキーマを同じ結果判定の中で検証する。送信済みかつ正規の成功を確認できない場合は結果不明を維持する。停止の終了情報は既存の端末用デコーダーで検証し、通常のローカル経路のエラー表示は既存どおり。正しい形式で本文読み取り中だった試験は、モックにも実作成と同じ201/JSONヘッダーを設定して世代切替の観測点を保った。

201の不正本文の変換と、202の成功ステータス照合を個別に外した場合、指定の試験はそれぞれ異なる箇所で失敗。復元後の全Vue508件と型検査・ビルドは成功した。証跡は `parent-final-*-negative.log` と `parent-final-restored.sha`。

コミット `94cb695` の実 A/B ブラウザーも成功。配信資材を一致確認し、未送信の503、結果不明の502、矛盾した409と本文欠落の201を注入して表示を確認した。自動再送がなく、最後に利用者が明示した正常な201だけで B のワークスペースが開いた。

R6の指摘を受け、リモート変更の成功JSONにも既存の重複キー拒否デコーダーを適用した。停止応答はサーバーと同じ四条件を照合し、リーダーと入出力の回収が済み、タイムアウトとgroup signal errorがない時にだけ成功とする。変更前の実装で追加した2ケースがそれぞれ失敗し、修正後は全Vue509件および型検査・ビルドが成功した。負対照の生出力は `parent-final-r6-before.log`。

コミット `be64163` の実 A/B ブラウザーで、正規の201の後に作成済みの B 端末を明示停止し、回収の四条件・画面の停止表示・新しい明示起動を確認。配信 JS/CSS も一致した。単体509件と実ブラウザー1件を合わせ510件として記録する。
