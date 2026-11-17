# Rust拡張SDK

`sodashitsu-extension-sdk`で現在のSodashitsuホストとNDJSON通信できます。[実例observer](../crates/extension-sdk/examples/observer.rs)は、実runのhelloを確認し、`ext.features`・`ext.panes`・pane更新通知を扱います。拡張から管理操作`ext.approve`を呼ぶ例は、ホストの`unsupported`を確認するためのものです。

現時点ではリポジトリ内のpath依存です。[配布物の作成・検査](extension-packages.md)を利用できます。crates.io公開と配布物の導入/有効化は後続です。JS拡張はNode.jsで動作し、[Node SDK](node-extension-sdk.md)を利用できます。

## 作成・登録

GNU Linuxで実例をbuildします。

```sh
cargo build --release --locked -p sodashitsu-extension-sdk --example observer
```

画面の「登録を編集」から、次のEntryをuser登録へ追加します。`program`はbuildしたファイルの絶対パスへ変更してください。登録全体をファイルで設定する場合は[現在の登録形式](extensions-registration.md)を参照してください。

```json
{
  "id": "rust-observer",
  "enabled": false,
  "execution": {
    "kind": "native",
    "program": "/absolute/sodashiitsu-rust/target/release/examples/observer",
    "args": []
  }
}
```

確認して実行する際は登録を編集し`enabled:true`へ変更します。設定自体の`enabled:false`は管理画面の利用者による有効化だけでは解除しません。project登録は、同じEntryをプロジェクトの登録へ追加し、登録全文とrootを確認して別途承認します。内容のdigestが変われば再承認が必要です。

別のRustプロジェクトで作る場合の依存例です。pathは取得したソースの場所に合わせます。

```toml
[dependencies]
sodashitsu-extension-sdk = { path = "/absolute/sodashiitsu-rust/crates/extension-sdk" }
tokio = { version = "=1.54.1", features = ["rt", "macros", "net", "time"] }
serde_json = "1"
```

```rust,no_run
use sodashitsu_extension_sdk::{CallOptions, Options, Session};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut session = Session::stdio(Options::default()).await?;
    let panes = session.client()
        .call("ext.panes", None, CallOptions::default()).await?;
    eprintln!("pane result present: {}", panes.is_some());
    while let Some(event) = session.next_event().await? {
        eprintln!("event: {}", event.kind());
    }
    session.close().await?;
    Ok(())
}
```

stdoutはSDK専用です。ログ・診断はstderrへ出します。SDKのDebug/Displayは固定種別と数値だけを表示します。ホストのエラー本文は`error.service().map(|e| e.message())`、イベント本文は`event.value()`から明示して読むことができます。秘密を含み得る本文をそのままログへ出さないでください。

## 呼び出しと終了

`Session::stdio`はLinuxのpoll可能な標準入力/出力を複製して所有し、非ブロッキングのIOとして扱います。IOとtimeを有効にしたTokio runtimeが必要です。成功したstdio接続はプロセス内で一度だけで、二度目は`AlreadyClaimed`です。constructor失敗/取消時も実IOが終了するまで所有を保持し、その後に再試行できます。標準入力/出力を他のスレッドや別の通信処理と共有しないでください。

両IOが終わると元のFD設定を復元し、SDKが所有する複製を閉じます。プロセス共通の元stdin/stdoutは閉じません。ホストへEOFを伝えるためにプロセス終了が必要な場合があります。非Linuxのstdio helperは`Unsupported`です。`Session::connect`へ独自のowned `AsyncRead`/`AsyncWrite`を渡す入口もあり、呼び出し元は取消可能なtransportを提供します。他OSの製品受入は未完了です。

`session.client()`はclone可能です。`client.call`のFutureを初めてpollすると要求受付を試み、SDKが毎回新しいUUIDの相関IDを生成します。引数はmethodと省略可能なobject paramsです。返却型は`Result<Option<serde_json::Value>>`で、`None`はresult項目の欠落、`Some(Value::Null)`は明示nullです。機能の可否は`session.hello().supports(method)`で調べられます。SDK自体はホストの権限を増やしません。

要求枠や送信予算の不足は未送信の`Busy`、不正引数は`InvalidInput`、送信前の期限切れは`TimedOutBeforeSend`、終了は`ClosedBeforeSend`です。送信開始後の期限切れや切断は`OutcomeUnknown`で、ホストの処理が未実行とは限りません。呼び出しFutureをdropした場合も同様です。SDKは自動再送しません。送信開始後の相関IDと要求枠は遅延応答か接続終了まで保持するため、応答のない要求が続けばBusyになります。

期限はhello待ちが既定5秒、callが既定10秒で、どちらも1ms〜120秒の範囲で設定できます。`session.close()`は終了要求を出し実IO終了を最大5秒待ちます。期限超過は`ShutdownIncomplete`で、回収taskは継続します。Session dropも終了要求を出します。正常EOF・closeやfault後の`closed()`レポートは実IO終了を示し、ホスト上の処理取消や呼び出し元が保持するValueの破棄を意味しません。Tokio runtime自体を強制終了した後の回収継続は保証しません。

`next_event()`は単独consumerです。終了後も既存の有効イベントを排出し、正常終了は`Ok(None)`、faultはErrorを一度返して以後`Ok(None)`になります。Sessionの消費close/dropは残イベントを破棄します。

終了レポートの`unresolved`は`Option<usize>`です。通常の終了処理で取得した未解決件数は`Some(n)`で、その後に終了待ちが中断しても保持します。coordinatorの異常で件数を取得できなかった場合は`None`で、0件とは断定しません。

## 上限

| 対象 | SDKの上限 |
|---|---|
| 要求 | 同時8枠。応答済みでもFutureが結果を消費/dropするまで枠を保持 |
| 拡張→ホスト | JSON行4MiB、送信中/queue合計8MiB（LF込み） |
| ホスト→拡張 | JSON行8MiB−1、8KiBずつ受信。reply保留を含むencoded予算8MiB |
| JSON構造 | 深さ48、node65536。重複key、不正UTF8/非有限値等は拒否 |
| イベント | 32件/encoded合計8MiB。未読のext.panesは最新へ置換。他のoverflowはObservationLimitで終了 |

受信partial frameとdecode中の一つのValueは別の有限な一時領域です。encoded予算はプロセスのheap/PSSの保証値ではありません。呼び出し元が取り出したValueを保持する分は呼び出し元の所有です。LF/CRLFを受け取り、空白行は無視します。行の途中EOFは`Truncated`、未知/重複応答ID・不正hello/未広告eventは`Protocol`です。ホストの通常入力上限4MiBは変更していません。

## 検証

```sh
./scripts/smoke --sdk
```

SDK unit/duplex/実pipe、開いたstdinを保ったままの実例終了、実サーバのuser/project登録・実画面接続による承認・root限定pane通知・新digestの再承認・失効・通常再起動を検証します。すべて隔離state/portです。Node実行の回帰は`./scripts/smoke --extensions`で確認します。OS実機・正式性能測定・配布パッケージ・業務サービスは全体計画の後続項目です。

表示面のset/send/action/closeを扱う現在の実例と、許可・上限・結果の意味は[拡張の表示面](display.md)を参照してください。


## アプリの公開操作

[app作者例](../crates/extension-sdk/examples/app.rs)を`cargo build --release --locked -p sodashitsu-extension-sdk --example app`でbuildできます。現在Entryの`main_view`を`{"title":"SDK app","display":"sdk-app"}`、追加`views`を`[{"id":"details","title":"詳細","placements":["right","left","top","bottom","float"],"targets":["tab","pane"]},{"id":"progress","title":"進捗","placements":["band-top","band-bottom"],"targets":["tab","pane"]}]`とし、execution.programへ実ファイルの絶対パスを指定します。最初はenabled:falseで登録を確認してから有効化します。project登録の承認は別途必要です。

作者は`app.register`でincrement／echoを公開し、返されたactual key/versionを保持します。SDKの`app.call` decoderはstrict現在値を検査し、`event.app_call()?`で`Option<AppCall>`を取得できます。`AppCall`／`CallTarget`はSDKから再exportします。DTOは実行権限ではありません。実run、固定対象と一度配送の権限はホストが検査します。

例はcurrent ext.panesの自分のmain binding／追加viewだけを描画し、追加面の名前にinstance UUIDのhyphen無し32文字を使います。画面ボタンとsemantic incrementは同じcounter更新へ進み、echoと結果はu64を保持します。表示の古いid/version、別run/key/version/instanceを現在操作へ転用しません。作者errorは部分効果を否定しません。

現在の単独検証はliteral NDJSON peerを使う実作者processです。実サーバの認証・SDK・CLI・served Vueの全結合はアプリfamilyの親で受入します。[現在API／CLI](app-runtime.md)を参照してください。

## 成果物を表示する例

[artifact.rs](../crates/extension-sdk/examples/artifact.rs)を `cargo build --release --locked -p sodashitsu-extension-sdk --example artifact` でbuildします。現在Entryの `execution.program` に実行ファイルの絶対パス、`allow:["script-html"]`、`main_view:{"title":"成果物","display":"sdk-artifact","requires_project":true}` を指定します。追加ビューは非bandの配置と `requires_project:true` を宣言できます。設定は内容を確認して有効化し、全体の表示設定でもスクリプト表示を許可します。

例は現在の `ext.panes` から一つのmainまたは非band viewと明示projectを選び、project内の `report.html` を開閉します。複数の例の面を同時に出す用途ではありません。APIは `artifact::Open`／`Stamp` と `Client::artifact_open`／`artifact_close`。Linuxの `artifact::stamp(&Metadata)` はFS値を正確に取得します。`Reference::path()` は秘密です。SDKはunknown結果を再送しません。期限、配信、隔離の限界は[成果物の契約](display.md#プロジェクトの成果物)を確認してください。

## 新しい作業ペインへの依頼

現在のtask DTOと5つの `Client::task_*` helper、確認・取消を備えるstatic formの実例は[拡張タスク](extension-tasks.md)を参照してください。準備は非起動、開始は既知IDだけで、自動retry／自動pollは行いません。
