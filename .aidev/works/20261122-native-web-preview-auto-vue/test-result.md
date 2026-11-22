# 検証結果 · VueからWebプレビューヘルパーを自動起動する

## 配布候補の起動

固定候補 `5883592d` を外部のクリーンなworktreeで起動した。Vueの型検査とVitest100件、実Chromium・OpenSSHの自動・手動の2系統、Playwrightの権限所有とCLIヘルパーの2件、worktreeのクリーン状態の確認が通過した（`/tmp/soda-native-preview-auto-vue-fixed-5883592d.log`）。

- AC1、AC-I1。明示許可を押す前にWatchを開始しない。ローカルのAと実OpenSSH先Bの実アプリを開いた。Bで二つの異なる登録アプリを二つのペインCLI要求から開き、Bで記録されたヘルパーIDが一致した。一方を閉じた後、もう一方のアプリWebSocketが応答し、全体の閉鎖ではその表示許可のUnwatchを受理した。
- AC2、AC-I2。PC確認を拒否する通信制御、期限後の正規応答、別iframeから届く同一内容、SSH再接続後の古いメッセージをそれぞれ使った。旧確認は開始0件、新しい確認は開始1件。Aの操作WSだけを切り替えた場合はBの表示接続が残り、明示再試行で新しい許可を取得した。接続済みヘルパーを停止すると同じ表示許可の更新がヘルパー消失を検知し、再試行で接続した。
- AC3。自動開始を拒否した後、古い許可を解除して新しい手動用IDを受け取った。旧IDの手動ヘルパーを拒否し、画面のA URLとB UUIDで配布CLIを接続して実アプリを表示した。
- AC-I3〜5。Tabによる許可、再試行、手動への切替、個別アプリとプレビュー全体の閉鎖を確認した。確認iframeはフォーカスを取らない。全体の閉鎖で起点に戻り、一時的に別ペインを選んで実PTYに入力して戻っても元のアプリは同じソケットで応答した。プレビュー上のキー・ホイールは端末に送られなかった。

## 負対照

Aの操作WSだけを失った場合にBまで終了する旧候補では、`vueOperatorDrop` がタイムアウトした（`/tmp/soda-native-preview-auto-vue-live-negative-r3.log`）。同じ表示先でヘルパーが消えた時の修正だけを外したVueでは、実サーバーが停止を受理し、同じIDのWatchが `helper_connected:false` を返した後、再試行の表示が出なかった（`/tmp/soda-native-preview-loss-control.log`）。最新版は両方の操作を通過した。

手動ヘルパーの既存Playwright試験では、仮想時刻を短時間で繰り返し進めると、表示接続が入れ替わった（`/tmp/soda-native-preview-auto-vue-fixed-9d62055e.log`）。接続済みの手動ヘルパーも画面から「接続を確認」できるようにし、実際の更新操作で同じ状態遷移を確認した。自動更新と期限は別の実WebSocket試験で検証した。

## 個別閉鎖の再確認

前候補はB表示WSの閉鎖応答を保留すると、個別閉鎖の直後にプレビューの操作へフォーカスが戻らず、アサーションで失敗した（`/tmp/soda-native-preview-close-focus-negative.log`）。修正候補 `0d318a3c` は外部worktreeでリリースビルド、同じ実Chromium・OpenSSHの自動接続試験とクリーン状態の確認が通過した（`/tmp/soda-native-preview-close-focus-fixed-0d318a3c.log`）。Bの二つ目のアプリをTabとEnterで閉じ、応答前に許可操作へフォーカスが戻る点と、利用者がその後選んだアプリ名欄のフォーカスを応答後も維持する点を観測した。別表示のWebSocketは応答し続けた。

```text
AssertionError: {'operation': 'vueClose', 'type': 'AssertionError', 'trace': ['display close reply withheld']}
```
