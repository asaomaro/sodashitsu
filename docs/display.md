# 拡張の表示面（Rust版）

拡張は、ペインにパネルや帯を表示できます。現在の基本配置は右のパネルと上の帯です。狭いペインでは縦に並べ、スクロールして操作します。高度な配置・浮動窓・D&DとCLI/TUIの表示操作は後続です。全体の結合検証は進行中で、他OS実機と正式な資源比較はまだ完了していません。

## 画面で使う

見出しには題または名前、拡張ID、user/projectの範囲、実行の短いIDを表示します。見出しの三角ボタンは、この画面だけで折りたたみます。利用者が選んだ開閉は、同じ表示IDの本文が更新されても保持します。現在の表示集合から消えた面や新しいIDは作者の初期値を使います。閉じるボタンは現在の面をサーバから閉じ、他の画面にも反映します。閉じる要求を送っただけで成功とは表示しません。

折りたたむと表示用ウィンドウ・通信・本文取得を回収し、開くと現在の本文を読み直します。読み取りだけの失敗には「再読み込み」を出します。表示面の更新で端末部品やフォーカスを作り直しません。作者が新しい版を設定した場合、その面の内容は新しいウィンドウに入れ替わります。

静的なフォームはTab/Shift+TabとEnterで操作できます。スクリプトの面は、見えている「操作を始める」を明示的に選ぶまで操作対象にしません。操作中のEscapeで、その面の見出しへ戻ります。外へ移動した時、画面外へスクロールした時、非表示や設定画面になった時は操作状態を解除します。

スクリプトが無断でフォーカスを移した場合は元の生存する操作へ戻し、同じペインで60秒に3回繰り返すとスクリプト表示を閉じ、5分間停止します。面や版を変えても停止を解除しません。履歴の上限に達した時も追加のスクリプト表示を停止します。作者が後で新たに設定する面が対象となり、閉じた面を自動復活させません。

## スクリプトの許可と結果

スクリプト表示には、両方の許可が必要です。

- 拡張の登録に `"allow": ["script-html"]` があること。
- ヘッダーの「表示設定」で、現在の設定を読み、「スクリプト表示を許可する」→「確認へ進む」→「確認した設定を保存」と操作すること。新規stateの既定値は禁止です。

project拡張は登録全文と実際のrootに対する承認も必要です。登録方法は[拡張の登録](extensions-registration.md)・[承認](extensions-trust.md)を参照してください。ブラウザも標準JSON reviver sourceを扱える必要があります。対応できない画面はスクリプト能力を広告しません。

禁止にすると現在のスクリプト面を閉じ、準備済みの受け口と未配信データも回収します。再許可だけでは復活せず、拡張が明示的に新たな `display.set` を行う必要があります。既に渡った内容を過去の受信先から消去する保証はありません。

確認の取り消しやEscapeでは保存しません。接続が変わると未確定の確認を破棄します。保存要求後の「閉じる」は受理済み処理の取り消しではありません。「表示設定」の結果一覧で、面が消えた後も同じ操作IDの結果を確認できます。

| 結果の項目 | 意味 |
| --- | --- |
| 反映なし | その処理による反映はない |
| 反映済み | 実際の反映を確認した |
| 受け付け済み | 作者側への受け渡しを受け付けた。作者の処理完了ではない |
| 反映されたか不明 | 未実行と断定できない |
| 回収未確認 | 保存の反映とは別に、処理後の回収を確認できない |

エラーや回収未確認と「反映済み」が同時に出る場合もあります。応答不明や結果が見つからないことだけを理由に、同じ変更を再送しないでください。自動照会は累計30回・2秒間隔までで、開き直しや再接続では回数を戻しません。その後も「結果を確認」で結果だけを読めます。変更の自動再送はしません。

画面側の保持は未完了を含め最大32操作です。サーバの結果にも保持の上限があります。ブラウザを再読み込みすると画面側の履歴は失われるため、必要な操作IDは控えてください。

## SDKで作る

[実際のRust例](../crates/extension-sdk/examples/display.rs)と[Node例](../packages/extension-sdk/examples/display.mjs)を用意しています。SDKは標準NDJSONを所有し、stdoutは専用です。ログはstderrへ出します。ホストの認証情報を直接扱う必要はありません。

```sh
cargo build --release --locked -p sodashitsu-extension-sdk --example display
node -p process.execPath
```

Rust例を登録するEntryです。パスは実際の絶対パスに直してください。

```json
{
  "id": "rust-display",
  "enabled": false,
  "allow": ["script-html"],
  "execution": {
    "kind": "native",
    "program": "/absolute/sodashiitsu-rust/target/release/examples/display",
    "args": []
  }
}
```

Node例では `execution` を次に置き換え、IDを `node-display` などにします。`node` は先のコマンドで確認したNode 24以上の実行ファイルです。SDKのimportは、この例が置かれたパッケージから解決します。

```json
{
  "kind": "javascript",
  "script": "/absolute/sodashiitsu-rust/packages/extension-sdk/examples/display.mjs",
  "args": [],
  "node": "/absolute/node"
}
```

「拡張の登録」でEntryを追加し、内容を確認して保存します。実行するときは登録内容の `enabled` を `true` にして保存します。設定自体の `enabled:false` は、管理画面の有効化だけでは解除しません。

例は最初のペインに静的なパネルと帯を出します。「増やす」でカウンター、「スクリプトを開く」で現在の二条件を確認し、許可されていれば別のパネルを作ります。禁止中は静的な面に理由を表示します。スクリプトの作者コードが実際に起動してからデータを送り、「更新を要求」で現在のデータを更新します。「すべて閉じる」はその拡張自身の面を閉じます。再表示するには拡張を再起動するなど、作者が新たに設定する必要があります。

## 現在のやり取り

SDKの `call` で次を使います。入力のキーはcamelCaseです。返る `display` のmetadataは現在のsnake_caseで、別のキー名を推測して読み替えません。

| method | params / result |
| --- | --- |
| `ext.panes` | paramsなし。現在の範囲にあるペインの配列。対象のUUIDを選ぶ |
| `display.features` | paramsなし。利用可能機能、現在のscriptEnabled、上限、現在のrenderer件数 |
| `display.set` | paneId/name/kind/format/contentと任意のtitle/size/collapsed/ttlMs。返るdisplayに現在のid/versionがある |
| `display.list` | paneId。その所有者のmetadata一覧。本文は含まない |
| `display.send` | paneId/name/data。現在準備済みのスクリプト面へJSONを送り、queued件数を返す |
| `display.close` | paneId/name、またはpaneId/all:true。その所有者の面を閉じる |

同じ所有者・ペイン・名前へのsetは同じidの新しいversionになります。閉じてからsetすると新しいidです。set成功は画面での実行完了ではありません。sendのqueuedも実行完了ではなく、準備済み受信先への受け渡し件数です。

- `display.action`: paneId/displayId/version/operationId/name/action、任意のdata、at。actionはASCII英数字と `_.:-` の1〜64文字、dataは最大64組の文字列から文字列のmapです。
- `display.closed`: paneId/displayId/version/name/reason/at。以前の版の遅い通知で、新しい版の状態を消さないでください。例もid/versionを照合します。

静的なHTMLのbuttonまたはformへ `data-soda-action="save"` のように指定します。buttonのvalueはdata.value、formの文字列フィールドと押したボタンはdataになります。重複したフィールド名やファイルは送信しません。スクリプトの作者APIは `soda.action(name, data?)` と `window` のmessage受信です。戻り値trueは親portへの受け渡しで、拡張の処理完了ではありません。管理API・端末オブジェクト・認証情報は渡しません。

JSONのi64/u64はデータの文字列を主画面でNumberに直さず、表示面で正確に読みます。大きい整数はBigIntになります。Node SDKもBigIntを標準JSONの整数として符号化できます。例のu64最大値は両SDKとも精度を落とさず送ります。

## 上限と境界

| 対象 | 現在の上限 |
| --- | --- |
| 本文 | 1面2MiB UTF-8、全体64面・32MiB、1実行16面・8MiB |
| 同じペイン | panel 4面、band 2面 |
| 本文取得 | 主画面で全体2 pipeline。取り消した実readの回収を待って枠を戻す |
| set | 1実行10件/秒・burst10、本文2MiB/秒・burst8MiB |
| send | JSON 64KiB、深さ8・4096 node、1実行20件/秒・burst20 |
| action data | JSON 8KiB、64項目、key 1〜64 Unicode scalar。現在接続で20件/秒・burst20 |
| name | ASCII英数字とunderscore/hyphenの1〜32文字 |
| title / size / TTL | title 80 scalar、panel 160〜800px・band 24〜96px、TTL指定時1000〜86400000ms |

text/markdown/htmlは固定の隔離ページで描画します。HTMLは無害化し、script・外部リソース・イベント属性などを除きます。スクリプト表示も別のopaqueな隔離ページで、親DOM・認証API・通常の外部通信・evalを許しません。別の拡張プロセスそのものをOS sandboxで隔離する仕組みではありません。

静的表示のDOMは10000 node・深さ64を制限し、見える面の無応答は2秒ping/10秒で閉じます。ただし任意scriptのCPU/heapに硬いOS上限はありません。自己navigationは次のloadで閉じて報告するもので、ネットワーク要求が始まる前の全面的な遮断とは呼びません。

## 開発時の確認

`./scripts/smoke --display` は現在core/サービスと、両SDK例の独立stdio契約を確認します。独立契約の相手は明示fakeで、認可や作者実行の証拠にはしません。`./scripts/smoke --web` は実SDKプログラム・実サーバの現在connection grant/本文/準備・配信Vue・実作者JSを通す試験も含みます。両方とも隔離state/HOME/portと試験専用子プロセスを使用します。既存の稼働サーバ・設定・資格情報へ接続しません。

スクリプト表示には信頼した内容だけを使ってください。Chromium153.0.8010.12の隔離した検証では、CSPの `connect-src` や `webrtc 'block'` を指定してもWebRTCのSTUN UDP要求が待ち受けへ到達しました。HTTP／WebSocketなど通常の通信制限を、全ネットワーク経路の遮断やOS sandboxの保証として扱わないでください。現在のrawは `.aidev/works/20261117-native-extension-artifacts/02-runtime/webrtc-research.log`。
