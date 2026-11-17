# Node.js拡張SDK

`packages/extension-sdk`は現在のRustホストとNDJSONで通信する、依存ライブラリ不要のESM SDKです。Node.js 24以上を使います。リポジトリ内のprivate packageとして提供し、[配布物の作成・検査](extension-packages.md)を利用できます。npm公開と配布物の導入/有効化は後続です。[Rust SDK](extension-sdk.md)と同じホストへ同時に登録できます。

## 作成と登録

[observer実例](../packages/extension-sdk/examples/observer.mjs)はself-referenceでpackageをimportします。別プロジェクトでは、取得したソースへのローカル依存を指定します。

```json
{
  "type": "module",
  "dependencies": {
    "@sodashitsu/extension-sdk": "file:/absolute/sodashiitsu-rust/packages/extension-sdk"
  }
}
```

```js
import { stdio } from '@sodashitsu/extension-sdk';
const session = await stdio();
try {
  const panes = await session.call('ext.panes');
  console.error('pane count:', Array.isArray(panes) ? panes.length : 0);
  for (;;) {
    const event = await session.nextEvent();
    if (!event) break;
    console.error('event type:', event.type);
  }
} finally {
  await session.close();
}
```

stdoutはSDKのプロトコル専用、ログはstderrです。画面の「登録を編集」へ次のEntryを追加します。パスは実際の絶対パスへ変更してください。[登録形式](extensions-registration.md)に従ってファイルでも設定できます。

```json
{
  "id": "node-observer",
  "enabled": false,
  "execution": {
    "kind": "javascript",
    "script": "/absolute/sodashiitsu-rust/packages/extension-sdk/examples/observer.mjs",
    "node": "/absolute/bin/node",
    "args": []
  }
}
```

実行するときは内容を確認して登録の`enabled`をtrueへ変更します。設定自体がfalseなら管理画面の有効化操作だけでは解除しません。project登録はrootと登録全文を確認して承認し、digest変更後は再承認します。SDKは権限を追加せず、現在のサービスは`ext.features`と`ext.panes`です。`ext.approve`等の管理要求は拡張から使えません。

## 値と呼び出し

型宣言を同梱しています。`call(method, params?, {signal?, timeoutMs?})`はPromiseを返し、paramsは省略またはobjectです。result欠落はundefined、明示nullはnullです。標準JSONのnull/bool/Unicode文字列/有限Number、i64からu64範囲のBigInt、密な配列と通常のデータobjectを扱います。負のゼロも維持します。受信した64bit整数は安全な整数範囲を超えるとBigIntとなるため、通常のJSON.stringifyでそのままログ化しないでください。

重複key、不正UTF8/BOM/surrogate、循環、hole、getter/toJSON/Proxy/custom prototype、undefined/function/symbol、非有限Numberは拒否します。呼び出しごとにUUIDを生成します。受付は最大8要求、送信データは書込中を含め8MiB、要求行4MiB、受信行8MiB−1、eventは32件/8MiBです。深さ48、値のnode数65536を上限とし、pane更新は未取得の古いpane更新を置換します。これらはSDKの保持予算で、VMのheap/PSSや呼出側が保持する解決済みPromiseまで同じ値に制限する意味ではありません。

既定期限はhello 5秒、要求10秒、指定は1〜120000msの整数です。送信前のAbort/期限はCancelledBeforeSend/TimedOutBeforeSend、送信を開始した後はOutcomeUnknownです。後者は相関IDをlate replyまたは終了まで保持します。Promiseを無視しても取消しません。自動再送はしません。

SDKのError/inspect/JSON診断は固定種別と数値だけです。ホストのBusinessエラー本文は`error.service`、event本文は`event.value`から明示的に読みます。本文やparams、Abort reason、任意IO errorを自動診断へ転写しません。

## 終了と標準入出力

`stdio()`の受入対象はGNU LinuxのFIFO/socket型fd0/1と公開Socket APIです。worker、TTY/file、非LinuxはUnsupportedです。起動中・後処理中はプロセス共通claimを保持し、複数importでも排他します。hello失敗後は実解除を待って再試行でき、成功後はプロセス内で永久に再作成できません。

終了時はSDKのread listener/予約を外し、stdinをpauseし、次のturnで公開unrefを呼びます。active stdout書込みはcallbackと必要なdrainまで追跡します。SDKは元fd0/1を閉じず、stdout.destroy/endでFD閉鎖を装いません。`mode:'stdio-released'`はこの利用終了を表します。ホストへEOFを伝えるには拡張プロセス自体の終了が必要な場合があります。

`connect(input, output, options?)`は独自の通常byte Readable/Writableを所有する入口です。objectMode/encoding/既存data・readable消費者は使えません。**process.stdin/stdoutはstdio()で扱ってください。** generic終了はstreamごとにdestroyを試み、実closeとactive callbackの終端を待ち、`mode:'streams-closed'`を返します。

`close()`は共有の終了観測Promiseを返します。5秒超過はShutdownIncompleteでもIOの追跡を続け、後の実終了は`closed()`で確認できます。GCによる暗黙終了には依存しません。終了レポートのreasonは固定原因、unresolvedは最初の終了開始時のPending件数です。queued/writing/sent/timeout後IDを含み、replyを渡したPromise値やIO資源数は含みません。ホストの未実行数ではなく、取得不能はnullです。EOF/異常時は残るeventを排出して異常を一度通知し、明示closeだけeventを破棄します。

## 検証範囲

```sh
./scripts/smoke --node-sdk
# 明示した実行ファイルを検証する場合
SODA_TEST_NODE=/absolute/bin/node ./scripts/smoke --node-sdk
```

Node24.22.2/26.13.1、実Rust JSON producer、実OS pipe・遅いstdout・EPIPE、実サーバと現在のWS grant/承認/root/失効、Rust SDKとの併存を検証します。試験は隔離state/HOME/portを使用します。旧Node版の保存・認証・互換adapterは追加しません。全機能移行、他OSの実機、正式資源比較、拡張配布と業務サービスは[親進捗](migration/progress.md)に残ります。

表示面のset/send/action/closeを扱う現在の実例と、許可・上限・結果の意味は[拡張の表示面](display.md)を参照してください。


## アプリの公開操作

[app作者例](../packages/extension-sdk/examples/app.mjs)は通常のNode.js>=24で動作します。現在Entryのexecutionを`{"kind":"javascript","script":"/absolute/packages/extension-sdk/examples/app.mjs","args":[],"node":"/absolute/bin/node"}`とし、main_view／追加viewsには[Rust作者例と同じ宣言](extension-sdk.md#アプリの公開操作)を設定します。登録・有効化・project承認は現在の管理手順を使います。

`import {appCall} from '@sodashitsu/extension-sdk'`から`appCall(event)`を呼ぶと、app.callではstrictなimmutable DTO、他eventではundefinedを返します。公開型はAppCall／CallTargetです。wire decoderはホストが実際に渡したJSONのbyte範囲と、正規UUID・全field・depth/node・params objectを検査し、未知fieldや旧aliasを受理しません。accessorはcallerのgetter／proxy／toJSONを実行しません。

例はactual register key/versionとcurrent ext.panesの自分のinstanceを使います。visible／semantic incrementは同じBigInt counter更新、echoとapp.resultはexact JSONでu64を保持します。古い表示id/versionや別runへの操作を転用しません。BigIntをJSON.stringifyでNumberへ変換せず、session.callのexact codecへ渡します。

Node24／26の単独契約と実stdio例を確認します。サーバ権限・SDK・実CLI・served Vueの全結合、他OSと正式資源測定は後続受入です。[現在API／CLI](app-runtime.md)も参照してください。

## 成果物を表示する例

[artifact.mjs](../packages/extension-sdk/examples/artifact.mjs)は通常のNode.js>=24と同じSDKを使います。隣の `artifact.html` も同梱してください。execution.scriptへ絶対パスを指定し、宣言と許可は[Rust例](extension-sdk.md#成果物を表示する例)と同じです。

`artifactStamp(await stat(path,{bigint:true}))`、`artifactOpen(session,params)`、`artifactClose(session,reference)` を使います。FS値をNumberへ変換せず、負のmtimeも秒と非負nanosecondへ正確に分割します。成果物のDTOは現在のsnake_caseであり、以前のfield別名を受け付けません。返された `reference.path` は秘密で、通常inspect／JSON出力はredactされます。通常の `session.call` と同じ取消／結果不明の扱いで、自動再送しません。

## 新しい作業ペインへの依頼

`taskKinds`／`taskPrepare`／`taskStart`／`taskStatus`／`taskCancel` とTypeScriptの現在型、static formの実例は[拡張タスク](extension-tasks.md)を参照してください。通常のNode.jsを使い、未知の起動を自動再送しません。
