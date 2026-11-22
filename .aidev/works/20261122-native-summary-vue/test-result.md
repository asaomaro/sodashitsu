# 検証結果 · Vueで現在の会話を要約する

## クライアント、ワイヤ、既存経路

- Vueの型検査とVitest107件が通過した。150秒で同じ管理WSに取消を送ること、元要求が終わらない時の155秒での回収、タイマーより先に着信した遅い応答、再送のない再接続、旧購読の解除を観測した。保留したキャッシュが新しい会話購読を止めないことも確認した（`/tmp/soda-native-summary-vue-held-cache-client.log`）。
- Rustのワイヤ3件、モデル候補6件、既存要約ランナー19件が通過した。モデル候補の取得では、Claudeの初期化入力だけを送り、Codexの既存Unixソケットから複数ページを読んだ。遅延時の同じ機器のキャッシュ、実ブリッジで会話と並行する取得、旧接続切断後の実子回収、上限と期限、親の連携環境変数を除去した子を観測した（`/tmp/soda-native-summary-vue-catalog-wire.log`、`/tmp/soda-native-summary-vue-catalog-r4.log`、`/tmp/soda-native-summary-vue-runner-regression.log`）。
- 通常WSからの要約と保存、実OpenSSHを介したA/Bの原文の境界と旧接続の拒否を再実行した（`/tmp/soda-native-summary-vue-existing-runner.log`）。

## 実ブラウザー

配布VueをChromiumで開き、A/Bに異なる記録とCLIを置いた実OpenSSH先へ移動した。ダイアログを開いただけのCLI起動は0件だった。現在の機器でモデル候補を得て、設定したモデルと推論を実行に使った。初回、差分、再作成の入力を分けて観測し、実行の失敗後も以前の本文を保持した。保存値は同じBに接続した後も使えた（`/tmp/soda-native-summary-vue-browser-r6.log`）。

- TabとEnterで作成し、Escapeで元の操作へ戻った。モデル欄への貼付、本文のコピーとホイールが端末入力を起こさず、閉鎖後は実端末で入力が通った。
- 要約中の同じ管理WSでpingを確認した。明示的な中止、ウィンドウの閉鎖、別ペインの選択、別機器の選択、物理SSHの切断、報告交代を別々に起こして実子孫を回収した。

## 負対照

非モーダルの最初の候補では、生成ボタンが無効になるとフォーカスを失い、Escapeを押しても画面が閉じなかった。操作直後に見出しへフォーカスを戻した（`/tmp/soda-native-summary-vue-browser-r1.log`）。

旧候補では実SSHの成功済みキャッシュ応答をブラウザーの受信前に保留し、Bのペインから会話交代を報告しても、現在会話を確認する状態のまま新しいIDが出なかった（`/tmp/soda-native-summary-vue-held-cache-negative.log`）。

```text
Locator: getByRole('dialog', { name: '会話の要約' }).getByText('replacement-cached-only-b')
Expected: visible
Timeout: 2500ms
```

## 旧応答と読取り上限

修正後の実Chromium・OpenSSHでは、旧キャッシュの成功応答を保留したまま新しい報告を表示できた。成功応答を同じ表示WSで遅れて渡す場合と、実SSH切断後に旧表示WSから渡す場合を分け、新しい会話の本文が入れ替わらないことを確認した。110,000文字を含む実記録を要約し、モデル入力に先頭があり末尾が無いことと、画面の部分要約表示を確認した（`/tmp/soda-native-summary-vue-browser-r7.log`）。

## 外部worktreeでの配布検証

`dbbae1c9` でクライアント107件、Rustモデル候補6件とワイヤ3件、実Chromium・OpenSSHと従来の専用要約経路を確認した。書式とクリーン状態を含むスモーク3本が通過した（`/tmp/soda-native-summary-vue-fixed-dbbae1c9.log`）。旧キャッシュの回収を修正した `6a532d54` でも外部のリリースビルドと実ブラウザー、従来の専用要約、書式、クリーン状態の5本が通過した（`/tmp/soda-native-summary-vue-fixed-6a532d54.log`）。通常の同じ管理WSで専用生成がまだ稼働中でも、新しい報告の購読に応答するRust試験が通過した（`/tmp/soda-native-summary-vue-held-cache-rust.log`）。

## フォーカスと推論設定の再確認

前候補は、要約中に作業先を選んだ後に選択先の操作へフォーカスが残らず、試験の述語が失敗した（`/tmp/soda-native-summary-vue-focus-negative.log`）。独立した試行では、既に保存された推論 `high` に対して現在のモデルが `medium` だけを返すと、選び直しの案内が無かった（`/tmp/soda-native-summary-vue-effort-negative.log`）。

```text
Expected: true
Received: false
- Timeout 5000ms exceeded while waiting on the predicate
```

```text
Locator: getByRole('dialog', { name: '会話の要約' }).getByText('現在のモデルから推論設定を選び直してください。')
Expected: visible
Timeout: 5000ms
```

修正候補 `10baf885` では、移動先のフォーカスを維持し、前の保存値を画面に表示して生成と保存を止め、対応する推論を選んだ後の実行を確認した。外部のクリーンなworktreeで型検査・Vitest107件、リリースビルド、実Chromium・OpenSSH、クリーン状態のスモーク4本が通過した（`/tmp/soda-native-summary-vue-fixed-10baf885.log`）。
