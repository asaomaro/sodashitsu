# 仕様案 · Vueで手動ヘルパーのWebプレビューを開く

## 表示と管理WS

現行の `WorkspaceSession.vue` が選んだ接続epoch、接続先の結び付け、workspace/pane/run/viewを保持する。同じ `Client` の管理レーンで候補の一覧・登録を行う。登録は名前と整数ポートを送り、停止した候補には開く操作を出さない。Vueからの開始は `preview_prepare` に `workspace_id/pane_id/run_id/id/expected_generation/viewer_id`（全てUUID）を送り、返った `{request_id: UUID}` を現行の表示元に紐付ける。自ら開始した依頼と外部から届いた依頼は、同じ管理WSの `preview_offer_list({viewer_id})` の行 `{request_id, app, status}` で照合する。既存のapp型が返す `workspace_id/pane_id/run_id` と、固定した対象が一致する行だけを使う。自ら開始した場合は準備の依頼IDにも一致させる。

`preview_offer_get` は `{viewer_id:UUID,request_id:UUID}` を送り、`{request_id:UUID,origin:string,url:string,expires_at_ms:正の整数}` を受け取る。余分なキーの無い形を検査する。対象runの出所は直前の一覧行を保持する。準備の依頼ID、対象run、Origin・ポート・フラグメント・期限の現在値を照合し、妥当になった一件だけiframeへ渡す。Originは `http://p<小文字16進32桁>.localhost:<ポート>`、URLは同じOriginに `/.soda-preview/bootstrap` と43字のフラグメントを付けた形。ユーザー情報、クエリ、別パスを含めない。期限は今より後であり、等号から拒否する。秘密の値はDOMのiframeのsrc以外の出力や診断へ渡さない。実装の起点は[調査](research.md) R1・R3。

## 認可とアプリの読取り

1. 管理ページが正規のiframeを組み立てる。管理HTMLの `frame-src` にループバックを追加し、iframeのsandboxを固定版と同じスクリプト、同一Origin、フォーム、ダウンロードに限定する。ローカルネットワーク権限はその案件に検証済みのOriginだけへ委譲する。
2. ブートストラップがチケットを消して認可POSTを終え、文書のload後に、許可済みの管理Originへ固定の認可信号を送る。トップレベルではアプリへ直接遷移する。埋込みではVueが信号の送信元WindowとOriginを現行のiframeに照合し、ナビゲーションごとのランダムなUUIDを用意する。所持するチケット・Cookie・アプリURLを信号に含めない。表示元は同じ管理WSで期待するUUIDを登録し、iframeに送り返す。ブートストラップは送り主が実際のparentであり、現在割り当てられたOriginと一致する場合の一回だけを使う。
3. ブートストラップは信号で受けたUUIDを自身の履歴の予約パスのクエリへ置き、通常の `/` へ遷移する。元のチケットは既に消えている。ブートストラップ文書は `Referrer-Policy: same-origin` を使う。ゲートウェイは認可済みGETで、`Sec-Fetch-Dest: iframe`、`Sec-Fetch-Mode: navigate`、完全一致する同じループバックOriginの予約RefererとUUIDを持つ場合だけを観測する。このRefererは上流へ送らない。同一Originへの302などでは、該当するナビゲーションのRefererを次の同一Origin要求まで保持し、最終2xxでは通常の `no-referrer` に戻す。外部へのリダイレクトにUUIDを送らない。通常アプリHTTPは現行ゲートウェイが応答ごとに `Connection: close` で閉じる。その接続で実アプリの成功応答を物理書出しし、Hyperが正常に終了した場合だけ、そのUUIDを記録する。502、リダイレクト自体、失敗した本文、204・205、SSEの元文書と副資源は成功を記録しない。本文とCSPは実応答のまま運ぶ。最終応答で強制された `frame-ancestors` のいずれかが管理画面のOriginを許さない場合と、ダウンロードとして送られた応答はナビゲーションの完了に含めない。 [調査 R2](research.md) [CSP Level 3](https://www.w3.org/TR/CSP3/#directive-frame-ancestors) [RFC 6266](https://www.rfc-editor.org/rfc/rfc6266.html#section-4.2)
4. `preview_view_readiness({viewer_id, request_id, navigation_id})`（全てUUID）は、同じ表示元が最初に指定したUUIDを現行のoffer一件に保持し、以降は `{read:false}`（現行で書出し待ち）か `{read:true}`（同じUUIDで書出し完了）を返す。別UUID、別役割、失効は `preview_not_found`。ヘルパーは同じ管理WSで `preview_helper_readiness({viewer_id, helper_id, request_id, navigation_id})` を送り、現行の候補世代・役割と登録済みUUIDが一致した場合だけ、一度 `read:true` を記録して `{recorded:true}` を返す。同じ入力の繰返しは同じ結果を返す。通信結果が不明で管理WSを閉じた後に、後続接続から報告を再送しない。表示元は同じWSで確認を続け、25秒の期限までに判断する。
5. Vueは現在のiframeの認可信号、アプリのload、現行の依頼・ナビゲーションUUIDの読取り完了を揃えた後、同じ管理WSで `preview_view_accept({viewer_id,request_id})` を送る。ナビゲーションUUIDは既に現行のofferへ登録されているため、受理要求の項目は増やさない。サーバーは、期待UUIDを登録した案件の `read:false` を `preview_not_found` で拒否する。表示元が期待UUIDを登録せず直接管理APIから受理する案件では、受理操作の既存の表示元・候補・期限の権限条件が適用される。各待ちの前後と実送信前で接続epoch、表示元、依頼ID、iframeを検査する。管理ページはアプリのDOMや本文を読まず、テストはChromeのDOMとフレームの観測を使う。アプリへの重複した試験用GETを追加しない。[調査 R2–R4](research.md)

## 取消と期限

- 表示を選び直した場合は現在のiframeをDOMに保持して隠す。選択を戻せば受理済みの同じID、iframe、アプリ接続を使う。他表示のアプリ処理は続く。
- Vueから開いた準備中の依頼は、依頼が判明していれば元の管理WSで `preview_cancel_prepare` を送る。まだ応答待ちなら返ったIDを元の接続でだけ取り消す。表示元から起動情報を受領済みの案件と受理済みの表示は `preview_view_close` で撤回する。別から来た準備中依頼は現行の許可の解除で失効させる。UIの閉鎖と選択対象変更では先に古いiframeを外し、現在の管理WSだけで後始末する。
- 許可更新は既存30秒。未受理の実表示準備は既存25秒の上限を変更しない。認可信号が取れず期限に達した場合はブートストラップがブラウザーから拒否された可能性を案内し、信号後に読み取りを確かめられない場合はアプリ応答を確認できなかったと表示する。表示許可や接続終了で期限を早められる。ユーザーが次に開く操作を行ったときは新しい依頼を使う。
- 開始・取得・受理・閉鎖は現在の接続に対する操作。失効した古い処理を新しい機器の管理WSに送り直さない。チケットは認可POST後に破棄し、iframeに実アプリのURLを設定したらViewモデルにも保持しない。

## 観測点

- AC1。Vueの候補一覧・登録・開くから実際の管理要求を観測し、一項目ずつ異なる依頼ID、Originポート、期限等号の入力を拒否する。保護対象外の埋込み、別管理Origin、クエリ、期限超過でiframeを作らない。
- AC2。認可204の後に実アプリを保留し、受理は届かない。次の試行は502、さらに次はアプリの2xxとDOM、該当iframeのload、同じ管理WSの受理を順に観測する。別Window、別Origin、古いepochの信号を無視する。別iframeの2xxと現在iframeの502のloadを同時に発生させ、期待するUUIDの `read` がfalseのままで受理しないことを確認する。
- AC3。準備中の閉鎖と、受理済みの閉鎖を別々に発生させる。非表示の状態から同じiframeに戻し、アプリWSを往復して同じ上流のソケットで確認する。別表示を閉じず、古い接続での処理が新しい接続に届かない。
- AC4。現行のVueのボタンからfixtureを開き、実DOMとブラウザーが送った管理WSを観測する。Chromiumで管理サイトのループバック権限を拒否した場合、Vueの権限案内を表示し、実アプリへの接続は0件で、受理要求も出ないことを確認する。許可した経路から実SSHを切り、旧Bの回収と、同じAアプリ・ペイン・run・端末WSの継続を照合する。[調査 R5](research.md)
