# VSCode/CDPの外部companion

既存VueのCDP接続候補へ、起動済みのVSCodeの画面を明示的に共有する外部clientです。RustサーバーがNodeを起動する仕組みではありません。候補のRust relayとVue接続は実装・検証中で、通常の配布入口とWindows/WSL自動起動は未完了です。

companionを使うPCにはNode 24以降と、CDPを有効にして起動したVSCodeが必要です。この手動clientはVSCodeを起動しません。CDPはそのPCのloopbackだけで利用し、SodashitsuへはそのPCから到達できるHTTPSのorigin（同じPCでの確認はHTTP loopback）を指定します。

共有元Bの通常画面で［＋接続ビュー → VSCode → 共有元を接続］を開き、招待tokenを取得します。このフォルダで、画面に示された次の形のコマンドを利用者が実行します。

```sh
node ./cdp-bridge.mjs --soda "https://soda.example.com" --token TOKEN --remember --allow-input --allow-fit
```

CDPの既定接続先は`http://127.0.0.1:9222`です。別ポートは`--cdp http://127.0.0.1:PORT`、対象一覧は`--list`、対象の明示は`--target ID`を使います。入力を許可しない場合は`--allow-input --allow-fit`を外します。サイズ追従だけの許可はできません。招待は5分・一回限りで、資格をログや共有ファイルへ転記しません。

登録後はAで接続先Bを選び、同じVSCode画面の［登録済みの共有元］から接続します。毎回閲覧から始まり、［操作する］で操作を許可します。［共有を停止］はcapture/操作/追従を終え、登録したcompanionを待機へ戻します。［登録を解除］はその資格を失効させます。

`--remember`を付けた場合は、同じユーザー領域のcompanion設定を使って次回`node ./cdp-bridge.mjs`で待機へ戻ります。複数登録は初回と次回の両方に`--profile PATH`を指定します。これは外部client自身の設定で、RustはNode版の設定を読み替えません。登録しない一回だけの共有は`--remember`を外し、停止後に新しい招待で接続します。

元実装から無改変で取り込んだ3ファイルとMIT表記の識別は[PROVENANCE.md](PROVENANCE.md)にあります。Rust版の受入検証や自動起動の成功を示すファイルではありません。
