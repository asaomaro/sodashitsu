# Linux x86_64の基盤をインストールする

アーカイブはGNU Linux x86_64向けです。展開した `bin/soda` がサーバー、操作用TUI、組込みのVueを提供し、同じフォルダーの `bin/sodactl` で操作できます。基盤の起動にはRustやNode.jsの開発環境が不要です。Node製拡張、音声合成とデスクトップには各機能の個別の依存があります。

## 初めて起動する

アーカイブを展開して、展開先の絶対パスを使います。最初のペインが作業ディレクトリを保存するため、更新後も利用するプロジェクトへ移動してから起動します。

```sh
tar -xzf sodashitsu-linux-x86_64-コミット.tar.gz
export PATH="/absolute/sodashitsu-linux-x86_64-コミット/bin:$PATH"
soda_state="$HOME/.local/state/sodashitsu-rust"
cd /absolute/project
soda --state-dir "$soda_state"
```

起動時に表示されたURLをブラウザーで開けます。最初からサーバーを前面で起動する場合は、上と同じ状態を指定します。同じ状態ですでにサーバーが稼働している場合は、表示されたURLを利用します。

```sh
soda serve --state-dir "$soda_state"
```

最初の起動だけログイントークンが表示されます。ローカル用の既定はループバックの空きポートです。TUIと前面サーバーには同じ状態の絶対パスを指定します。 `manifest.json` にはビルド元コミット、対象、Rust版、同梱手順書のコミットと各ファイルのSHA-256が入っています。

## Rust版を更新する

1. 新しいアーカイブを別フォルダーへ展開します。前面の `soda serve` は起動した端末でCtrl+Cを押し、終了まで待ちます。TUIから起動したサーバーはTUIを閉じた後も稼働します。自分のプロセスを `ps -ww -u "$(id -un)" -o pid=,args=` で確認し、以前のbin/soda、`__serve-detached`、設定済みの `--state-dir` が一致したPIDだけへ `kill -TERM PID` を送り、プロセスの終了を確認します。
2. 新しい `bin` を使い、既存の状態を指定して起動します。CLIも同じ新しい `bin` のものを使います。
3. 起動に失敗したときはエラーを確認し、正常に保存された現行形式の状態を同じ引数で指定して、以前の `bin/soda` を起動できます。以前のバイナリを使うときは、その版が読み込める状態形式を確認してください。

## Cursorで会話や通知を要約する場合

Cursorの要約にはNode.js 22.13以上と任意のCursor SDK 1.3.1が必要です。アーカイブ内の `libexec/sodashitsu/cursor-summary/` で、利用者が次のコマンドを一度実行して依存を導入します。基盤の起動時や要約時に自動インストールは行いません。SDKとその依存本体はアーカイブに同梱しません。

```sh
cd /absolute/sodashitsu-linux-x86_64-コミット/libexec/sodashitsu/cursor-summary
npm ci --ignore-scripts
```

認証には `CURSOR_API_KEY` またはSDK専用の `~/.cursor/sdk/auth.json` を使います。通常のCursor CLIログインは自動流用しません。SDK未導入・認証なしの場合は、その要約実行先を利用できないと表示します。他の機能は利用できます。要約にはモデルを明示的に選びます。モデル候補の取得に用いる `cursor-agent --list-models` と、SDKによる要約生成は別の処理です。

## ソースからアーカイブを作る

GNU Linux x86_64の開発環境で、Git、Python 3.12以上、リポジトリが指定するRustを用意します。

```sh
python3 scripts/package-linux.py /absolute/package-output
```

既定はHEADです。別の固定コミットを使う場合は `--revision COMMIT` を指定します。Gitから書き出した固定ソースでRustをリリースビルドします。同梱の利用手順書は配布スクリプト側のHEADから読みます。アーカイブの互換性はビルド環境のGNU libcとシステムライブラリに依存します。
