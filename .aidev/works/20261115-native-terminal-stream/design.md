# 仕様: native端末の継続配信と再接続

## 概要
Rust唯一のPTY/parser ownerからsemantic描画snapshotをpublishする。clientへraw app VTを解析させない。途中UTF8/VT/REP/syncはserverの同じprocessorに残り、確定後のcell更新だけを表示する。Vue/TUI adapterは後続親taskでcurrent契約へ直接接続する。

## 設計方針
research F2の実験を理由にvisible ANSI+raw再解析を退ける。変更rowだけをcompactに所有しsnapshot間でArc共有する。非購読時は描画cacheを持たない。全raw journalは不要。rowの内部stamp(id,revision)はcache参照で、domain実体は引き続きUUID。

## 対象範囲
owned grid/terminal render observation、server panes owner/hub/lifecycle/ws/http、current操作producer/consumer、実通信試験/smoke/docs。画像実装/Vue画面は後続で未完了を維持する。20〜30 file程度を段階的task commitで扱う。

## 依拠する既存の事実
research F1〜F8/A1〜A6が根拠。特に crates/terminal/src/live.rs LiveSession::feed/flush_expired/finish_input、third_party/alacritty_terminal/src/grid/row.rs Row、crates/server/src/runtime/panes/owner.rs run、hub.rs Slot、ws.rs run、lifecycle.rs ClientLeaseを一次照合した。現WSはstate_readのみで新購読APIは未実装。

## インターフェース / データ構造
- terminal RenderCache::capture(&LiveSession) -> Result<RenderSnapshot>。両bufferに行順/履歴数/cursor、行はArc<RenderRow>。RowStampは内部のみ。RenderRowはUTF8 text1本、各columnの(text byte length,width)をpacked u16、semantic style/link spans、wrapを持つ。Native flagsはwireへ出さない。underline5種/default/index/rgb/named色、bold/dim等を独立型へ写す。wide spacerは空text/幅0。結合文字上限64のnative cellを壊さない。
- snapshotにactive buffer、cursor表示/形/blink、palette overrides、入力mode（paste/appcursor/appkeypad/focus/mouse/kitty keyboard）とtitle/cwd/progressを含む。server hidden parserやtab/savedcursor/REPはclientへ複製せず、次の確定snapshotで表現する。
- render固有row payloadはUTF8+packed cells+styleの合計で有界。default16MiB/pane、共有budget128MiB/server。snapshot時の再利用はrow stamp一致の時だけ。budget超過は観測失敗でPTY本体は停止しない。cache/key/row数は現在両bufferのrow数以内、累計行を保持しない。
- GET /api/v1/panes/{id}/statusはtextと独立の有界run/status/exit照会。可視textが413でも新接続が現在runを取得できる。
- WS current requestはstrict tagged JSON(id,method,params)。state_readを維持、pane_subscribe(pane_id,run_id)、pane_unsubscribe(pane_id)、pane_ack(pane_id,run_id,sequence)、pingを追加。購読は接続あたり最大8、server32接続。認証後welcomeのconnection_id(UUID)を受け、入力/resize/stopにconnection_idとrun_idを必須指定する。HTTPも同じlease/run fenceへ直接変更。接続終了/失効後のepochは無効。create/startはgrantのみで新runを生成する。
- streamはJSON transaction: begin(pane_id,run_id,base_sequence|null,sequence,geometry/buffer行順/modes/metadata)、rows(変更rowのpage)、commit(sequence)。row参照はopaque文字列でnative stampを文字列化、JSON数値精度に依存しない。snapshot/差分のどちらも送信順序を守りcommit前を画面に適用しない。初回base=nullは全row、次回は送信済snapshotから新規/変更rowだけ。辞書は新しい行順で参照するrowだけ残す。各frame最大1MiB、snapshot transaction最大16MiB、1rowがframe上限を超えたら観測失敗。sequenceはrun内checked u64の10進文字列。

## 振る舞いの詳細
owner controlで初回snapshot取得とwatch登録を同じserialized点で行い、その後最大30fpsで最新確定状態をpublish。watchは最新1個で累計output queueを持たず、送信中の変更は次回current snapshotとの差分で表現する。paneごと最大1 transactionを送信しcommitのpane_ackを待つ。ACKは同pane/run/sequence一致のみで通知形式(id:0、replyなし)。ACK3秒超過は1013、重複/古い/未来のACKは1008。ACKは送信済transactionの数で有限となるため通常queryの20/秒枠には数えない。coalesceを欠落と誤解せずtransaction base/commit順序で識別。snapshot自体は不変で送信途中に書換えない。非購読になったcacheは解放する。resize/sync期限/EOFもpublish対象。EOFのfinal view/exitを配信しrun終了を明示。domain保存完了後だけstate_changedを送る。reconnectは新connectionと現在runを照会しsnapshotから開始、旧操作を自動再送しない。stop/start後のrun不一致は409。

## ドメイン固有の考慮
唯一のquery ownerはserver。購読だけでquery responseを二重発行しない。raw PTYはchunkごとにlossy変換しない。HTTP accepted intent/namespace lease/保存/child cleanupの所有を維持。snapshotの途中状態とはserverが未確定parserを保持したまま更新を続けられる意味で、clientにnative実行状態の逆シリアライズ権限を渡さない。初回Node移行や旧schema readerなし。

## エラー処理 / 異常系
認証/Origin/失効は既存境界を使用。入力はactive connection+runをhub admission/owner処理時にも確認、staleを明示拒否。unknown pane404/run409/queue429/observation413。送信3秒、idle60秒、half transaction/resource/slowreaderは1013で接続終了し新snapshot必須。正常PTY/他接続を停止しない。globalstopはaccepted jobとchild settlementを既存順序で待つ。renderer budget failureは通知してwatch終了、PTYは継続。

## 受け入れ基準との対応
- AC1: rootが隔離stateのrelease HTTP/TLS serverを起動し実shellからsnapshot/update/exit/domain保存後イベントをWS/WSSで読む。
- AC2: research/parser_probe.rsと手製VT fixturesから両grid/履歴/色/underline/リンク/UTF8分割/REP/alt/sync/resizeを入力、確定semantic状態と受信commit再構成を比較する。
- AC3: 隔離serverのWS切断/再接続、同UUID stop-start、通常server restart、旧connection/run/sequenceの正負入力を試す。
- AC4: bounded budget/queue/時限を小さくしたfixtureと実slowreader/logout/globalstopを使い、別client/PTY継続、query唯一性、child/FD settlementを検証する。
- AC5: 上記owned fixturesのscoped tests/必要な負対照、全consumer静的検査、release+committed外部smoke/独立review/local commitsとdocs/親台帳で記録。画像/OS/正式性能の受入は行わない。
