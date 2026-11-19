# 検証記録 — Vueの接続先担当依頼

## 開発中の確認

新規4件を含むVueの対象12件、型検査、配布アセットのビルドが通過した。開発用の実Chromiumでは、実OpenSSH先で両SDKが登録した5件の一覧、A画面の切断、承認の連打と応答の喪失、同じ操作IDの照会、実PTYの起動を確認した。Aの保存済みフォーカスを別のペインにした後も、ブラウザーは承認結果が指したペインを表示した。

## 失敗の証跡

初回の隔離環境では、`pnpm` の起動場所が `web` の外だったため、Corepackは既定版を選んだ。配布用コマンドを既存の `--machine-web` と同様に `web` 内で実行する形へ戻した。[実出力](external-pnpm-failed.log) [検証情報](external-pnpm-failed.json)

```text
Downloading the pnpm 12.21.0 binary for linux-x64...
Error: ERR_PNPM_BAD_PM_VERSION

  × This project is configured to use 12.10.1 of pnpm. Your current pnpm is
  │ v12.21.0
  │ Corepack invoked pnpm with this version, and pnpm does not switch versions
  │ when running under corepack.
smoke: fail (exit 1)
```

独立レビューで指摘された履歴の上限を、同じ画面内で100件に到達するブラウザー試験で再現した。修正前の配布アセットでは101件目の操作ボタンが無効のままだった。接続先の一覧と起動応答をこのケースだけ制御し、結果不明の1件と確定済みの結果を表示している状態で確認した。[負対照の出力](negative-receipt-capacity.log)

修正後の開発検証では、同じ101件目を承認でき、結果不明の行は同じ画面に残って再承認できなかった。続けてAのWebSocketを保ったまま実SSHのB回線を切り替え、前の照会応答を途中で保留した。古い画面を閉じたあとに応答を流し、同じA画面で新しいBの `connection_id` を使うこと、古い結果が新しい画面に出ず承認も再送されないことを確認した。

## 受け入れ基準ごとの判定

- AC1 pass — 実Chromiumで遠隔ワークスペースを選び、一覧の4件と続きの1件を確認した。要求の `workspace_id` と対象行の作業ファイルはブラウザーで確認した。
- AC2 pass — Aの通常WebSocketを閉じると依頼画面が閉じ、再接続後の画面はAの新しいIDを使った。Aを維持したままBだけをつなぎ直した場合も古い照会が終了し、次の明示承認は新しい物理接続IDを使った。連続クリックを受けた承認の送信は一件だった。
- AC3 pass — Aが承認を処理した後の応答をブラウザーから失わせた。同じ操作IDの照会で成功を表示した。100件の保持後に新しい依頼を操作でき、結果不明の行は再承認できなかった。Aの保存済みフォーカスを別のペインに変更してから開いても、ブラウザーは結果の正しいペインを表示した。元の切替・未保存・保留の経路は既存のリモートワークスペース試験も通過した。
- AC4 pass — Linuxの隔離A/B、実OpenSSH、実SDK、配布したVueと実Chromiumで検証した。実PTYは作業ディレクトリのマーカーで、利用者の表示と要求はブラウザーのDOM・要求・WebSocketで観測した。

## 起動確認

製品 `af3b8d0` の隔離worktree、専用出力先、私用HOMEで、全Vue 532件とChromium 2件が通過した。ビルドしたアセットは追跡ファイルと一致し、外部worktreeは追跡差分なし。恒久smoke52件を同じバイト列に復元した。[全出力](external-machine-web.log) [検証情報](external-machine-web.json)

```text
smoke: 20261119-native-machine-operator-web
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-operator-web
smoke: pass (exit 0)
```

最終製品 `df3f4f8` でも同じ配布コマンドで、全Vue 532件とChromium 2件が通過した。100件保持後の回復と結果不明の保持、Bの実SSH回線を再接続する間の照会の終了と新しい接続IDを含む。配布アセットを再生成した後も外部worktreeに追跡差分なし。恒久設定52件を復元した。[再検証の全出力](external-machine-web-r2.log) [再検証の検証情報](external-machine-web-r2.json)

## この工程の検証範囲

AとBは同じLinux利用者の隔離プロセス。CLIの代わりに固定プログラムで実PTY、指示の受け渡し、runを確認した。遠隔ファイル画面は現在読取り専用で、既存の未保存確認はローカルから遠隔へ移る経路で検証した。Bの拡張への起動結果の報告と追加指示、TUI・デスクトップは後続の工程で扱う。
