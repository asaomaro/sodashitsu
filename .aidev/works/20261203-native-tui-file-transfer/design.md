# 仕様：通常TUIから現在の端末へファイルを送る

## 概要

Linuxの通常TUIに `prefix+f` を追加する。手元PCの絶対パスを入力し、一覧・件数・合計サイズ・宛先を確認して送信する。ローカル先は既存の dropped-file HTTP、登録SSH先は現在の端末WebSocketを使う。保存確認済みパスのうち入力上限に収まる完全な先頭列を順番どおり一回の入力にまとめ、同じrunを表示したまま利用者の通常入力を再開する。

## 設計方針

- 選択と確認は既存の端末オーバーレイで行い、送信中は生きた端末表示の見出しに進捗を出す。送信中の通常入力を既存列に保留することで、転送結果と同一runでの入力順を対応づける。
- 一束の中は一件ずつ保存する。手元ファイルの検査と読み込みはTUIが所有する一個のLinux子プロセス、宛先確認・送信と入力は親TUIが担当する。サーバーの認可・保管・SSH中継を既存の経路で使う。

## 対象範囲

- `crates/tui/src/{input.rs,input/extended.rs,interactive.rs,view.rs,view/tab.rs,view/tab/file_transfer.rs}` と通常TUIの接続交代点。固定pane/tabとグラフ内端末への導線は設けない。
- TUI内のファイル読み出しとHTTP/SSHクライアント。候補は新規 `file_source.rs`、`connection/dropped_file.rs` と既存 `connection/{tab,machine}.rs`。同じ配布バイナリの子プロセス起動に限り `crates/server/src/bin/soda.rs` の内部dispatchを追加する。
- 通常TUIの利用手順と隔離環境の検証。既存のサーバーAPI、保管形式、Web入力の動作、SSHの通信仕様を使う。

## 依拠する既存の事実

- F2–F5。 `crates/protocol/src/dropped_file.rs::{FileName,DropDirectory,declared_length}` が保管名とサイズを定める。 `crates/server/src/runtime/http/dropped_file.rs::{receive,length,rejection}` は接続grantとrunを束縛し、宣言長・名前を受ける。 `crates/server/src/runtime/dropped_files/ingress.rs::{admit_remote,receive,Saved::response}` が保管時と応答公開時の権限を検査し、保管中のsettlementを所有する。保存後の権限失効でも成功パスを受け取れない場合がある。
- F4・F6–F8。 `crates/protocol/src/dropped_file/remote.rs`、`crates/server/src/runtime/ws/dropped_file.rs::{Screen::accept,Screen::deliver}` により、actorはTerminalClient、begin／chunk／commit／cancelは一つの接続に属し、chunkは256 KiB、サーバーの同時受付は4。 `crates/machines/src/control.rs::DROPPED_FILE_UPLOAD_CAPABILITY` が広告、`crates/server/src/runtime/machines/proxy/websocket.rs::websocket_input_bytes` が中継上限の根拠。 `Endpoint::open_socket` は現行routeを使い、`connect_http` は登録SSH先を拒む。 `TabConnection::{request_id,receive,reply}` が物理WS上の単調IDと未所有replyの検査を持つ。Rust Webの `web/src/{client,dropped-file}.ts` は既存のパス検査・paste・chunkペースの参照。
- F9–F11。 `view/tab.rs::{owner,active_target,publish_frame,resume_input,send_bytes}` は選択、run、描画、そのframeのACKを結ぶ。 `interactive.rs::{Job,Interactive::take,Interactive::accept}` は有界列と一件の入力ACK待ちを持つ。 `view/tab.rs::{pause_for_overlay,write_overlay,resume_paused_tab}` と `view/tab/{pane_transfer,pane_management}.rs` は画面の確定と復帰の参照。 `input.rs::{Decoder::discard_input,Decoder::feed_batch,route_key}` と `input/extended.rs::ExtendedKey` が分割入力、貼付、修飾キーを扱う。現在の通常起点は `crates/server/src/bin/soda/launch.rs` の `view::run_workspace_tab`。
- [調査 F12–F15](research.md)。 `crates/server/src/bin/soda.rs::main` は引数による早期dispatchを持つ。 `crates/tui/src/clipboard.rs::capture` は子プロセスのkillとwaitの実例。 `crates/pty/src/linux/owned.rs` はLinuxの `/proc/self/fd` を使う。開始済みの通常ファイルI/Oは非同期taskを止めても中断できず、Linuxの `O_NONBLOCK` も通常ファイルのreadを非同期化しない。 `crates/persist/src/operation.rs` も開始済みsyscallのsettlementを別に扱う。

## インターフェース / データ構造

- 転送の所有証拠は、現在の `MachineRealm`（localはなし）、SSHの物理route ID、タブWSのepoch／接続UUID、workspace/tab/pane/run、選択世代。開始時と貼付時は対応する `FrameWitness` のscope・target・frame sequence・描画後ACKを検査する。frameの更新や通常バッファ／代替バッファ切替は同じrunのまま進められる。所有証拠には開始時の入力modeやbufferを固定せず、貼付時に最新の描画証拠から得る。
- 確定済み一覧は順序付き最大8件。各行は手元パス、basename由来の正規化済み保存名、検査したサイズとFDのスロット。転送には別の一回限りのID、絶対期限、確定済み先頭の保存パス列、現在の一件の保存可否、独立した貼付状態を保持する。ファイルごとのSSH `transfer_id` は新規UUID。
- 進捗は `確認 n件`、`送信中 i/n`（保存確認 n件）、`入力応答待ち`、結果の順。結果は保存確認件数と確定失敗／未送信／保存結果不明の件数、貼付済み／未貼付／入力結果不明、停止理由を保持する。各保存確認済み行へ貼付済み／未貼付／入力結果不明の状態を持たせ、入力送出対象の先頭列を固定して記録する。入力応答を失った場合もその送出対象列だけを入力結果不明とし、予算外の残りは未貼付を維持する。パスや相手の生のエラー本文を診断ログに書かない。

## 振る舞いの詳細

### キーと画面

| 画面 | キーと作用 |
| --- | --- |
| 通常端末 | `prefix+f` で開く。実行中の宛先を確認できない場合は理由を見出しへ表示する。 |
| 選択 | UTF-8の絶対パスを一件ずつ入力またはbracketed paste。Backspaceで末尾一文字を消し、Enterでその一件を追加する。↑↓で一覧行を選び、Ctrl+Dでその行を削除する。空白を含め入力はそのまま扱う。Tabで検査を開始する。未追加の入力がある場合はEnterでの追加を促す。Escで一覧を破棄して戻る。 |
| 検査・確認 | 検査中は進捗とEsc取消。成功後は機器・タブ・pane・runのラベルまたは短いID、順序付き一覧、件数と合計サイズを表示する。確認画面を描画した後の新しいreadに修飾なし `y` が単独で現れたときに送信を確定する。Backspaceは一覧へ戻る。Escは一覧を破棄する。 |
| 送信 | 端末へ戻し、見出しに進捗と `prefix+f: Cancel` を出す。通常キーと通常の貼付は既存列に保留し、素のEscやCtrl+Cも通常入力として扱う。 `prefix+f` だけが送信取消。機器／タブ／pane変更や既存のモーダルを開く操作は転送を終了させてから既存動作へ移る。 |
| 結果 | 終了時は見出しに件数・理由を表示し、そのまま通常入力を続けられる。同じ所有者の結果がある場合は `prefix+f` で開いた選択画面のCtrl+Rから結果詳細を読める。↑↓で結果行を移動し、Escで選択画面へ戻る。結果表示のために古いjobが自動で画面を開くことはない。 |

一覧の可視行が足りなければ選択行を追ってスクロールする。選択・確認・結果は最低32列×8行を使い、下回る場合は寸法不足とEscを表示し、送信確定を受けない。表示は端末セル幅で収め、省略されたパスも確認画面で一覧選択と左右スクロールにより全体を読める。無効なUTF-8、制御文字、表示方向を変える制御文字、空のbasename、相対パス、4096 bytes超の指定を拒否する。貼付は一件の文字列として扱い、改行で分割や確定を行わない。入力行と一覧のテキストをシェル解釈せず、同じファイルを再度送る場合も明示確定を要する。

選択・確認・結果の間は背後をpauseし、端末へ送る入力を受けない。通常表示に戻る過程は `resume_paused_tab` の再購読・描画・ACKを通る。開くまでに受け付けた通常入力は元runで送信・ACKしてからpauseする。ファイル画面を開く物理readで開くキーより先の通常キー・貼付も、同じ有効な入力所有で受理できるものは順に列へ入れる。開くキー以降の同read、画面を変えたキー以降の同read、描画を完了するまでにTTYに届いていたバイトは入力対象外。既存の `pending_input` と方針を再利用し、開始済みbracketed paste・未完のUTF-8／エスケープ列・prefixを新しい画面で有効にしない。マウスとホイールはファイル画面内で消費する。送信中の通常マウスも保持せず、送信終了後に最新の描画証拠を得たイベントから既存の振る舞いへ戻す。

送信開始時は元の選択世代・接続と同じrunを再購読し、見出しを含め描画・ACKした後、通常入力を開放する前に8192 bytes分の転送jobを既存入力列に確保する。確認時刻から20秒の期限は再描画中も進む。予約以降に認めた通常キー／貼付はjobの後ろへ載せ、`Interactive` の既存64 KiB／32件、満杯通知、ACK一件待ちを使う。貼付なしで予約を解除した場合も、後ろの通常入力は同じ所有証拠のときだけ進める。

### 手元ファイルの検査と読み出し

TUIは検査時に同じ `soda` を内部用の引数一つで起動する。親子のstdioは専用pipe、stderrはTTYと分ける。子は端末を開かず、サーバーやactorの資格情報・状態ディレクトリー・宛先を受け取らない。小さな長さ付きのメタデータと一回256 KiB以下のデータを使い、親からの要求ごとに検査・再検査・次のブロックを一回返す。子のパイプ両端とハンドルはTUIの一つの所有者が管理する。

検査では各パスを `O_PATH|O_CLOEXEC` で開き、`fstat` で通常ファイルと確認する。保持した同じinodeを `/proc/self/fd/<fd>` から `O_RDONLY|O_NONBLOCK|O_CLOEXEC` で開き直し、型・device・inode一致を検査して読取FDを固定する。通常ファイルを指す読取可能なsymlinkも同じ判断を通る。読取不可、procfs利用不可、壊れた参照、通常ファイル以外は一覧検査のエラーにする。サイズはchecked sumで256 MiB以下、空は一件として扱う。検査中の操作も20秒で打ち切り、ファイルの内容は検査画面ではバッファしない。確定後は初回の送信より前に全FDの型、device、inode、長さ、mtime、ctimeを再検査する。同じFDから宣言長まで順次読み、短いreadは要求長まで補い、早いEOF、追加byte、読取エラー、metadata不一致を異常として扱う。最後のブロックはEOFと再度のmetadata確認後に渡す。空はEOF・metadata確認後に開始する。検査後のpathnameの差し替えは別inodeを送り込めない。FD比較は変化検出のために使い、filesystemのスナップショットは要求しない。

子には一回分の読取バッファのみ、親には一回分の組み立てバッファのみを置く。親は通信側に空きがあるときだけ次のブロックを要求する。SSHの保留枠は送信済みIDと期待オフセットを持ち、送信済みbytesは保持しない。ファイル全体、束全体の読取、tmpへの複製を介さない。取消、失効、終了でsource pipeと待機中の通信を閉じ、子へkillを要求して実際のwait結果まで子の枠を保持する。枠は一つで、前回の子がsettleしていなければ再検査を始めず理由を出す。枠はViewer交代を越えて通常TUI一回の起動が所有する。待機中も描画、切断、TTY復元は進め、終了時は子の停止を開始してTTYを復元してからwaitする。20秒は利用者が結果を待つ期限で、カーネルで中断不能のI/Oを期限内に回収できるという保証には使わない。

### 宛先への転送と保存結果

- ローカルは `Endpoint::connect_http` で一件ずつ `POST /api/v1/panes/{pane}/dropped-file`。既存session、`soda-connection-id`、`soda-run-id`、`soda-file-name`（basenameのbase64url no-pad）、`soda-file-length` と固定 `Content-Length` を送る。Hyperのdriverとexchangeは画像client同様に一つの所有者へ置く。pull型bodyで有限ブロックを供給し、source異常時は不足長を正常なEOFとして扱わずbodyを失敗させる。既存HTTPの応答コードと厳格なJSONを使い、driver、本文、ソケットは取消・期限・タブ側の物理接続失効で閉じる。
- SSHは `RemoteCapabilities` に `DROPPED_FILE_UPLOAD_CAPABILITY` のboolを追加し、画面を開く時と送信の入口で現在bindingを確認する。配信能力がなければ理由を表示する。 `TabConnection` の現行物理WSで `dropped_file_begin`、`dropped_file_chunk`、`dropped_file_commit` を順に使う。beginはworkspace/pane/run、basename、size、転送UUIDと残り期限から求めた `hold_ms` を送り、UUID一致を確認する。chunkは標準base64、最大256 KiB・in-flight最大4、最大112 chunks/秒（間隔を開け、遅れを一斉送信で取り戻さない）。chunkの送信順はオフセット順で、replyは対応reqの `next_offset` を厳格に確認する。すべてのchunk ACKとsource完了後にcommitする。空はchunkを省略する。各書き込みの待ちは既存の有界WS書き込み時間と残り期限の短い方とする。
- SSHの返信は同じsocketの `request_id` から確保し、入出力・購読・質問・グラフ・通知の相関状態から独立したファイル用の枠に、書き込みを始める前に登録する。枠は一件のbegin／最大4chunk／一件のcommitと、片付けのcancel一件で最大5。通常制御に使う待機枠や送出レートには載せない。 `receive` は所有済みのIDだけを識別して、アクティブなjobの応答に変換する。取消・失効したIDは同じ枠内で退役済みとし、後着した応答を受領して破棄する。残りのIDは物理WSの終了で解放し、タイマーだけで忘れて再利用しない。新しい束は退役分が尽きてから開始できる。待つことができない場合は未回収の理由を表示し、通常端末の入力・frameは継続する。別laneのIDや真に未所有のreplyには既存の検査を適用する。転送の続行に使えない書き込み異常では現行socketを失効させ、同じsocket上での再送はしない。
- 毎回の保存成功は上限32 KiBの厳格な単一 `path` 応答で確認する。絶対UTF-8、4096 bytes以下、表示を乱す制御コードなし、 `dropped-files/soda-drop-<canonical UUID>/<normalized basename>` の正しい階層で、basenameはリクエストに対応する `FileName`。空・ドットの余計な構成要素も拒む。ファイル名正規化とUUIDディレクトリーはサーバー側の現行規則を使うため、同名別ファイルを選んでも保存パスで区別できる。各件を確認後、順序付きの成功列へ一度追加する。

### パス貼付・停止・復帰

- 全件の保存成功、または途中の失敗で後続を止めた時は、保存確認済みの先頭分だけが一回のpasteの候補になる。失効、明示取消、期限到達は候補を破棄し、確認済み分も貼らない。失敗したファイルが不明ならそのパスを補完しない。相手からの結果を得ても、次の転送や再送を自動で始めない。
- pasteの直前に新しい選択や取消、準備済みのsocketイベントを優先処理し、未完のローカルprefixがあれば解決を待つ。現在の所有証拠、最新の描画とACK、未処理frameがないこと、期限内であることを確認する。各パスを単引用符で囲い、内部の単引用符は `'\''` とし、半角空白で連結して末尾に空白を一つ付ける。 `Action::Paste::encode` に最新入力modeを渡し、bracketed pasteが有効なら既存の包みを付ける。8192 bytesはこの包みを含む。超える前の完全なパスの最長先頭列だけを候補にし、一つのパス内部は切らず、分割送信しない。残りは保存確認済み・未貼付と理由を表示する。一件目も収まらなければパスを一切貼らず、保存済み未貼付と入力長上限を表示する。Enter・改行は追加しない。
- 貼付は予約済みjobのまま `TabConnection::input` と既存の入力reply検証を一度通す。送出開始より前に取消／期限のどちらかが成立すれば未貼付確定。socketに送った可能性が生じた後はACKを確認するか、入力結果不明として確定する。既知のサーバー拒否は未貼付。期限の残りと既存入力ACK期限の短い方で決着を待つ。送出後の `prefix+f` は操作完了待ちと知らせ、取消で既に成立した入力を未貼付へ戻さない。入力応答の喪失時は現行の入力不明／接続失効処理へ渡し、古い保留を新接続へ引き継がない。
- 保存応答の喪失・不正形状・明示的な `outcome_unknown` は保存結果不明。HTTPは送信開始後の応答喪失、SSHはcommit送出の可能性以降の応答喪失をこの状態とする。保存可能になった後の認証・run失効replyも保存されている可能性を残す。既知の検査エラー、送出前の停止、SSHでcommit前の取消は当該ファイルを未保存として扱う。後続は未送信。取消通知やSSH cancel応答は保管の巻戻し・settlement完了を示すものとして使わない。転送結果を先に確定し、生きた元WSでだけ既存の書込時間枠内に一度cancelを試みる。cancelの応答を通常入力再開の条件にせず、相関は物理WS側で退役させる。
- 機器、タブ、pane、run、物理接続、認証の境界を越える前にjobを失効させ、保留入力とパス貼付を破棄する。失効理由と確定済み件数、結果不明を既存の切断表示または終了報告で確認できるようにする。次のrunの表示や入力所有を古い結果で変更しない。同じ接続・runで取消／期限／局所失敗から戻る場合は改めて描画・ACKを確認して、保留入力を順に再開する。入力列の予約はTUI内の所有であり、他クライアントの入力を止めるサーバー側の予約は追加しない。

## ドメイン固有の考慮

通常TUIの起点は既存の `soda` と `soda --state-dir ABS`。元repo、固定TS、実運用環境への操作は行わず、試験は隔離されたstate・HOME・port・namespaceと実PTY・実OpenSSHを使う。既存のrelease targetを再利用し、通常配布pairの絶対パスと検証済みpairを記録する。オーバーレイ復帰、保留入力の失効、子プロセスsettlement、WSのreply相関を所有境界として次のarchitectureで責務分割する。

## エラー処理 / 異常系

| 境界 | 利用者が確認する状態 |
| --- | --- |
| 無効パス、読取不可、通常ファイルでない、上限超過 | 一覧に理由を出し、確定前なら編集できる。送信確定後の再検査で失敗した場合は未送信で終了する。 |
| 非対応SSH、転送枠が使用中、寸法不足 | その場で理由を表示する。ローカルへ迂回せず、確定／送信を開始しない。 |
| 途中の読取・保存失敗 | 保存確認済み先頭、今回の失敗または保存不明、後続未送信を記録する。 |
| 取消、20秒、選択・接続の失効 | 送信に進まなかった分、保存確認済み未貼付、保存結果不明、送出済み入力の結果を区別する。 |
| pasteが長すぎる、入力拒否、入力応答喪失 | 長さ超過では入力予算内の完全な先頭列だけを一回貼り、残りは保存済み未貼付。既知の拒否は保存済み未貼付。送出の可能性がある状態の応答喪失は入力結果不明。 |

## 受け入れ基準との対応

- AC1: 引数なしsodaとsoda --state-dir ABSをそれぞれ実TTYで起動し、ローカルと登録OpenSSH先を選ぶ。利用者PC上の隔離ファイルを入力し、空・日本語・空白・引用符・同名を含む一件と複数件について、fixtureのバイト列／順序と選択先の実保存を照合する。fixtureの広告から転送能力を外したSSH先では理由を表示し、手元側の保存件数が増えないことを観測する。
- AC2: 同runのPTY fixtureの描画／入力modeとPID、外側TTYに送った前後の通常キー、fixture上の保存パスから、引用済み一回・Enterなし・前入力→パス→後入力を照合する。一件の途中失敗をfixtureで起こし、既知の先頭と保存結果不明を区別し後続を送らないことを観測する。引用/包みを含む8192bytes境界では完全な先頭列を一回貼り、残りまたは一件目も収まらない場合の未貼付理由を確認する。
- AC3: 選択一覧に入れるサイズ境界の疎ファイル、9件、上限超えの合計、不可読inode、ディレクトリー／FIFO等を隔離fixtureで用意する。実local/SSHで上限ちょうどの保存を観測し、上限外や不正対象は最初の送出前に止まることを確かめる。制御した読出し停滞とsource/送信の上限計測で、有界バッファとTTY応答を確認する。
- AC4: 実TTYから取消／終了キー、fixtureから遅延する読込・保存・入力replyを供給する。期限／取消とpasteの先後を別々に観測し、同runの保留入力だけが先着順に戻ること、子の終了とTTY設定復元を確かめる。
- AC5: 端末の選択キー、fixtureのpane/run交代、物理socket切断／資格失効、保存と入力のreplyの遅延・喪失、別接続からの普通の端末入力を供給する。旧job／保留が新対象へ届かず、二種類の不明を確認でき、別接続の入力が続くことを観測する。退役replyが通常frame・入力・管理replyを壊さないことも確かめる。
- AC6: 通常配布pair、実TTYと隔離OpenSSH、既存の画像clipboard・質問／グラフ・Web転送のfixtureを入力とし、関連経路を回帰確認する。旧通常pairで実操作の目標assertが落ちることを確認し、保存済みの修正pairで同じ操作が通ること、コミット済み別worktreeの正式スモークと独立最終レビューを記録する。
- AC-I1: 実TTYに既定prefix+fとEsc、寸法変更を送り、宛先・一覧・キー案内、狭い場合の理由、Esc後の最新同run表示を観測する。
- AC-I2: 実TTYのEnter・↑↓・Ctrl+D・Tab・y・Escと手元の複数パスを使い、一覧編集、合計表示、確認後のみ送出、選択取消と送信途中の取消の見分けを確認する。
- AC-I3: 実TTYのキーボードイベントとUTF-8／bracketed pasteのパスから全操作を完了し、同じファイルを再送するには新しい確定を要することを確認する。
- AC-I4: 選択／確認／結果のキーと、送信中の通常キー・取消chord、fixtureの描画／ACKと遅延結果を使う。ファイル画面が入力を専有し、端末に戻ってから適切な所有者だけが保留入力を受けることを観測する。
- AC-I5: 外側TTYへ一read内の開閉／確定キーの末尾、分割貼付／エスケープ列、マウス／ホイール、描画中の遅延バイトを注入する。入力ログと画面で、古い所有のバイトが背後のPTYや新しい対象へ届かないことを確認する。
