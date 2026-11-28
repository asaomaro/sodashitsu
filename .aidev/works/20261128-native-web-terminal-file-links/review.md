# レビュー記録

## 上流独立点検ログ

- [should][conv:-] requirements第1回: URIのみのローカルディレクトリが調査対象にあるがAC4の成功条件は通常ファイルに限られ、対象と合否が一致しない。対応: 原典のlocalPathsをrootが直接確認済みのため、同一マシンで実在するfile/dirのURI全件対応をAC4に含め、内容も渡された通常ファイルは件数・順序・種類・サイズも照合する。フォルダ内容の転送は含めない。

- [should][conv:-] requirements第2回: AC4のURIのみdir成功/内容付きだけcopyという分岐にスコープの旧重複記述が追随せず、一律copyと読める。対応: スコープの重複条件をAC4参照へ置き換え、条件の正典を一元化した。第1回のAC4成功条件欠落は解消確認済み。2巡上限に従い、残る文書の独立再確認はdesignと最終reviewで行う。


## design 独立点検 第1回

- [must][conv:-] open受付点のpurpose=open照合がGETと非対称。対応: prepare記録/POST openの双方で用途を検証し、Bはdownloadのみを受け入れると明記。
- [must][conv:-] openerのspawn/2秒/終了と、downloadのBody EOF/最終flushに対するstate/codeが未定義。対応: event→状態表を追加し、B→AとA→browserのsent、保存完了の非保証、flush前中断/観測喪失を区別。
- [should][conv:-] prepare記録にlocalityがなく、手動localと実TCP remote/unknownの優先が不明。対応: 設定を記録し手動local優先、autoのみTCP判定、SSH固定remoteを明記。
- [should][conv:-] 全体64/WS8と終端60秒保持、準備枠回収の計数が不明。対応: live64/WS8と軽量終端64/WS8を分け、最大60秒/古い終端だけ早期evict、410 prepared期限と504IO期限を区別。
- [should][conv:-] GUIの取消とEscape/送信済みGET/可視リンク切替の関係が不明。対応: 取消操作を定義、元bindでcancel、anchorを試したIDは再利用/自動リンク切替しない。Aもactive4輸送stopを所有しB取消に先立ちguardを止める。
- [should][conv:-] 同basename/sizeの複数FileではURIとの入替対応を判別できない。対応: 重複組があれば全件copyへ進み、フル内容hashなどの証明基盤は追加しない。URIのみの順序は保持。
- [nit][conv:-] 参照F4/F5が既存事実表にない。対応: 固定TSのFileOpener/FileTransfer/FileAccessと該当事実を表へ追加。


## design 独立点検 第2回

- [must][conv:-] Aがcancel要求のtarget一致を検証する前に輸送を止める。対応: Bで照合したtargetをAのactive輸送へ結び、同一owner/targetを確認した場合だけ停止する。
- [should][conv:-] 受付2秒でspawn済み・spawn後2秒未満の生存子を観測した場合の応答状態が欠落。対応: 非終端はacceptedで観測を続ける。
- [should][conv:-] 受付後のchanged/既知IO失敗/進捗期限のstate/codeとopen_failedのコード列挙が欠落。対応: 結果既知の失敗と観測不明を状態表で区別する。
- [should][conv:-] B sent後のA側interruptedをstatus/cancelから画面へ返す契約がない。対応: Aが所有する輸送結果をB台帳と区別した有界観測として返す。
- [nit][conv:-] expired記録の早期破棄と410応答の関係が未定義。対応: 保持中410、破棄後404とする。


## architecture 独立点検 第1回

- [must][conv:-] 共通poll_shutdown最終flushとBのMuxStream::poll_flushでsent確定点が二つに読める。対応: Bもproduced_allと共通wrapperの最終flushを満たす同じ点に一意化する。
- [should][conv:-] RelayObservationの「対象の送出結果」がB側観測を保存すると読める。対応: A自身の輸送結果と明記する。
- [should][conv:-] 取消の図がB送出後だけを描き、ヘッダー確認中と本文中断の分岐が欠ける。対応: ヘッダー待ちと本文転送中を含む図へ最小修正する。


## tasks 独立点検 第1回

- [should][conv:-] T5の検証後commitと固定commitを使うスモークの順序が循環する。対応: T5の結合検証/cross→local commit→test工程の固定commit別worktree smoke→結果追記の順を明記した。


## タスク点検ログ

### T1 第1回

- [should][conv:-] file:relativeをURL parserが絶対パスに補正し、別の実体を候補として認める。対応: parser前にraw schemeと絶対slashを確認する。実sourceをincludeする小型harnessで同じ回帰試験が修正前に失敗し、修正後に成功することを確認。

### T1 rootの一次ソース照合

- [should][conv:-] URL parserがraw TAB/LF/CRを除去するため、decode後のcontrol検査だけでは別名に補正される。対応: parser前にもC0/C1を拒否。url2.5.8 parser.rs::Input/parse_file（Inputのtrim/iterator、parse_fileのbaseなし分岐）をrootが直接確認。独立点検件数1件には混ぜず、rootが見つけた隣接の不備として記録。

### T1 第2回

CHECK: ok / FINDINGS: 0。URI前処理と回帰試験、期限注入・410から終端枠破棄後404の追加差分をTerra mediumの別contextで点検した。全体crossとfresh finalはT5後に行う。

### T2 第1回

- [should][conv:-] PATHの32KiB/128要素で探索を打ち切っても確定不在を返し、未探索にopenerが存在し得る場合もinfo false/open_unavailableへ落ちる。対応: 上限到達で未完了はunknown/general unavailable、完了した不在のみconfirmed noneにする。実製品の探索helperを直接includeする試験で負対照と復元を取る。

### T2 rootの一次ソース照合とfixture検証

- [should][conv:-] 受付前の実体検査の確定失敗をHTTPで返しても記録がpreparedのまま。対応: 同じowner gateでfailed/codeへ移し、busy/一般unavailableは未受付のまま、cancel/失効は上書きしない。
- [should][conv:-] openがexpired receipt保持中でもactiveにないため404とする。対応: 同一ownerのexpired保持中410、evict後404へ揃える。
- [should][conv:-] 4実子fixtureがlookup2枠の拒否とreaper4枠を混同しtimeout、panic時の子解除も必要。対応: 各PID marker後に次を開始し、releaseのRAIIで失敗経路も片付ける。失敗したfixtureの子は専用release markerで終了させた。

### T2 第2回

CHECK: ok / FINDINGS: 0。探索helperの上限/完了の区別、receiptのexpired/failed、試験同期・回収の修正差分を別Terra contextで点検。修正後の統合server試験を通してからT2を閉じる。

### T3 第1回

- [should][conv:-] Aの公開GETがSec-Fetch-Siteを検査せず、cross-site/same-siteでも有効CookieとURLで対象IDを消費し得る。対応: design通り存在時は唯一same-origin、重複/不正値も拒否、欠落時は通常cookieと一回IDで受け付ける。拒否後の未消費を実A/B muxで確認する。

### T3 rootの整合確認

- [should][conv:-] direct GETはnoneも許しており、designの存在時same-originだけという規則と不一致。対応: Aと同時にnoneを除外。通常の同origin anchorを導線とし、URLの直接入力はこの機能の導線に含めない。正式R1件数とは別のroot確認として記録。
- [must][conv:-] 実muxではGuardedIoの所有gate内でOwnedIo write/flushが同じ認証mutex/watchを取得し停止した。対応: guard登録済み専用downloadの内側の重複検査だけを除き、通常/未登録/読み取りの検査を維持。rootが実ソースを確認し、中間binaryで停止したB試験が成功した。D19とtest-resultに証拠を記録。

### T3 第2回

CHECK: ok / FINDINGS: 0。A/directのFetch Metadata修正、Bの認証gate再入修正と維持する認可、取消・期限・実収束の追加差分をTerra mediumの独立contextで点検した。最終release正例と配布版の受入は別途行う。タスクの2巡上限に達したため、全体の不変条件はT5後のcrossとfresh finalへ引き継ぐ。

### T4 第1回

CHECK: ok / FINDINGS: 0。Native候補、Client/FIFO、Vueの未コミット差分を別Terra medium contextで点検した。拡張子なしREADMEについてはD21の明示決定と整合するため指摘は撤回された。

### T4 rootの原典・公開契約照合

- [should][conv:-] 探索側の世代チェックだけでは、旧provideLinksのthen/catchが同じpaintの新行へcallbackを返し得る。例: 未cacheのAが遅延し、cache済みBへ移動した後、AのabortでBを空にする。固定TSのcreateFileLinkProviderはprovider入口のseqでcallbackそのものを抑止する。対応: 実製品のprovider callbackに世代を結び、遅延Promiseの競合を同じアダプターで検証する。
- [should][conv:-] SSHの非対応capはAPIでunsupported/noRPCとなるが、画面は一般の確認失敗に畳んでいる。対応: 短い対応不可表示へ区別する。
- strict契約の補強: API担当の自己点検候補を踏まえ、成功パス合計12KiB、直接status/cancelのtransport:null、openの用途別stateを既存validator内で検査する。専用の互換・救済基盤は加えない。上のroot照合と独立R1の件数は混ぜない。

### T4 第2回

CHECK: ok / FINDINGS: 0。providerの旧callback抑止とpaint/close失効、SSH未対応表示、strict API境界と混合URIの全画面drop防止をTerra mediumの別contextで再点検した。T4の2巡は終了。実画面のクリック・フォーカス・保存の受入とタスク横断の不変条件はT5/cross/fresh finalへ進める。

### T5 rootの検証中の指摘

- [should][conv:-] 全件元パス照合済みでも引用後8192バイトの上限失敗を解決失敗としてcatchし、内容コピーへ進む。AC4に反する。対応: D24の最小修正。同じ実Clientの負対照でコピー3件、修正後0件・input_limitを確認。
- [should][conv:-] 全体unitで非Focusのwaiting_notice_idがHTTPの通知照会へ進み、HubのInvalidInputに到達しない。nilも同じ前段で拒否する。通知試験の現行occurred_at期待欠落と併せD23で是正。全体での別2件の失敗は単独再実行で成功し、原因を負荷と断定しない。

### T5 第1回

CHECK: ok / FINDINGS: 0。D23/D24の最小製品是正、対になる回帰、隔離TLS/OpenSSH fixtureの所有・停止と復元を別Terra medium contextで点検した。最終配布候補の実ブラウザー再確認、crossとfresh finalは別途行う。

### cross 第1回

CHECK: ok / FINDINGS: 0。全5タスクを跨ぐ対象/run/WS/物理bind、lookupと保持FD、open受付、direct/A/B最終flushと取消、Vueの操作世代、同じ入力FIFO・元パスとコピー、配布物と実観測のつながりを独立contextで点検した。タスク内の既修正を再掲せず、外部一次照合はrootの記録を前提とした。最終の差分全体レビューは固定commit smoke後に別contextで行う。

## 最終独立レビュー 第1回

must 0 / should 2 / nit 0。実装・taskcheckを行っていないfresh Terra medium contextで差分全体を点検した。

- [should][conv:-] `web/src/terminal-file-links.ts:92` の英字/非ASCII必須条件により、実在する `/123`・`./123` が候補から外れる。AC1とD21の区切り付きパスに不一致。rootが固定TSからのヒューリスティックと現要件の差を確認し、区切り付き数値名を扱い、平文バージョン番号の除外は維持する修正へ戻す。
- [should][conv:-] `crates/server/src/runtime/terminal_files/lookup.rs:133` は通常fileだけ可読権を検査し、mode000のdirectoryを候補・open/URI-only元パスとして受理する。rootもcanonicalize/statだけでは到達できる親下の最終directoryの権限を証明しないことを確認。directoryには実OSユーザーのread/searchを検査する。

修正前の負対照、生出力と復元、修正後の配布候補を検証し、第2回はこの2点と修正差分のmust/shouldに絞る。既に成功したC2の記録は歴史として保持し、C3の合格に読み替えない。

### cross 第2回

CHECK: ok / FINDINGS: 0。D26の修正後、共通lookupからresolve・prepare・open再検査・URIのみの元パスへ渡る権限条件と、nativeセル候補からVue選択へ渡る数値パスを独立Terra medium contextで確認した。実装担当とは別context。外部一次資料の照合は委譲せず、既指摘の再掲・範囲拡張を行っていない。最終レビュー第2回とC3配布検証は別途行う。

## 最終独立レビュー 第2回

must 0 / should 0 / nit 0。第1回と同じ独立Terra mediumレビュアーが、前回二点の解消と16f94f15以降の修正差分のmust/shouldを確認した。区切り付き数値パスの候補化、実効ユーザーのdirectory read/search検査、負対照・復元、実ブラウザーの通知観測先の是正を確認。今回の差分に新たな指摘なし。C3配布受入と固定a0548e45別worktreeのsmokeも成功。未解決のmust/shouldなし。work通算はmust0/should2/nit0として承認する。
