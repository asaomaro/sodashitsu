# 表示面（Rust版）

拡張やLinuxのペイン内で動くプログラムは、ペインにパネルや帯を表示できます。パネルは上下左右または浮動窓、帯は上下に置けます。狭いペインでは端末と選んだパネルを縦に並べます。独立TUIの本文表示は対象外です。 [ペインで使うsodactl display](sodactl.md#ペインでパネルや帯を表示する)

## 画面で使う

見出しには題または名前、作者、実行の短いIDを表示します。ペインの「表示面」メニューから面ごとの場所・開閉、側の大きさを選べます。見出しの移動つまみはドラッグでも配置できます。同じ側のパネルは発行順に並び、下の一覧から一つを選びます。見出しの三角ボタンでたたみ、一覧から開き直せます。「表示を閉じる」はサーバーから面を閉じ、他の画面にも反映します。

帯は上下を合わせて表示域の3分の1以内に収めます。空間不足で隠れた帯は下の一覧、または「表示面」メニューの「開く」で選べます。選んだ帯が大きいときは、その帯の中をスクロールして本文を操作します。狭い画面では先に配置領域をスクロールし、帯が見える位置で帯の中をスクロールします。帯を選んでもパネルの選択は変わりません。

浮動面は最初は閉じています。開いてから見出しをドラッグして動かし、周囲の取っ手で大きさを変えられます。メニューの「窓を移動」「窓の大きさ」では矢印キーで調整し、Shiftで大きく動かし、Enterで確定、Escapeで取り消します。側のつまみも矢印・Home・EndとEnter/Escapeで操作できます。メニューの「端末に戻る」から現在の端末へ戻ります。狭い場合の一時的な縮小や選択は保存した配置を変えません。

配置の優先は面ごとの利用者の選択、作者の指定、表示設定の既定（未指定ならパネルは右、帯は上）です。開閉も利用者の選択が作者の初期値より優先されます。面の設定や側の大きさはメニューから個別に消去でき、表示設定でまとめて初期化できます。設定はブラウザーの保存領域に保持し、同じペイン・作者run・種類・名前の更新、閉鎖後の再作成、再読み込みに使います。別runには引き継がれません。面は最大256件、側は128件、全体は192 KiBまで保持します。保存できない場合は画面に知らせ、そのページだけに適用します。選択中の面と窓の重なり順は保存しません。遠隔画面では現在この表示面を配信しません。登録済みアプリの主面と明示ビューはそれぞれの配置を使います。Linux WebViewは共有画面を使いますが、WebView再起動後の保存は対象外です。

折りたたむと表示用ウィンドウ・通信・本文取得を回収し、開くと現在の本文を読み直します。読み取りだけの失敗には「再読み込み」を出します。表示面の更新で端末部品やフォーカスを作り直しません。作者が新しい版を設定した場合、その面の内容は新しいウィンドウに入れ替わります。

静的なフォームはTab/Shift+TabとEnterで操作でき、trusted Escapeで現在の面の見出しへ戻ります。合成イベントを退出に使いません。スクリプトの面は、見えている「操作を始める」を明示的に選ぶまで操作対象にしません。操作中のEscapeで、その面の見出しへ戻ります。外へ移動した時、画面外へスクロールした時、非表示や設定画面になった時は操作状態を解除します。

スクリプトが無断でフォーカスを移した場合は元の生存する操作へ戻し、同じペインで60秒に3回繰り返すとスクリプト表示を閉じ、5分間停止します。面や版を変えても停止を解除しません。履歴の上限に達した時も追加のスクリプト表示を停止します。作者が後で新たに設定する面が対象となり、閉じた面を自動復活させません。

## スクリプトの許可と結果

ヘッダーの「表示設定」で、現在の設定を読み、「スクリプト表示を許可する」→「確認へ進む」→「確認した設定を保存」と操作します。新規stateの既定値は禁止です。拡張の作者には、登録の `"allow": ["script-html"]` も必要です。

project拡張は登録全文と実際のrootに対する承認も必要です。登録方法は[拡張の登録](extensions-registration.md)・[承認](extensions-trust.md)を参照してください。ブラウザも標準JSON reviver sourceを扱える必要があります。対応できない画面はスクリプト能力を広告しません。

禁止にすると現在のスクリプト面を閉じ、準備済みの受け口と未配信データを回収します。ペインの待機履歴から未受信のスクリプト操作も取り除きます。再表示には再許可のあと、作者による新たな作成が必要です。既に渡った内容を過去の受信先から消去する保証はありません。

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

例は最初のペインに左の静的パネルと下の帯を出し、スクリプト面は右に置きます。「増やす」でカウンター、「スクリプトを開く」で現在の二条件を確認し、許可されていれば別のパネルを作ります。禁止中は静的な面に理由を表示します。スクリプトの作者コードが実際に起動してからデータを送り、「更新を要求」で現在のデータを更新します。「すべて閉じる」はその拡張自身の面を閉じます。再表示するには拡張を再起動するなど、作者が新たに設定する必要があります。

## 現在のやり取り

SDKの `call` で次を使います。入力のキーはcamelCaseです。返る `display` のmetadataは現在のsnake_caseで、別のキー名を推測して読み替えません。

| method | params / result |
| --- | --- |
| `ext.panes` | paramsなし。現在の範囲にあるペインの配列。対象のUUIDを選ぶ |
| `display.features` | paramsなし。利用可能機能、現在のscriptEnabled、上限、現在のrenderer件数 |
| `display.set` | paneId/name/kind/format/contentと任意のtitle/size/collapsed/ttlMs、panelのdockまたはbandのedge。返るdisplayに現在のid/versionがある |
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

`SODA_TEST_FIXED_BIN_DIR=/absolute/candidate ./scripts/smoke --display-layout-fixed` は固定された soda・sodactl・soda-desktop-webview・display-example と現在のVue資産を使い、実PTY・Chromium・GTK/Wryを検証します。

`./scripts/smoke --pane-display` はLinuxの配布ビルドで、実PTYとCLI、通常ログインしたVueとiframe、ローカルソケットの切断、既存のRust・Node拡張の表示を確認します。

`./scripts/smoke --display` は現在core/サービスと、両SDK例の独立stdio契約を確認します。独立契約の相手は明示fakeで、認可や作者実行の証拠にはしません。`./scripts/smoke --web` は実SDKプログラム・実サーバの現在connection grant/本文/準備・配信Vue・実作者JSを通す試験も含みます。両方とも隔離state/HOME/portと試験専用子プロセスを使用します。既存の稼働サーバ・設定・資格情報へ接続しません。

スクリプト表示には信頼した内容だけを使ってください。Chromium153.0.8010.12の隔離した検証では、CSPの `connect-src` や `webrtc 'block'` を指定してもWebRTCのSTUN UDP要求が待ち受けへ到達しました。HTTP／WebSocketなど通常の通信制限を、全ネットワーク経路の遮断やOS sandboxの保証として扱わないでください。現在のrawは `.aidev/works/20261117-native-extension-artifacts/02-runtime/webrtc-research.log`。

## プロジェクトの成果物

実行中の拡張は、現在のアプリまたは追加ビューに結び付く明示プロジェクト内の単一ファイルを `artifact.open` で選択できます。現在のLinux backendでHTML／UTF-8テキスト／PNGを扱います。拡張の `script-html` 許可と全体のスクリプト表示許可が必要です。cwdをプロジェクトとして推測しません。相対パスの各成分でsymlinkを拒否し、通常ファイルの正確なmetadataを確認します。

要求は `{pane_id,instance_id,path,kind,stamp}` です。stampの `size,device,inode,modified_seconds` は正確な10進文字列、`modified_nanos` は0〜999999999の整数です。古い数値stampや別名fieldは受け付けません。`kind` は `html`／`text`／`image`、最大1GiB。内容全量の文字コード／PNG検査は行わず、kindはContent-Typeの宣言です。

成功は `{token,path,expires_in_ms:900000}`。pathは `/display-artifacts/` に続く64桁hexの短命なbearer URLです。所持者が読むことができ、cookieは要求しません。tokenとURLをログや診断へ出さず、選んだsandboxed iframeだけへ渡してください。SDKの参照型は通常のDebug／inspect／JSON診断で秘密を表示しません。明示的なpath accessorは秘密を返します。

`artifact.close` の要求は `{token}`。その実行の所有者だけが参照を閉じられます。未知token／別所有者でも応答は同じ `{}` です。別所有者の参照は変更しません。停止、bindingやprojectの変更、許可の取消、期限で失効します。同じprojectへ戻しても以前の参照は復活しません。画面を閉じただけで通信取消が確定するとは限らず、作者は既知参照をcloseしてください。結果が不明なopenを自動再送しないでください。未知参照は期限や実行停止で失効します。

GETとHEADだけを扱い、HEAD本文は0です。配信前や各chunkで現在性と変更を再確認し、変更時は409、その後は404になります。ヘッダー送信後の失敗は本文の打切りです。metadata検査は不変snapshotの保証ではなく、既に送ったbyteは取り消せません。

| 資源 | 上限 |
| --- | --- |
| 予約と参照 | 全体128／実行8、参照15分 |
| open受付 | 実行ごと毎秒10、同時4 |
| ファイルIO | 実行4／待ち8、応答待ち5秒 |
| 配信 | 同時4、chunk最大64KiB、15秒／進行待ち5秒 |

既存HTTP接続全体の20秒制限も適用されます。遅い読者に長時間のダウンロードを保証しません。開始したOSのIOは実際に終了するまで所有し、待機timeoutを実IOの終了とは扱いません。

HTMLの成果物もopaqueなsandbox内です。親DOM、本体API、通常のHTTP／WebSocket、別成果物のfetchや子frameをCSPで制限します。既知のbearerへの成果物frame自身のnavigationは可能であり、所持者による直接読出しと同じ限界があります。WebRTC等を含む全通信の遮断は保証しません。信頼する拡張と成果物だけを使ってください。

[共通の表示例](../packages/extension-sdk/examples/artifact.html)は「成果物を開く」「成果物を閉じる」を提供し、遅い応答をframe nonceと操作世代で捨てます。入力を端末へ送りません。成果物内のEscapeは外側へ伝播しないため、Tab／Shift+Tabで外側の操作へ戻ってからEscapeを使います。任意の成果物がfocusを閉じ込めないことまでは保証しません。

`./scripts/smoke --artifacts` は両言語の実作者例と、隔離した実サーバ／現在のsession grant／HTTP／served Vueの結合を確認します。単独のstdio試験は認可の証明とは扱いません。他OSと正式なPSS／CPU測定は全体移行の後続です。
