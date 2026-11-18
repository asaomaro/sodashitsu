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
