# 計画: native Sodashitsu

## 方針と分割
全製品の親計画。各taskは独立aidev workへ分割し、対象とproducer→consumerをそこで具体化する。親のcoding/test/reviewは全機能の統合受入で行い、libraryやcleanupだけで完了にしない。root直列実装/一次照合、重要taskcheckとfresh finalのみ独立context。各task local commit後に作業ブランチをpush。workの検証・独立最終review・strict検査後、PRなしでmainへ自律mergeしてpushする（2026-11-29の利用者指示）。

## 作業順序と依存
T1→T2→T3で互換専用codeを除去。T4で起動できるserver、T5/T6で実PTY/Vue基盤(N3a)へ進む。T7/T8で拡張/サービス、T9/T10でCLI/TUI/desktop/mediaを機能単位に分割し、そのproducerを受けてT13で残Vue機能と全体UI(N3b)を仕上げる。T11/T12はT13を含む全成果物のOS/性能/配布/統合受入。大きい領域はleafの要件時点で数十file以内へ切る。

## リスク / 点検
旧runtime reader/JSON quirksを名前だけ変えて残さない。通常のUTF8/VT/JSON機能、missing state初期化、current configの既定値、セキュリティ/取消所有を誤って削らない。旧CLI/fixtureもconsumerとして直接更新し、一時互換shimを作らない。危険taskは各leafのtasksでtaskcheck対象を明記、doc/testだけはcrossへ。最後の独立review/修正再reviewは全leaf必須。旧gold一致ではなくnative正負試験と実結合/E2Eで受入。

## タスク
- [x] T1: native domain/authへ一本化し旧保存/認証互換を削除する（N0a）
      対象: crates/domain、crates/server/auth、旧auth/session oracle/入口/docs、workspace dependencies
      依存: なし
      AC: AC1, AC2, AC8, AC16, AC17
      点検: native schema/UUID/secret/epoch/失効所有、旧format拒否。担当leafでtaskcheck/fresh final
      進捗: 認証本体のnative化は62d4868。20261115-native-state-authは24試験/production外部smoke/fresh final通過、domainは34cd7f9でnative coreへ置換し20261115-native-session-domainの10試験/auth+domain外部smoke/fresh final通過。T1完了、実IOとサービス固有状態は後続feature work
- [x] T2: native JSON/protocol/拡張設定へ一本化する（N0b）
      対象: crates/protocol、extension-host config/approval/state/request/reply/launch/controller、診断CLI/fixtures
      依存: T1
      AC: AC2, AC4, AC6, AC7, AC8, AC9, AC16, AC17
      点検: UTF16/ECMA/locale/Legacy adapter除去、current envelope/entry/承認・scope/limitsを重要点検
      進捗: native-terminal-framesでbinary frameをc6ca71cへ置換、12試験/外部auth+domain+frames smoke/fresh final通過。native-extension-streamsで行/ログを0d9a86cのnative UTF8/byteへ置換、35試験/外部5入口smoke/fresh final通過。native-json-valuesで標準Valueの有界coreをb56a08aに追加、8試験/外部6入口smoke/fresh final通過。request/reply/controllerは67ab0cdで標準Valueへ切替、native9/RPC-controller68試験とRust/Node隔離peer4種成功。RPC外部7入口smoke/fresh final通過、旧ECMA正規化module/feature/ryu-jsと専用oracleを5764003で撤去、native25試験/全consumer compile/外部7入口smoke/fresh final通過。stateも78681d1でString/current schemaへ切替、52試験/隔離peer/外部8入口smoke/fresh final通過。native registration coreをbfe2640に追加し10試験/compile-fail2件/静的検査/外部9入口smoke/fresh final通過。native trust coreを81eb849で追加し11試験/doc3/静的検査/外部10入口smoke/fresh final通過。3a00961でStore/controller/default Registered launchをnative登録/承認へ直接接続、107試験・Deny実子停止・strict非上書き負対照・production3入口成功。旧export/feature/implicit commandは解除、leaf外部13入口/fresh final通過。1ef065fで未使用旧source6fileと拡張専用fixture6file/generatorを削除、flow/envをnative試験へ置換。native56試験/compiler/clippy/fmt/taskcheck成功、外部13smoke/fresh final通過。N0b完了。端末/旧tools整理は親T3
- [x] T3: native terminalへ整理し旧互換検証基盤を全解除する（N0c）
      対象: crates/terminal、owned alacritty/vte、tools/compatと全consumer、smoke/docs
      依存: T2
      AC: AC2, AC5, AC14, AC16, AC17
      点検: compact Cell保持、xterm profile/quirk除去、native byte/応答/状態、残存compat処理inventoryを独立点検
      進捗: 320a510でWidthProfile/Config.width/table/kernel hookを削除、通常unicode-widthへ。Rust8/Python13試験/全consumer static/release端末・3scenario native probe成功。Cell16byteと応答OwnerReplica維持。幅leaf外部14smoke/fresh final通過。d8fbec4でstate/query/parser/metadataの旧経路・aliasを削除しnative型へ直接接続。current34試験/Cell所有9/全consumer compile/clippyとpixel積/画面消去の負対照・復元、T1再点検成功。native engine leafも35試験/外部14入口+LNM修正端末再smoke/fresh final R2ゼロで完了。80151e9で性能toolの旧依存を解除。未使用旧tools/fixture/hashpatchは物理削除済み、cf2544aの全consumer監査/外部14smoke/fresh finalゼロを確認。N0c/親T3完了、起動server T4へ継続
- [x] T4: 新規起動できるnative serverを実装する（N1）
      対象: server binary、domain/persist/auth、HTTP/WS、ready/CLI/bootstrap/current config
      依存: T1, T2, T3
      AC: AC1, AC2, AC3, AC8, AC15, AC16, AC17
      点検: isolated state/portの実起動、token/session/Origin/TLS、current schema save/restore、read-only API
      進捗: 3a5c43fでprivate native state/auth actor/HTTP1/WS/lease/停止を接続、35server+10domain試験。60f6ff7でsoda起動/offline token reset/current CLIを追加、実processと境界試験・負対照・taskcheck成功。d5d96d6でrelease/committed外部15smoke/fresh finalゼロを確認、startup slice完了。最初はloopbackのみ、ea24fd7で有界TLS/Host-Origin/Secure、4e9e31dで起動設定/HTTPS CLIを実装。d1758d9でrelease plain/TLS・全consumer静的検査・server42/CLI12試験とcommitted外部15smoke成功、fresh finalゼロ。新規readonly server/CLIの親T4完了。実LAN/他OS/正式性能は親T11で検証する。PTY/Vueはその後に結線
- [x] T5: live PTY/terminalとdomain mutation/再接続を結線する（N2）
      対象: server、pty、terminal、イベント/保存/入力所有
      依存: T4
      AC: AC1, AC2, AC3, AC5, AC8, AC9, AC15, AC16
      点検: 実shell/Unicode/応答/resize/逆圧/close/cancel/FD/通常再起動を重要点検
      進捗: 664eca9で非journal継続端末/byte分割/kernel結合文字上限を追加。実PTY query/resize/逆圧/idle同期期限/停止/FDのrelease probe成功、current引継ぎ能力宣言は削除済み。d733436のterminal42/Cell所有9/unsupported4・全consumer静的検査・committed外部15smoke/fresh finalゼロでcore slice完了。48e5594でserver workspace/PTY操作・保存・同UUID通常restart・dynamic HTTP/WS stateへ接続、T1独立点検EOF修正再点検ゼロ。6422bf1でserver53試験・全consumer静的検査・HTTP/TLS実shell・committed外部15smoke/fresh finalゼロを確認しこのslice完了。bc067d3でcompact native描画、b23dad3でWS/ACK/connection-run fence、afe9fb2で再接続/通常restart/容量・別session境界を接続。terminal50/server64/kernel12、release WS/WSS、committed外部15smoke、cross/fresh finalゼロで親T5完了。画像等の親AC5全体とVue adapterは後続T6以降で未受入
- [x] T6: Vueのcurrent API基盤と端末・構造操作を成立させる（N3a）
      対象: Vue/assets、typed API client、native terminal/タブ・ペイン構造操作/比率・拡大/基盤モバイル
      依存: T5
      AC: AC1, AC3, AC5, AC8, AC11, AC16, AC17
      点検: 実browser E2E、IME/clipboard/入力所有・描画/構造操作・mobile、旧backend adapter不在。画像・フォーム・display・全設定等の完成はT13
      進捗: native-web-shellでab927f8のcurrent palette/limits/WS入力、cea5c1cのtyped model/client、0581754のembedded Vue/端末widgetを接続。2721b03のwide列契約修正後、terminal52/server70/frontend67/browser10の199unique、専用targetのcommitted外部16smoke/fresh final R2ゼロで基本web sliceを受入。各task local commit。native-workspace-operations/backendとnative-web-workspace-controls（5efd4e7）の外部17smoke/fresh final通過済み。native-web-multipaneでf20c43d/61d7542/24998fdの64購読/複数描画/比率/拡大を実装し3b82f90/b400c18の生存pane/受理済み結果も補強。実9/32/64pane等182unique・外部17smoke・fresh final R2ゼロで同時表示slice完了。画像・フォーム・display・全設定等はT13に未完了として残す。全Vue完成をここで受入済みにしない。
- [ ] T7: 拡張のservice routingとcurrent packageを実装する（N4）
      対象: host/live services、Node/native SDK例、current manifest/pack/install/enable/remove
      依存: T5, T6
      AC: AC1, AC6, AC7, AC8, AC9, AC16, AC17
      点検: 実Node/nativeプロセス、package path/permission/承認・scope/失効、単一schema
      進捗: native-extension-runtimeの4542f19/4f483ab/95bb45cで実サーバ起動/終了所有・read-only pane・認証付き一覧/log/reload/restartを接続。92server+27browser・committed外部18smoke・fresh final R1ゼロで当該slice完了。続くnative-extension-controls（bd373d1）で実画面grant/結果追跡とVueの有効/無効・承認/拒否/取り消しを接続。104server/108frontend/40browser・外部18smoke・fresh final R1ゼロで当該slice完了。native-extension-registration-editの0fb618b〜8beff22で保存producerと認証APIを結線。子の保存122/core-server198、親の68結合検証（既存Vue40含む）・全18smoke・fresh final指摘0件でbackend slice完了。native-extension-editorの1c15e41/a479d6d/2da0234で登録編集Vueも接続。120frontend/57browser・committed外部18smoke・fresh final R1指摘0件。native-extension-sdkの7f8c73d/75f348b/f0951a5/04d1f62とeec427cでRust SDK・実stdio・実observerを接続。126unique試験、外部全19smoke（修正後はSDKのみ再実行）、fresh final R2指摘0件でRust SDK slice完了。native-node-extension-sdkのf37102b/e6b3729/1f91272/e920eefでNode SDK・実stdio/型/observer・Rust SDK併存も接続。Node24/26と実server、153unique試験・外部20smoke・fresh final R1指摘0件で当該slice完了。current package/配布・業務service routingは未完了としてこのtaskに残す。native-extension-package-formatの567c894/b09b8de/034a531/d6a1e35でcurrent manifest/binary container・非実行pack/inspectも接続。206unique試験・committed外部21smoke・fresh final R1指摘0件で当該slice完了。native-extension-package-install/01-installの504bd5e/6ca6f41/b72ba78/e186548と9518262修正で、current管理参照・別台帳を作らない無効install/list/update・内容検証core・CLI/DTOを接続。175unique scoped（新browser1含む）・committed外部package smoke GO・fresh final修正再review R2指摘0件でproducer完了。02-runtime（501103f/1d954e6/8da9f1a）の管理CLIと実server verifierも完了。native-extension-package-install家族は実Rust/Node/current WS grantの親結合2件・served Vue58・独立targetのcommitted外部69ec893全21smoke GO・fresh final R1指摘0件で受入。証拠は同work/test-result.md。業務service routingとT7以降の残機能は未完了のまま継続する。
- [ ] T8: workspace/agent/連携サービスを機能別workで実装する（N5）
      対象: workspace tree/search/editor/Git、agent hooks/fork/subagents/usage/conversation/graph、ask/display/pluginCLI/work、schedules/machines/remote preview/desktop等
      依存: T5, T6, T7
      実装順: 作業先などT7の担当起動・デスクトップ連携に必要な共通サービスは先行する。T8の受け入れ判定はT7の完了後に行う。
      AC: AC1, AC2, AC3, AC4, AC8, AC9, AC11, AC15, AC16, AC17
      点検: 各機能の所有/権限/保存/イベントと必要な最小UI導線。全Vue完成はT13で判定。API総数や旧response文字列一致ではなく通常機能を検証
      進捗: 20261117-native-workspace-filesで共通localPJの一覧/名前・本文検索/閲覧/編集/一回保存と最小Vueを親受入（813unique/113logicalnegative、committed92d907d外部files/production起動、freshfinal0）。続く20261117-native-work-inspectionでactual session/PJ/opaque catalogue/有限IO/strict2HTTP/候補参照Vueを親受入（子既存回帰含む845unique/72policies81variants、committed189732d外部176unique+binary、全子/親cross/freshfinal0）。global readのPJ物理差替えとmissing engine/priority後出現も実API/served Vueで拒否・manual refreshを確認。T8全体と残work binding/メモ/会話転送、Git/agent/ask/schedules/machines/remoteは未完了のまま。
- [ ] T9: current CLI/TUIを完成する（N6）
      対象: soda/sodactl/TUI、current protocol、terminal描画/キー/質問/通知
      依存: T5, T7, T8
      AC: AC1, AC3, AC4, AC5, AC8, AC9, AC16, AC17
      点検: 非対話CLI/実PTY/TUI操作、ID解決/終了コード、source非依存の契約試験
- [ ] T10: native desktop/media/Pythonを実装する（N7）
      対象: native window/portrait/chat/notice/settings、必要時WebView、録音/画面取得/OS音声/合成Python
      依存: T6, T8
      AC: AC1, AC3, AC8, AC10, AC11, AC12, AC13, AC16, AC17
      点検: window/media別work、実機操作/focus/取消/終了/permission/WebView解放
- [ ] T13: 残Vue機能と全体UIを完成する（N3b）
      対象: 画像/ファイルclipboardと端末表示、質問フォーム/表示パネル/全設定、workspace/Git/agent会話・graph・usage/schedules/machines/remote/pluginのUI、モバイル、CLI/desktop/mediaとの画面連携
      依存: T6, T7, T8, T9, T10
      AC: AC1, AC3, AC5, AC6, AC7, AC8, AC9, AC11, AC12, AC15, AC16, AC17
      点検: 各サービス/CLI/OS providerの完了後に残UIを結線し、実browser/キーボード/IME/画像・ファイル/フォーム/設定/remote導線で受入。全UI完成をT6基盤やAPIだけで代替しない
      進捗: T6の未完了scopeをここに明示した。対応するleafで部分機能が済んだ場合も、未検証の残機能をこのtaskへ記録し、全体受入まで未完了を維持する
- [ ] T11: 各OSの配布・性能・通常更新を検証する（N8）
      対象: build/package、OS台帳、performance artifacts、current install/update/restore docs
      依存: T7, T8, T9, T10, T13
      AC: AC1, AC2, AC13, AC14, AC15, AC16, AC17
      点検: real OS/同条件bench/全trial/失敗記録、Node移行コード不在、未検証は未完了
- [ ] T12: 全機能統合受入・独立review・履歴維持pushで着地する
      対象: 親test/review/deliver、feature matrix/残課題/remote
      依存: T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T13
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC9, AC10, AC11, AC12, AC13, AC14, AC15, AC16, AC17
      点検: leaf証跡/未検証穴/producer-consumer全体整合、外部smoke/必要E2E、最後にlocal履歴をそのままpush

## 機能単位の進捗

2026-11-20 JST に棚卸し。行IDは機能と受け入れを追跡する単位。親タスクのチェックは、その領域の受け入れが揃った時点で更新する。個別aidev workが複数ある場合も、同じ利用機能と入口は一行で数える。別の入口・範囲を追う行は対象を明記する。行の件数は規模や残工数に比例しない。

受入済は、掲載した範囲で実装・必要な結合検証・独立レビューが完了した状態。部分受入は一部がその条件を満たした状態。実装中は現在の作業。未受入は下表の完了条件に対する証跡が揃っていない状態。OSや入口を限定した検証はその範囲で扱う。

| 親タスク | 受入済 | 部分受入 | 実装中 | 未受入 | 計 |
|---|---:|---:|---:|---:|---:|
| T1 | 2 | 0 | 0 | 0 | 2 |
| T2 | 3 | 0 | 0 | 0 | 3 |
| T3 | 2 | 0 | 0 | 0 | 2 |
| T4 | 2 | 0 | 0 | 0 | 2 |
| T5 | 2 | 0 | 0 | 0 | 2 |
| T6 | 2 | 0 | 0 | 0 | 2 |
| T7 | 16 | 1 | 0 | 0 | 17 |
| T8 | 16 | 3 | 0 | 1 | 20 |
| T9 | 0 | 4 | 0 | 0 | 4 |
| T10 | 0 | 4 | 0 | 0 | 4 |
| T13 | 0 | 4 | 0 | 0 | 4 |
| T11 | 0 | 3 | 0 | 0 | 3 |
| T12 | 0 | 1 | 0 | 1 | 2 |
| 合計 | 45 | 20 | 0 | 2 | 67 |

新しい受け入れや差し戻しを親計画に記録するときは、該当行の状態、根拠、残る検証と集計も更新する。実装や検証の手順と判定はリンク先のaidev workに置く。

現行の主指標は[利用経路ベースの受入進捗](../../../docs/migration/progress.md)。旧67分類の重み1を保ち、各分類内の固定した受入済み重みを集計する。初版は80.9%、完全受入率45/67（67.2%）を補助表示する。入力は[JSON台帳](../../../docs/migration/progress.json)、再計算は `python3 scripts/migration-progress.py --check`。工数比ではない。新定義の初回再算定を実作業の増分としない。台帳と報告・参照行を受入のたびに同期し、同基準版で比較する。

### T1

| ID | 機能 | 状態 | 根拠・残る作業 |
|---|---|---|---|
| T1.01 | 現行の状態保存とUUID・再読込み | 受入済 | [検証](../20261115-native-session-domain/test-result.md) |
| T1.02 | 認証とセッションの失効、旧状態・認証の廃止 | 受入済 | [検証](../20261115-native-state-auth/test-result.md) |

### T2

| ID | 機能 | 状態 | 根拠・残る作業 |
|---|---|---|---|
| T2.01 | 端末バイナリフレーム | 受入済 | [検証](../20261115-native-terminal-frames/test-result.md) |
| T2.02 | UTF-8・NDJSON、制限と子プロセスとの通信 | 受入済 | [検証1](../20261115-native-extension-streams/test-result.md) [検証2](../20261115-native-extension-rpc/test-result.md) |
| T2.03 | 現行JSON・拡張登録・承認、旧登録処理の撤去 | 受入済 | [検証1](../20261115-native-extension-registration/test-result.md) [検証2](../20261115-native-extension-host-wiring/test-result.md) [検証3](../20261115-native-extension-legacy-removal/test-result.md) |

### T3

| ID | 機能 | 状態 | 根拠・残る作業 |
|---|---|---|---|
| T3.01 | 通常のVT・Unicode幅・端末応答、compact cell | 受入済 | [検証1](../20261115-native-terminal-width/test-result.md) [検証2](../20261115-native-terminal-engine/test-result.md) |
| T3.02 | 旧互換テスト基盤の撤去と現行計測経路 | 受入済 | [検証](../20261115-native-artifact-cleanup/test-result.md) |

### T4

| ID | 機能 | 状態 | 根拠・残る作業 |
|---|---|---|---|
| T4.01 | 新規状態からのサーバー起動、HTTP/WS、起動CLI | 受入済 | [検証](../20261115-native-server-startup/test-result.md) |
| T4.02 | TLSとホスト・オリジン検査 | 受入済 | [検証](../20261115-native-server-tls/test-result.md) |

### T5

| ID | 機能 | 状態 | 根拠・残る作業 |
|---|---|---|---|
| T5.01 | 実PTY、キー・resize・応答、終了・回収 | 受入済 | [検証1](../20261115-native-terminal-stream/test-result.md) [検証2](../20261115-native-server-pty/test-result.md) |
| T5.02 | スナップショット・再接続・現行状態の通常再起動 | 受入済 | [検証](../20261115-native-live-terminal/test-result.md) |

### T6

| ID | 機能 | 状態 | 根拠・残る作業 |
|---|---|---|---|
| T6.01 | Vueの認証・現行API、端末表示・入力 | 受入済 | [検証](../20261115-native-web-shell/test-result.md) |
| T6.02 | タブとペインの構造操作・比率・拡大・同時表示 | 受入済 | [検証1](../20261115-native-web-workspace-controls/test-result.md) [検証2](../20261115-native-web-multipane/test-result.md) |

### T7

| ID | 機能 | 状態 | 根拠・残る作業 |
|---|---|---|---|
| T7.01 | 拡張起動・停止・ログ・承認画面・登録編集 | 受入済 | [検証1](../20261115-native-extension-runtime/test-result.md) [検証2](../20261115-native-extension-controls/test-result.md) [検証3](../20261115-native-extension-editor/test-result.md) |
| T7.02 | Rust SDKとJavaScript用Node.js SDK、実stdio | 受入済 | [検証1](../20261116-native-extension-sdk/test-result.md) [検証2](../20261116-native-node-extension-sdk/test-result.md) |
| T7.03 | 拡張パッケージの作成・導入・検証・有効化・削除 | 受入済 | [検証1](../20261116-native-extension-package-format/test-result.md) [検証2](../20261116-native-extension-package-install/test-result.md) |
| T7.04 | 拡張SDKの表示面とVue描画・表示設定 | 受入済 | [検証](../20261116-native-extension-display/test-result.md) |
| T7.05 | 拡張からの担当起動依頼、SSH中継、Vue承認、起動結果 | 受入済 | [検証1](../20261119-native-machine-operator-launch/test-result.md) [検証2](../20261119-native-machine-operator-web/test-result.md) [検証3](../20261119-native-machine-operator-result/test-result.md) |
| T7.06 | 追加指示の受付・転送・結果、連続投入、PTYの書込み受領 | 受入済 | [検証1](../20261119-native-machine-operator-prompt-completion/test-result.md) [検証2](../20261119-native-machine-operator-sequential-prompts/test-result.md) [検証3](../20261119-native-pty-input-receipt/test-result.md) |
| T7.07 | 固定PJのファイル参照・一覧・検索・版付き編集 | 受入済 | [検証1](../20261120-native-machine-operator-project-file-mcp/test-result.md) [検証2](../20261120-native-machine-operator-project-edit-mcp/test-result.md) |
| T7.08 | 固定PJのGit状態・履歴・未コミット差分・コミット差分 | 受入済 | [検証](../20261120-native-machine-operator-project-git-mcp/test-result.md) |
| T7.09 | 固定PJの非対話コマンドの開始・照会・停止 | 受入済 | [検証1](../20261120-native-machine-operator-project-exec-a/test-result.md) [検証2](../20261120-native-machine-operator-project-exec-mcp/test-result.md) |
| T7.10 | Codex・Claude Codeに同梱MCPを自動登録 | 受入済 | [検証](../20261120-native-machine-operator-engine-mcp/test-result.md) |
| T7.11 | 固定PJの規約・スキル・付属資料をCLIとMCPで参照 | 受入済 | [検証](../20261120-native-machine-operator-project-skill-mcp/test-result.md) |
| T7.12 | 固定PJの依頼元ペインごとの作業メモをMCPで一覧・読取り・保存 | 受入済 | 両SDKの4実PTYと実OpenSSHで共有・版競合・領域差し替え・返信喪失・失効を確認した。 [検証](../20261120-native-machine-operator-project-memory-mcp/test-result.md) |
| T7.13 | 実Claude Code・Codexの初回指示と追加指示、長時間待機からの受領 | 受入済 | 両SDKで両エンジンの初回指示と追加指示が実モデル経路へ届いた。Claude Codeの長時間待機とCodexの公式Stopの後、同じ会話への一回だけの配送を確認した。 [検証](../20261120-native-machine-operator-codex-stop/test-result.md) |
| T7.14 | 拡張と専用デスクトップの接続 | 部分受入 | **2026-12-14 通知から拡張へ進む（T7.14.notification）受入**: サーバー拡張通知 RPC（`notice.publish`/`notice.revoke`・停止/無効化/TTL 自動失効）と HTTP API（`/api/v1/extension-notices{,/confirm-open}`）、通知窓 `操舵室の待機通知` からの専用 WebView 導線・失効拒否を実装し、Linux X11 + GTK/AT-SPI で Rust/Node.js 拡張双方を確認（`scripts/smoke_desktop_extension_notification.py`）。[通知拡張検証](../20261214-native-extension-notification/test-result.md) [独立点検](../20261214-native-extension-notification/review.md)。**2026-12-14 会話からの拡張専用操作（T7.14.conversation）受入**: ネイティブ会話窓（`soda-desktop-assistant conversation`）へ対象 `run_id` 一致検証付き拡張操作パネルと `soda-desktop-webview` 専用窓導線を追加し、Linux X11 + GTK/AT-SPI + WebKitGTK で Rust/Node.js 拡張の操作・結果・専用窓反映・旧 `run_id` 対象不一致拒否・PTY 継続を確認（`scripts/smoke_desktop_extension_conversation.py`）。[会話拡張検証](../20261214-native-extension-conversation/test-result.md) [独立点検](../20261214-native-extension-conversation/review.md)。Linuxの実Wry/WebKitGTK、WSL2+WSLg（GDK_BACKEND=x11）、およびWindows 11 WebView2（`soda-desktop-webview.exe`）でRust製とNode.js上のJS製拡張の承認、表示・操作、再ログイン状態維持、無効化、旧操作404と画面の失効、別セッションを維持した窓の終了を受入。macOS（`T7.14.macos`）のみ残る。 [Linux検証](../20261123-native-desktop-extension-webview/test-result.md) [WSL検証](../20261212-native-wsl-extension-webview/test-result.md) [Windows検証](../20261212-native-windows-extension-webview/test-result.md) |
| T7.15 | プラグインアプリの画面・操作とplugin CLI | 受入済 | T8のpluginCLIに対応。操作の一覧・実行・結果照会まで。[検証](../20261116-native-plugin-applications/test-result.md) |
| T7.16 | 拡張の成果物登録・取得とVue導線 | 受入済 | [検証](../20261117-native-extension-artifacts/test-result.md) |
| T7.17 | 拡張タスクの登録・保存・起動とVue導線 | 受入済 | [検証](../20261117-native-extension-tasks/test-result.md) |

### T8

| ID | 機能 | 状態 | 根拠・残る作業 |
|---|---|---|---|
| T8.01 | ワークスペースのファイル一覧・検索・閲覧・編集、最小Vue | 受入済 | [検証](../20261117-native-workspace-files/test-result.md) |
| T8.02 | 現行の作業先調査と候補選択、作業先の固定・解除 | 受入済 | [検証1](../20261117-native-work-inspection/test-result.md) [検証2](../20261118-native-work-binding/test-result.md) |
| T8.03 | 通常ログインの作業メモと版付き保存 | 受入済 | [検証](../20261118-native-work-memory/test-result.md) |
| T8.04 | 通常ログインのGit履歴、状態、未コミット差分、コミット差分 | 受入済 | [検証1](../20261118-native-workspace-git-history/test-result.md) [検証2](../20261118-native-workspace-git-working-tree/test-result.md) [検証3](../20261118-native-workspace-git-commit-diff/test-result.md) Linuxの通常ログインWebで選択SSH先の四読取りと同run端末復帰も受入。 [SSH検証](../20261128-native-web-remote-git-review/test-result.md) |
| T8.05 | エージェント観測、Claude Code・Codex会話報告、Claude Codeのサブエージェント報告 | 受入済 | [検証1](../20261117-native-agent-observation/test-result.md) [検証2](../20261118-native-agent-reports/test-result.md) [検証3](../20261118-native-subagent-reports/test-result.md) |
| T8.06 | Claude Code・Codexのペイン別利用状況 | 受入済 | [検証](../20261118-native-agent-usage/test-result.md) |
| T8.07 | 会話メッセージと過去履歴、別作業先への会話転送 | 受入済 | Claude Code・Codexの現在の本文を通常ログインと実SSHで取得し、会話・run・接続の切替で旧本文を止めることを確認した。履歴の検索と新規ペインでの再開、会話の書き出しと、転送先の設定済みPJでの受取り・保存と、Claude Code・Codexの標準履歴への登録を受入。配布CLIで転送・受領・履歴登録と、run・PJ・物理接続の途中変更を検証した。表示はT9・T13。 [本文](../20261120-native-agent-conversation/test-result.md) [履歴と再開](../20261120-native-agent-session-history/test-result.md) [書き出し](../20261120-native-agent-session-export/test-result.md) [受取り・PJ保存](../20261121-native-agent-session-import/test-result.md) [標準履歴への登録](../20261121-native-agent-session-install/test-result.md) [CLI](../20261121-native-agent-session-transfer-cli/test-result.md) |
| T8.08 | 追加エンジンの検出・会話・利用状況、アカウントの利用枠 | 受入済 | 6種の前面検出・Copilot現在会話・Copilotペイン別利用状況に加え、AGY・Muse・Grok・Cursorの会話本文/履歴・ペイン別利用状況およびCodex/Claude Codeアカウント利用枠を隔離フィクスチャ・契約単体・固定release `soda`/`sodactl` 正式smokeで受入（Bob Shellは検出のみ対象、実ベンダー外部通信・他OSは残差）。 [追加エンジン正式受入](../20261211-native-additional-agents-acceptance/test-result.md) [Copilot利用状況](../20261121-native-copilot-usage/test-result.md) [前面検出の検証](../20261121-native-additional-agent-detection/test-result.md) [Copilotの現在会話の検証](../20261121-native-copilot-conversation/test-result.md) |
| T8.09 | システムOpenSSH、Rustブリッジ、接続管理と通常端末・読取り | 受入済 | [検証](../20261118-native-machine-connections/test-result.md) |
| T8.10 | 実PTY内のCLI認証と現行runの紐付け | 受入済 | [検証](../20261118-native-pane-invocation/test-result.md) |
| T8.11 | ローカルの基本質問と文面編集・並べ替え・表の行別選択 | 受入済 | [検証1](../20261119-native-pane-questions/test-result.md) [検証2](../20261119-native-pane-questions-web/test-result.md) [検証3](../20261119-native-pane-question-structured/test-result.md) |
| T8.12 | 質問の画像・音・コード・成果物と条件分岐 | 受入済 | 条件付き回答、添付・成果物の描画と隔離、実SSHでの配信と再接続、全終了経路での容量回収を確認した。 [検証](../20261120-native-pane-question-rich-content/test-result.md) |
| T8.13 | ローカルVue端末へのクリップボード画像の受け渡し | 受入済 | [検証](../20261119-native-terminal-clipboard-image/test-result.md) |
| T8.14 | 予約の計算・保存と実行管理 | 受入済 | 現行のREST・WebSocket、コマンドの実行・回収、Claude CodeとCodexへの指示、実行履歴と復元を確認した。CLI・VueはT9・T13、端末別リマインダーはT10.01。 [コア](../20261119-native-schedule-core/test-result.md) [コマンド実行](../20261120-native-schedule-command-runtime/test-result.md) [エージェント指示](../20261120-native-schedule-agent-runtime/test-result.md) |
| T8.15 | 遠隔Webプレビュー | 受入済 | 現在runの候補操作と、Vueでの表示許可・更新・取消を受入。実Chromium・OpenSSH・ペイン内CLIでIDを照合し、新しい接続では再許可が必要。認証の保存中も失効IDを回収する。ブラウザーPCの配布CLIで、別ログインと同じ現行SSHへの手動ヘルパー接続、物理切断と表示元WS終了による失効を受入。現行の三者が揃った場合の表示準備、担当ヘルパーの初回取得と依頼元の取消、Bの物理切断前後を受入。許可した表示元だけへの起動情報の引渡し、受理・終了、依頼元終了後の受理済み表示の維持を受入。実アプリへのHTTP・WebSocket転送は受け入れ済み。実PTYの登録、同一Aストリームの維持、Bの実OpenSSH切断時の旧本文拒否、取消と無通信の枠回収を確認。WebSocketは上流サブプロトコルと256KiBまでのメッセージを保持する。ブラウザーPCの手動ヘルパーで実Chromiumの認可、HTTP POST、先行SSE、種別を保つWSを受入。Bの23接続を撤回して同じヘルパーの別表示を維持し、Bの実SSH切断後もAの同じアプリと端末を保持した。配布Vueからの開閉も受入。実Chromiumで認可、同じ依頼の読取りと受理、権限と埋込みを拒否された際の後始末を確認した。ペイン内CLIの起動と同じ表示先の複数依頼も受入。受理後にCLI返信を失っても表示が続き、別表示の閉鎖中も共有接続が維持される。手動CLIと後続の自動起動が共有するRustヘルパーを受入。呼出し元の停止、管理切断、Ready保留とActive閉鎖で待受と上流を回収する。同じサーバー内の認証済み管理接続も受入。現行の表示元とrunを照合し、既存の専用接続を保持しながら待受と上流を回収する。ブラウザーPC確認も受入。現行の組と親Originに束縛したIPv4待受を使い、Chromiumと一回消費を検証した。ローカルは通常管理WSで確認と開始・停止まで受入。物理TCPへ送る前の取消と、回収中の枠保持を確認した。実OpenSSH先の管理開始と停止、旧証明の拒否、実TCP待受と共通枠の回収も受入。配布Vueで自動起動、ブラウザーPC確認、再試行と手動切替を受入。実OpenSSHで旧確認を拒否し、二つのアプリで同じ実ヘルパーを使うことと個別閉鎖のフォーカスを確認した。 [自動起動と手動切替](../20261122-native-web-preview-auto-vue/test-result.md) [遠隔管理WS](../20261122-native-web-preview-controller-remote/test-result.md) [ローカル管理WS](../20261122-native-web-preview-controller-local/test-result.md) [ブラウザーPC確認](../20261122-native-web-preview-loopback-proof/test-result.md) [サーバー内の管理接続](../20261121-native-web-preview-managed-local/test-result.md) [共用ヘルパー](../20261121-native-web-preview-managed-core/test-result.md) [ペインCLIからの起動](../20261121-native-web-preview-pane-open/test-result.md) [Vueからの起動](../20261121-native-web-preview-vue/test-result.md) [ブラウザーPCのゲートウェイ](../20261121-native-web-preview-gateway/test-result.md) [アプリWebSocket](../20261121-native-web-preview-app-ws/test-result.md) [HTTP転送](../20261121-native-web-preview-http-streams/test-result.md) [起動情報と受理](../20261121-native-web-preview-offers/test-result.md) [準備依頼](../20261121-native-web-preview-open-ownership/test-result.md) [候補操作](../20261121-native-web-preview-registration/test-result.md) [表示許可](../20261121-native-web-preview-viewers/test-result.md) [手動ヘルパー](../20261121-native-web-preview-helper/test-result.md) |
| T8.16 | リモートデスクトップ共有と操作 | 受入済 | Linux X11 ヘルパー（`linux-x11-helper.py`、Gdk/GdkPixbuf JPEG・libX11/libXtst 入力・xclip クリップボード・PulseAudio ffmpeg システム音声）・サーバー `desktop_share` の `linux-x11` バックエンドおよび `allowAudio` ポリシー・Vue 許可リスト＆音声トグルを実装し、実 Xvfb `:98`（1280x800）・実 WSLg PulseAudio（RDPSink 440Hz 実音）・実 Chromium Vue（`DesktopSettings` / `RemoteDesktopWindow`）で `T8.16.share`・`T8.16.interact`・`T8.16.audio`・`T8.16.clipboard`・`T8.16.boundary` の全 5 段階を受入した。 [X11共有・操作・境界](../20261214-native-desktop-share-x11/test-result.md) [X11音声](../20261215-native-desktop-share-audio/test-result.md) [レビュー](../20261215-native-desktop-share-audio/review.md) |
| T8.17 | 会話の要約セッションと通知配信 | 受入済 | **2026-12-15 追加通知配信（T8.17.additional-delivery）受入・T8.17 全 9/9 完全受入**: TUI 外側端末通知（`crates/tui/src/notify.rs`: `OSC 9`/`OSC 99`/`OSC 777`/`BEL`・`TMUX` パススルー・制御文字除去・初回ベースライン＆同ペイン抑止）と採用版 Vue Web Audio `ToneSound`（非フォーカス時発火・音オフ非発火）を `scripts/smoke_additional_notification_delivery.py` で検証・独立最終レビュー通過。[追加通知配信](../20261215-native-additional-notification-delivery/test-result.md) [独立点検](../20261215-native-additional-notification-delivery/review.md)。**2026-12-15 既定 Codex 完了通知（T8.17.default-codex）受入**: `completion_reporter` の `--no-daemon` 限定解除＋共有デーモン親時の `invocation_slot` 認証済み前景 `codex` ピン留めを実装し、実 `codex-cli 0.177.3`（既定起動・loopback モック endpoint）の `scripts/smoke_default_codex_completion.py`（なりすまし拒否・Turn 1/2 完了・`stop_hook_active=true` 取消・実 PTY 入力失効・`run1`/`run2` 隔離）を検証・独立最終レビュー通過（残るは `T8.17.additional-delivery` のみ）。[既定Codex完了](../20261215-native-default-codex-completion/test-result.md) [独立点検](../20261215-native-default-codex-completion/review.md)。**2026-12-15 遠隔機器の完了見返し（T8.17.remote-completion）受入**: サーバー SSH ブリッジ経路の waiting-only 射影撤去（物理完了証明・ローカル専用 inbox 拒否維持）および採用版 Vue のリモートワークスペース通知購読・対象ペイン移動・機器切替リセットを実装し、実 OpenSSH A→B＋実 Chromium 採用版 Vue（`scripts/smoke_remote_completion.py`）で検証・独立最終レビュー通過。[遠隔完了](../20261215-native-remote-completion/test-result.md) [独立点検](../20261215-native-remote-completion/review.md)。実PTYのClaude Code待機ID、認証済みの通常WSで先送り・対応済みを共有し、再起動後に復元する経路を受入。配布Vueの通知ベル・履歴・対象ペイン選択と、実OpenSSHによる機器切替後の通知操作を受入。旧購読の遅延、ワークスペース削除、run交代、認証済み再接続の回帰を確認した。要約の有界な入力と原子的キャッシュを受入。Claude CodeとCodexの専用要約を通常管理WSと実SSH先で起動し、明示的な再開、差分、再構築、取消時の子孫回収を受入。配布Vueの要約・モデル候補・取消を受入。実Chromium・OpenSSHで、会話と接続先が変わった場合の回収、旧キャッシュの抑止、読取り上限と部分表示、フォーカスと端末入力を確認した。配布Vueの画面内・OS待機通知を受入。二つのChromium、実OpenSSH、8件上限、通常キーのフォーカス、許可・runの失効を確認した。Linuxのネイティブ通知ウィンドウで現在の待機、解消、run交代、切断と再接続を受入。Webの先送り・対応済みをLinuxのGTKへ反映し、同じ実行と待機に一致する判断だけを採用する経路を受入。待機・先送りの行から対象の専用窓を開く経路を受入。Linuxの通常TUIで入力待ち件数の表示を受入。Linuxの通常TUIで現在の入力待ち一覧と同じ実行への移動を受入。Linuxの通常TUIから先送りと対応済みを共有する経路を受入。LinuxのGTKからの先送り・対応済みを実Chromiumと共有する経路も受入。Linuxローカルでは入力待ちとCodex 0.172.0の `--no-daemon` の完了を受け、Vueの機器・workspace別の履歴から現行runへ戻る導線、TUIとGTKの完了行を受入。ローカルの確定設定、通知の資料付き作業要約とVue・GTKへの一言、GTKの編集・同じ担当への明示返信と結果照会を受入。既定の共有デーモンの完了、遠隔完了と追加配信は残る（Linux ローカルの Claude Code 完了通知・履歴保持・run交代分離は `crates/server/src/runtime/panes/hub.rs` 修正と `scripts/smoke_claude_completion.py` で受入済み）。 [Claude完了通知](../20261211-native-claude-completion-acceptance/test-result.md) [作業要約と返信](../20261127-native-local-notification-work-reply/test-result.md) [ローカル通知の見返し](../20261127-native-local-notification-followup/test-result.md) [GTKの操作](../20261123-native-desktop-waiting-actions/test-result.md) [TUI共有判断](../20261123-native-tui-waiting-decisions/test-result.md) [TUI待機一覧](../20261123-native-tui-waiting-list/test-result.md) [TUI待機件数](../20261123-native-tui-waiting-notices/test-result.md) [共有判断](../20261122-native-desktop-notice-decisions/test-result.md) [デスクトップ待機通知](../20261122-native-desktop-notice-window/test-result.md) [Webの待機通知](../20261122-native-notification-web-delivery/test-result.md) [配布Vueの要約](../20261122-native-summary-vue/test-result.md) [共有ストア](../20261121-native-shared-notification-state/test-result.md) [配布Vue](../20261122-native-notification-vue/test-result.md) [要約キャッシュ](../20261122-native-summary-cache/test-result.md) [専用要約セッション](../20261122-native-summary-runner/test-result.md) |
| T8.18 | エージェントのforkと連携グラフ | 完全受入 | **2026-12-15 他の対象エンジンと別機器での分岐（T8.18.other-forks）受入・T8.18 完全受入（11/11）**: Server の `Role::TerminalClient` リモート fork 認可＋`WeakActor` 所有権・失効フェンスおよび採用版 Vue（`client.ts` / `PaneFrame.vue` / `agentFork.ts` / `AgentForkDialog.vue` / `web/dist`）を接続し、ローカル Copilot/Muse（同一ディレクトリ・worktree・最初の知らせ）および実 OpenSSH A↔B＋実 Chromium 採用版 Vue `AgentForkDialog` 別機器分岐 E2E（`scripts/smoke_other_forks.py`）を検証・独立最終レビュー通過。[他エンジン・別機器分岐](../20261215-native-other-forks/test-result.md) [独立点検](../20261215-native-other-forks/review.md)。**2026-12-15 別機器の連携グラフ（T8.18.graph-remote）受入**: A 所有クロス機器グラフ上のリモートノード・リモートリンクに対する `sodactl`（`graph_reads.rs`/`wire.rs`）および TUI（`forms.rs`）のデコード修正を実装し、実 OpenSSH A↔B＋実 Chromium 採用版 Vue＋実 `sodactl graph show`（`scripts/smoke_graph_remote.py`：B ブリッジ拒否・リモートカタログ・CRUD・Vue 描画・SSH 切断保持＆再接続再取得・削除）を検証・独立最終レビュー通過。[遠隔グラフ](../20261215-native-graph-remote/test-result.md) [独立点検](../20261215-native-graph-remote/review.md)。LinuxローカルのCodexを新しいGit worktreeへ分岐し、選択時に最初の知らせを送る経路を受入。確定先のルート、元の状態の保持、子の別UUIDと現行物理報告、本文後の承認でEnterが届かないことを確認した。 [検証](../20261127-native-local-codex-worktree-fork/test-result.md) LinuxローカルのCodexの同じ場所への分岐を受入。元の物理プロセスと場所、子の固定引数・準備・通常入力、起動全量受理後の分岐元注記を確認した。 [検証](../20261124-native-local-codex-fork/test-result.md) ローカルのグラフを通常管理WSから一回読み、現行構成・実行と担当・子件数を取得する経路を受入。配布Vueのローカルグラフで、同名の現在ペイン、更新と移動、ズーム・接続の世代、停止中と稼働中のフォーカスを受入。同じローカルサーバー内の端末間の3種類の線の設定、改訂付きの一括編集、停止の永続化を受入。保存中の同じ接続のACKと別接続のPTY入力・グラフ読取りを実バイナリで確認した。配布Vueの線の管理も受入。二画面の競合、送信前の取消と送信後の再表示、実PTYへの通常入力、実SSH先では管理入口が出ないことを確認した。Rustの完了・承認待ちの発火判定、保留の実行世代、出力から作る文面を現行設定で受入。既存の実PTY観測が採用した前面と画面から、確実な完了・承認回と失効を内部で取る経路を受入。確定した線から現在のPTY所有者を選び、保存失敗・結果不明・run交代・無効化をまたぐ観測を実PTYで確認した。確定範囲の稼働端点を共有枠内で自動取得し、閲覧や認証済みセッションがなくても実PTYの作業中から待機への変化を確認した。Linuxのローカル完了トリガの配送を受入。実PTYで本文と送信キー、同じ配送先での順番、確定保存と上限、再起動、旧送信の抑止を確認した。ローカル完了線の配送履歴を受入。管理WebSocketと配布Vueで送信・待機・見送り・失敗、部分と結果不明の区別、現在の接続と線、保持上限を確認した。現在のローカルノード間の線を配布Vueで描画し、方向・線種・停止、実矩形、寸法と並びの更新、古い応答と端末入力を受入。ローカルの承認待ちトリガと通知モードの配送を受入。管理WebSocketと実PTYで、1秒の保持、起動時の基準、両端の現在性、元の解消後の旧入力停止、枠の扱いと履歴を確認した。通常管理WebSocketのローカル配送結果の購読を受入。実PTYと二つの接続で、既存履歴と同じ記録、登録応答の先着、欠落の通知と再購読、削除と資格失効を確認した。配布Vueで現在の線の結果・1.5秒の強調と開いている履歴の更新を受入。二つの実Chromiumで実PTYの配送を観測し、旧購読・欠落後の旧履歴の失効とフォーカスを確認した。配布の通常CLIで現在の線と配送履歴を読取り、実PTYの送信・停止、接頭辞、切断と失効を確認した。自動配送の回数上限到達を通常管理WSで受入。予約・返金・部分・結果不明、現在の線と資格、独立した購読と欠落を確認した。配布Vueで自動配送の上限通知を受入。グラフの開閉、実別機器を選んだ画面、既存のローカル接続、最新3件・4秒、現在のフォーカスを確認した。開いているグラフで同じ改訂の停止を線と管理欄に反映し、編集内容・フォーカス・保存順・接続の世代を維持する動作を受入。手動で上限を下げた確定保存から他の通常接続へ通知し、未決予約と返金、確定後の自動到達を区別する動作を受入。現在の実行・担当へ一回だけキーを運ぶ通常認証CLIを受入。実PTYで部分受理と担当交代を確認した。Linuxの承認委任を受入。現在の実PTYへ確定・取消の一バイト、完全配送後だけ有効になる依頼、別のペイン・実行交代・停止・期限、同時返答と不明時の再送抑止を確認した。ローカル監督役への配下一覧を受入。確定した構成の集約、待機と停止、通常の手動入力、現在の物理書込み、各線の履歴、再起動と同じペインでの前面交代後の再送抑止を確認した。ローカルの小数座標の保存を受入。停止端末とアプリ、独立接続の競合、削除・解除と通常再起動、保存待ち中の通常PTY入力を確認した。TypeScript版と照合した矩形、重なりの増分、空き升、手動の位置補正のRust計算を受入。確定構成から自動配置と囲いを作り、明示位置と同じ文書に保存して取得するサーバー経路を受入。二つの通常管理接続、確定待ち中の通常PTY入力、再起動、実Node SDKアプリを確認した。通常管理WebSocketの手動配置の補正と確定、および囲いを広げる直接指定の一括拒否を受入。二つの接続、通常PTY、再起動、保存待ち中の資格失効と結果不明からの取得を確認した。配布Vueの自由配置を受入。現在の囲い・カードと線、パン・ズーム、ドラッグ・方向キー・取消と補正、未配置と狭い画面の選択、二画面の競合と結果不明、資格失効とフォーカスを確認した。通常管理WebSocketで別画面へ確定改訂を知らせるRust側を受入。二つの物理接続で登録と通知、確定前の抑止、読戻し、資格、既存の履歴と端末操作を確認した。LinuxローカルのGit本体とlinked worktreeの識別、確定配置の構成、実PTYの現在場所が変わったときの保存前再確認を受入。確定改訂とVueの同時表示の結線を受入。二つの実Chromiumで確定位置と線、未保存のドラッグ・線の下書き、フォーカスと端末への復帰を確認した。現行ペインを明示して配布CLIで分割した子が開始を報告したときに、自動の監督線・承認通知線を一つの改訂に保存する経路を受入。保存時の親子の停止、通常入力、手動分割との区別を確認した。VueのGit worktreeの外枠と内側のworkspace、子の仮移動・確定、代表交代、狭い一覧と実PTYを受入。Git worktree外枠から全ペインの平行移動、Alt・取消、一回の確定、複数画面を受入。同一改訂でも閉じた所属を競合として読み直し、実Chromiumの確定競合と端末入力を確認した。Linuxローカルの通常管理WebSocketでClaude Codeを同じ実ディレクトリに分岐する経路を受入。実PTYと固定配布版で現在の会話、重複拒否、通常キー、準備の期限、資格失効、回収、書込み結果の区別を確認した。分岐先の起動検知から確認入力待ち・準備完了までを受入。管理接続を変えた照会、実PTYへの通常入力、同じ前面の観測失効、資格の有効性と保持上限を確認した。通常CLIからも同じディレクトリへの分岐を受入。新しいGit worktreeへの事前確認を受入。実Gitと実PTYでHEAD、階層衝突、同じ作成先と登録だけ残った作成先、資格失効、参照とindexの不変を確認した。配布Vueの同じ場所への分岐を受入。確認した会話・子のrun・初回購読、利用者が選んだペイン・フォーカス、再接続と通常入力を実Chromiumで確認した。Linuxの通常管理WebSocketで、確認したClaude Codeの会話を新規Git worktreeに作成し、専用workspaceの子で起動する経路を受入。実Gitと実PTYで重複、同時開始、元の変更、資格失効と部分的効力を確認した。通常CLIの新規worktreeへのClaude Code分岐を受入。固定配布と実Git・実PTYで準備・待機・既知パス、切断前後の送信回数を確認した。配布VueのClaude Codeの新規worktree分岐を受入。実Gitと実PTYで候補の失効、未コミットの保持、子の準備・明示移動、予定パスと期限切れの再ログインを確認した。TUIの新規worktreeへのClaude Code分岐を受入。実TTYで編集、候補のページ送り、Gitの途中効果、別runの拒否、専用workspaceの子での入力を確認した。 [TUI worktree分岐](../20261124-native-tui-agent-fork-worktree/test-result.md) [Vue worktree分岐](../20261124-native-web-agent-fork-worktree/test-result.md) [CLI worktree分岐](../20261124-native-cli-agent-fork-worktree/test-result.md) [worktree作成と起動](../20261124-native-agent-fork-worktree-create/test-result.md) [Vueの分岐](../20261124-native-web-agent-fork-claude/test-result.md) Linuxの端末版からも同じ場所への分岐を受入。実内外PTYで取消、同じrun内の会話交代、子PTYの通常入力、開始後の切断・復元を確認した。 [TUIの分岐](../20261124-native-tui-agent-fork-claude/test-result.md) 他エンジン・別機器での分岐（`T8.18.other-forks`）と別機器の連携グラフ（`T8.18.graph-remote`）が残る（CLI分割・Webグラフ双方からの親子関係作成・可視確認・リロード保持・親PTY復帰は `T8.18.other-lineage` として受入済み）。 [親子関係の確認](../20261211-native-graph-other-lineage/test-result.md) [worktreeの事前確認](../20261124-native-agent-fork-worktree-preview/test-result.md) [通常CLIの分岐](../20261124-native-cli-agent-fork-claude/test-result.md) [分岐先の準備状況](../20261124-native-local-agent-fork-readiness/test-result.md) [Claudeの同じ場所への分岐](../20261124-native-local-agent-fork-claude/test-result.md) [worktree外枠の一括移動](../20261124-native-local-graph-worktree-move/test-result.md) [Vueのworktreeの外枠](../20261124-native-local-graph-worktree-frames/test-result.md) [分割した親子の連携線](../20261124-native-local-agent-lineage-split/test-result.md) [複数画面の確定改訂](../20261124-native-web-graph-revision-refresh/test-result.md) [Git worktreeの構成](../20261124-native-local-graph-worktree-topology/test-result.md) [確定改訂の配信](../20261124-native-local-graph-revision-watch/test-result.md) [Vueの自由配置](../20261124-native-web-graph-placement/test-result.md) [手動配置の補正と確定](../20261124-native-local-graph-manual-placement/test-result.md) [自動配置の確定](../20261124-native-local-graph-arrangement/test-result.md) [囲いと置き場所の計算](../20261123-native-local-graph-frame-geometry/test-result.md) [ローカルの座標保存](../20261123-native-local-graph-layout-positions/test-result.md) [ローカル監督役の配下一覧](../20261123-native-local-supervision-notice/test-result.md) [ローカルの承認委任](../20261123-native-local-approval-delegation/test-result.md) [手動上限の保存通知](../20261123-native-local-graph-lowered-limit-events/test-result.md) [開いているグラフの自動更新](../20261123-native-web-graph-limit-refresh/test-result.md) [Vueの回数上限通知](../20261123-native-web-graph-limit-notices/test-result.md) [上限到達の管理配信](../20261123-native-local-graph-limit-events/test-result.md) [CLIの構成と履歴](../20261123-native-cli-local-graph-reads/test-result.md) [Vueの配送結果](../20261123-native-web-graph-run-events/test-result.md) [ローカルの配送結果配信](../20261123-native-local-graph-run-events/test-result.md) [承認待ちの配送](../20261123-native-local-graph-approval-notice/test-result.md) [ローカルの線描画](../20261123-native-web-graph-edges/test-result.md) [配送履歴](../20261123-native-local-graph-history/test-result.md) [完了トリガの配送](../20261123-native-local-graph-trigger-delivery/test-result.md) [自動観測](../20261123-native-local-graph-sampling/test-result.md) [線と観測所有者](../20261123-native-local-graph-owner-scope/test-result.md) [連携用の観測](../20261123-native-agent-graph-observation/test-result.md) [発火判定](../20261123-native-agent-graph-trigger-rules/test-result.md) [Vueの線の管理](../20261123-native-web-graph-links/test-result.md) [ローカルの線設定](../20261123-native-agent-graph-local-links/test-result.md) [読取り](../20261123-native-agent-graph-local-projection/test-result.md) [実Web](../20261123-native-web-graph-local-view/test-result.md) |
| T8.19 | ペイン内プログラムのdisplay入口 | 受入済 | 実ペインの作成・更新・閉鎖、画面操作と版付きデータ、同じrunの待機と切断を既存Vueと結線した。 [検証](../20261120-native-pane-display/test-result.md) |
| T8.20 | SSH経由の質問と回答 | 受入済 | 選んだ接続先の実CLIと質問画面を結線した。上限、確定後の応答喪失、保留中の切替、資格失効を実SSHとChromiumで確認した。 [検証](../20261120-native-remote-pane-questions/test-result.md) |

### T9

| ID | 機能 | 状態 | 根拠・残る作業 |
|---|---|---|---|
| T9.01 | soda/sodactlの起動・認証と実装済み機能のCLI | 部分受入 | Linuxの引数なしの `soda` と `--state-dir ABS` からの起動・認証、および `sodactl` 対応コマンド全体の終了コード（0/1/2/3）・JSON 1 行出力・認証/logout 失効・非 loopback 拒否・`docs/sodactl.md` 利用手順照合を受入（全 21 スイート 209 試験＋`scripts/smoke_sodactl_command_contract.py`）。Windows実機配布CLI（`T9.01.windows`、`sodactl.exe` `x86_64-pc-windows-msvc` `.zip` 配布物展開・SHA-256・`--help`/exit 2/exit 3/`login`/`session`/`state`/`logout`・ログアウト失効）も受入。残るはmacOS（`T9.01.macos`、実機なし）。 [Windows CLI](../20261212-native-windows-cli/test-result.md) [検証1](../20261115-native-server-startup/test-result.md) [検証2](../20261118-native-pane-invocation/test-result.md) [検証3](../20261119-native-pane-questions/test-result.md) [検証4](../20261120-native-machine-operator-project-exec-a/test-result.md) [手元の状態から接続](../20261123-native-tui-local-attach/test-result.md) [引数なし起動](../20261123-native-tui-default-launch/test-result.md) [コマンド契約](../20261211-native-sodactl-command-contract/test-result.md) |
| T9.02 | スタンドアロンTUIの端末描画・キー・IME・ペイン操作・再接続 | 部分受入 | **2026-12-17 Linux 追加端末・IME・Kitty 拡張キー（`T9.02.extra-input`）受入**: `crates/tui/src/input/{extended.rs,../input.rs}` に Kitty keyboard protocol 拡張（`CSI u` サブパラメータ・`:1`/`:2` 受理・`:3` release 抑止・shifted キー・空修飾子・ロック修飾ビット除去・機能キー `:event_type` 正規化と無修飾 `P..=S` SS3・43/43 単体試験）を実装し、実 `target/release/soda`（SHA `bcc056ba...`）で実 IBus/Mozc + GTK VTE（`scripts/smoke_terminal_ibus_ime.py`: preedit 非漏洩・単一確定・`stty -g` 復元）および実 Wayland Sway headless + `foot`（`CSI > 3 u`）+ `wtype`（`scripts/smoke_terminal_wayland_input.py`: 通常キー・Kitty `CSI u` Ctrl+A・Up 矢印 release 非重複・日本語 UTF-8・`Ctrl+B q` 終了・`stty -g` 復元）を受入（残るは `T9.02.macos`）。[追加端末・IME](../20261216-20261217-native-tui-extra-input/test-result.md) [独立点検](../20261216-20261217-native-tui-extra-input/review.md)。**2026-12-14 Windows TUI（T9.02.windows）受入**: `soda-tui.exe`（Win32 ConsoleGuard RAII 復元・`Ctrl+B q` 離脱・同一 `run_id` 自動再接続）を Windows 11 実機で検証（`scripts/smoke_windows_tui.py`、SHA-256 `12f66144fda54b8908964423c3943cf9d40258d7829b40be1d0e5c550df264c3`）。[検証](../20261214-native-windows-tui/test-result.md) [独立点検](../20261214-native-windows-tui/review.md)。Linux通常TUIの別タブ移動を受入。同／別workspaceの既存／新tabへ同run・PIDで移し、空親整理・保存focus・停止選択・旧所属失効・応答不明・描画とACK後の入力復帰を確認（Rust316 unique＋新TTY20／旧経路8、5実負対照、外部worktree正式20、cross／fresh final指摘0、T1 cc899ede／T2 b4050f56／T3 b1607f0e）。[別タブ移動](../20261129-native-tui-pane-transfer/test-result.md) [独立点検](../20261129-native-tui-pane-transfer/review.md)。個別ペイン構造管理を受入済みとし、追加端末・IMEとWindows/macOSの残りは未受入を維持。Linux通常TUIの同一タブで入替え・縦横境界・四辺移動・確認付き置換と同run復帰を実装・検証（Rust147 unique＋新TTY12／旧入口8、4実負対照、外部worktree起動、cross／fresh final指摘0）。[配置調整](../20261129-native-tui-pane-arrangement/test-result.md)  Linuxローカル通常TUIの個別ペイン改名・消去・確認付き終了と同run復帰を実装・検証（187 unique、6実負対照、外部worktree起動）。[個別ペイン管理](../20261129-native-tui-pane-management/test-result.md) Linux通常TUIのワークスペース作成・UTF-8改名・全配下終了と元run復帰を受入。163 unique、6実負対照と復元、別worktree起動、cross0、独立最終R1 should1修正・R2残指摘0。 [ワークスペース管理](../20261129-native-tui-workspace-management/test-result.md) Linuxローカル通常TUIのタブ追加・UTF-8改名・確認付き終了と元の同一run入力復帰を受入。133 unique・7実負対照と復元・別worktree起動、cross0・独立最終R1記録should1を修正しR2残指摘0。別tab／workspaceへのpane移動・遠隔編集・他OSは残す。 [タブ管理](../20261129-native-tui-tab-management/test-result.md)  LinuxKittyの通常TUIで、ローカル/登録SSH先の履歴を開き、検索・選択・リサイズして同じrunの入力へ戻る経路を受入。 [履歴閲覧](../20261128-native-tui-scrollback-copy/test-result.md) Linux通常TUIの登録SSH先選択・同runへの文字/画像表示と入力・手元復帰を受入。物理接続/run/peer交代、取消、入力結果不明と再送なし、補助拒否、TTY復元を確認。 [接続先選択](../20261128-native-tui-machine-selection/test-result.md)  Linuxの閲覧用 `soda tui` で認証済みの現在のローカルペインを描画する経路を受入。内外の実PTYで、投影の確定と描画後のACK、期限・切断での未確定の抑止、端末の復元、同じ実行の継続を確認した。Linuxの操作用 `soda tui --input` で通常キー、確定UTF-8、1件8KiB以内のテキスト貼り付けを受入。入力は初回描画とACK後のペイン・runに束縛し、失効・期限・実行交代で遅れた入力が次の実行へ入らないことを実PTYで確認した。同じタブの実行中ペインを前後に巡回し、表示完了前の切替競合では元の同じrunに復帰する経路を受入。Linuxでアイドル時の管理WS切断後に同じタブとrunへ再接続する経路を受入。Linux X11のGTK VTEとFcitx5/Mozcで日本語IME入力を受入。Linuxの閲覧用 `--tab` で一つの管理WSを使う1・9・32ペインの同時表示を受入。`--input --tab` で、同じ画面に全ペインを置いたまま選択したrunへの入力と前後切替、応答保留・失効・切断・run交代での破棄と復元を受入。Linuxの複数表示で選択先のカーソルを表示し、別枠の更新、切替、外側のサイズ変更、外側モード不明時の反転と端末復元を受入。Linuxの複数表示も切断後に同じ配置と全runへ再接続し、全枠の新規確認・描画・ACKまで入力を保留する経路を受入。LinuxのmodifyOtherKeysと基本CSI uから通常VT、同じペインの操作・切替・画像貼り付けへ復帰する経路を実XTermで受入。稼働中の同一ユーザーのRustサーバーに絶対state dirからUnixソケットで接続する経路を受入。Linuxの引数なし起動で、最初のタブ作成、共有する実行への再接続、保存したタブの復元を受入。Linuxの通常TUIで同じワークスペースのタブを前後と番号で移動する経路を受入。Linuxの通常TUIで、番号付き一覧から別ワークスペースのアクティブタブを開く経路を受入。 Linuxの通常TUIで、選択ペインの拡大・復帰を受入。 右・下への分割と新しい実行への移動を受入。 上下左右の稼働ペイン選択とフォーカス保存を受入。ほかのIME環境と端末拡張、ワークスペース・タブ・ペインの編集、他OSが残る。 [端末表示](../20261122-native-tui-terminal-view/test-result.md) [キーと貼り付け](../20261122-native-tui-terminal-input/test-result.md) [ペイン巡回](../20261122-native-tui-pane-cycle/test-result.md) [再接続](../20261122-native-tui-reconnect/test-result.md) [日本語IME](../20261122-native-tui-japanese-ime/test-result.md) [複数ペイン表示](../20261122-native-tui-tab-view/test-result.md) [複数ペイン入力](../20261122-native-tui-tab-input/test-result.md) [選択カーソル](../20261123-native-tui-tab-cursor/test-result.md) [複数表示の再接続](../20261123-native-tui-tab-reconnect/test-result.md) [拡張形式のキー](../20261123-native-tui-extended-keys/test-result.md) [手元の状態から接続](../20261123-native-tui-local-attach/test-result.md) [引数なし起動](../20261123-native-tui-default-launch/test-result.md) [同じ作業先のタブ移動](../20261123-native-tui-tab-navigation/test-result.md) [ワークスペース選択](../20261123-native-tui-workspace-navigation/test-result.md) [ペイン拡大・復帰](../20261123-native-tui-zoom/test-result.md) [ペイン分割](../20261123-native-tui-pane-split/test-result.md) [方向移動](../20261123-native-tui-direction-focus/test-result.md) |
| T9.03 | TUIの画像・ファイル・クリップボード・質問・通知 | 部分受入 | **2026-12-17 追加 Linux 端末・Wayland 構成（`T9.03.extra-linux`）受入**: `crates/tui/src/clipboard.rs`・`view/tab.rs` にローカル限定・64 KiB 上限・2 秒タイムアウト＋子回収の OS クリップボード書き込みヘルパー（X11 `xclip` / Wayland `wl-copy`、SSH 時抑止）を実装し、`target/release/soda`（SHA `8d238ab7...`）で実 GTK VTE + X11 `xclip`（OSC 52 非保存環境でのスクロールバックコピー）および実 Wayland Sway headless + `foot`（`selection-target=none` 下の `wl-copy` 保存・Wayland PNG `Ctrl+V` 貼付・Sixel テキストフォールバック＋PTY 継続・`stty -g` 復元）を検証（`scripts/smoke_terminal_extra_linux.py`、残るは `T9.03.macos`）。[追加Linux端末・Wayland](../20261216-20261217-native-tui-extra-linux/test-result.md) [独立点検](../20261216-20261217-native-tui-extra-linux/review.md)。**2026-12-15 Windows TUI メディア・質問・通知（T9.03.windows）受入**: Windows 11 実機 `soda-tui.exe`（PE MZ, SHA-256 `186a7febd1a7f06f476ae707892077648f349087659f1f0b36831daf41dcf207`）で未認証 exit 3 境界、`--inline-images` アタッチ／離脱、PNG `upload-image`、UTF-8 `upload-file`、実 Win32 クリップボード日本語 `clipboard-paste`、実 `sodactl ask` 連携の `questions`/`answer`、承認済み拡張の `notices`、および PTY 同一 `run_id` 継続を検証（`scripts/smoke_windows_tui_media.py`）。[検証](../20261214-native-windows-tui-media/test-result.md) [独立点検](../20261214-native-windows-tui-media/review.md)。LinuxKittyの通常TUIでキー・ドラッグ・ダブルクリックの選択をOSC52で実clipboardへコピーする経路を受入。取消・無選択・上限・許可拒否では番兵を保持し、通常/Signal後の9モードとtermios復元を確認。VTE/OS helper/他OSのコピー受入は残る。 [選択とコピー](../20261128-native-tui-scrollback-copy/test-result.md) ローカルLinux X11のCtrl+Vで4形式のクリップボード画像を同じ実行に保存し、パスを入力順どおりに貼り付ける経路を受入。X11選択領域と保存物の実バイト、実PTY、ブラケットペースト、上限、期限での子の回収、ペイン切替・再起動・ログアウトでの保留破棄を確認した。Waylandのローカル画像取得も受入。隔離Swayと実PTYで4形式、既存のX11、実行境界を確認した。Linuxの複数表示でも実X11と単一座席WaylandのPNGを選択したrunへ渡し、入力順、切替と終了時の子回収、保留した応答の破棄を確認した。Linuxの通常TUIで現在の作業先の入力待ち件数を受入。単純選択に対応する画面への配信と、Linuxの通常TUIで発信元・長文の表示、回答と取消を受入。背後の更新中も同じ管理接続を使い、閉じた後に元のrunの最新描画を確認した。Linuxの通常TUIで現在の待機一覧と対象runへの移動を受入。Linuxローカルの独立TUI画像表示も受入。Kittyの既定と明示Xterm Sixelの画像・文字・同run入力・分割・復元を実端末で確認した。既定Xtermは文字表示とし、長い明示Sixelの端末保持枠制限を記録した。ローカルLinux通常TUIの6形式・初期値・補足と条件付き質問を受入。同時接続ブラウザーの媒体・成果物、2TUIとの競合、入力隔離、結果不明時の再送なしと再取得を確認した。ほかのWaylandコンポジター、他OSが残る。 [追加質問](../20261129-native-tui-question-forms/test-result.md) [TUI画像](../20261128-native-tui-inline-images/test-result.md)通常TUIの先送り・対応済みの共有は受入。 [TUI共有判断](../20261123-native-tui-waiting-decisions/test-result.md) [TUI待機一覧](../20261123-native-tui-waiting-list/test-result.md) [TUI質問](../20261123-native-tui-single-questions/test-result.md) [質問の配信](../20261123-native-question-screen-capability/test-result.md) [TUI待機件数](../20261123-native-tui-waiting-notices/test-result.md) [X11](../20261122-native-tui-clipboard-x11/test-result.md) [Wayland](../20261122-native-tui-clipboard-wayland/test-result.md) [複数表示](../20261123-native-tui-tab-clipboard/test-result.md) Linuxローカル通常TUIの機器内未処理通知一覧を受入。別workspaceの再発見、Vue共有判断、同run/PID復帰、所属変更・切断・失効・再起動、実ページ・マウス隔離を確認。 [通知一覧](../20261203-native-tui-notification-list/test-result.md) Linux通常両入口からlocal/登録SSH先へ手元の通常ファイルを送り、同runへ引用済みパスを一度貼付して通常入力へ戻る経路を受入。8件/256MiB、8192bytes、取消/20秒・不明結果・失効と読取子回収、別worktree正式起動と独立最終を確認。 [通常TUIファイル送信](../20261203-native-tui-file-transfer/test-result.md) |
| T9.04 | 作業先・Git・エージェント・予約・拡張・遠隔機能のCLI/TUI | 部分受入 | **2026-12-15 選択 SSH 先 TUI/CLI 残る補助・管理機能とローカル専用境界（T9.04.remote）受入**: `crates/tui/src/view/tab.rs` のリモート選択時 `Ctrl+B b`/`Ctrl+B a` 優先通知追加・`docs/tui.md` 整合・実 OpenSSH A→B 上の `scripts/smoke_tui_remote_operations.py`（`sodactl` 遠隔読取り＆境界、実 TUI リモート PTY/スクロールバック/Git、全 9 種ローカル専用ショートカット優先通知、ローカル復帰＆予約画面、正常終了＆B `run_id` 維持）を受入（残るは `T9.04.macos`）。[検証](../20261215-native-tui-remote-operations/test-result.md) [独立点検](../20261215-native-tui-remote-operations/review.md)。**2026-12-14 Windows CLI/TUI 管理操作（T9.04.windows）受入**: Windows 11 実機で `sodactl.exe` / `soda-tui.exe` の権限分離（exit 2/3）・8 種管理照会・UTF-8 ワークスペース整理 CRUD・TUI 連携離脱（同一 `run_id` 維持）・`logout` 後失効（exit 3）を確認（`scripts/smoke_windows_mgmt.py`）。[検証](../20261214-native-windows-mgmt/test-result.md) [独立点検](../20261214-native-windows-mgmt/review.md)。Linux通常TUIの選択SSH先Git履歴・変更・差分と同run入力復帰を受入。227 unique・4負対照/復元・外部worktree起動、cross/fresh final指摘0。 [SSH Git](../20261128-native-tui-remote-git-review/test-result.md) Linuxローカルの端末版で現在のPJのGit履歴・変更・差分の閲覧と通常端末への復帰を受入。実Gitの部分PJ、同名削除と未追跡、旧runの成功応答不採用、実PTY受信0を確認した。 [Git閲覧](../20261128-native-local-workspace-git-review/test-result.md)  Linux端末版のClaude Code・Codexの過去会話の一覧と別タブ再開を受入。PJと元の起動場所、実PTYの子と元の通常入力を確認した。 [検証](../20261127-native-local-session-resume-controls/test-result.md) Linuxローカルの端末版で、現在の予約の登録・編集・削除・実行と履歴を受入。実TTYで複数行貼り付け、実シェル、再起動後の実行ID・実行当時の定義と開始・終了、元ペインへの通常入力を照合した。 [検証](../20261127-native-local-schedule-controls/test-result.md) 配布CLIとLinux端末版のCodex worktree分岐と最初の知らせを受入。実GitとPTYで通知1回、確定した子への通常入力を確認した。 [検証](../20261127-native-local-codex-worktree-fork/test-result.md) Codexの同じ場所への分岐を配布CLIとLinux端末版で受入。指定した実PTYへの入力、結果不明時の再送抑止を確認した。 [検証](../20261124-native-local-codex-fork/test-result.md) 通常管理CLIの担当・利用状況・サブエージェントを現在のrunで取得し、実PTY・認証失効・run交代・終了コードを確認した。通常CLIの `graph show` と `graph history` を受入。実PTYに書かれた本文とEnter、履歴、現在の接続、終了と部分出力の抑止を確認した。現在のローカルエージェントへの `agent send-keys` を受入。実PTYのカーソルモード、実行とinstance、資格の失効、部分書込み・送信前の切断・送信後の応答喪失を確認した。配布CLIの `agent reply-approval` を受入。現在の宛先だけが一回返答できることと、専用返答資格では通常管理のキー送信が拒否されることを配布バイナリと実PTYで確認した。通常CLIの `agent fork` で現在の一意な端末を選び、通常の管理資格、既定の準備待ち、起動時の戻り、時間切れ、既知の取消と結果不明を受入。Linuxの端末版の同じディレクトリへの分岐も受入。通常CLIの新規worktreeへのClaude Code分岐を受入。固定配布と実Git・実PTYで準備・待機・既知パス、切断前後の送信回数を確認した。TUIの新規worktreeへのClaude Code分岐を受入。実TTYで編集、候補のページ送り、Gitの途中効果、別runの拒否、専用workspaceの子での入力を確認した。 [TUI worktree分岐](../20261124-native-tui-agent-fork-worktree/test-result.md) [CLI worktree分岐](../20261124-native-cli-agent-fork-worktree/test-result.md) [実PTYの検証](../20261124-native-tui-agent-fork-claude/test-result.md)通常TUIの登録SSH機器選択と端末操作・手元復帰を受入。遠隔の全補助操作や他の通常管理操作、残TUI機能は継続する。 [接続先選択](../20261128-native-tui-machine-selection/test-result.md) [通常CLIの分岐](../20261124-native-cli-agent-fork-claude/test-result.md) [ローカルの承認委任](../20261123-native-local-approval-delegation/test-result.md) [CLIのキー送信](../20261123-native-cli-agent-send-keys/test-result.md) [CLIの構成と履歴](../20261123-native-cli-local-graph-reads/test-result.md) [検証](../20261123-native-cli-agent-reads/test-result.md)  Linux通常CLI/TUIのPJ設定とファイル探索・編集・一回保存・結果照会、通常CLIのGit読取りを受入（Rust592/Web24、正式外部worktree11シナリオ、cross/fresh final指摘0）。[通常PJ作業](../20261204-native-local-workspace-tools/test-result.md)。通常CLI/TUIの会話固定・変更・解除と版付きメモを受入（Rust780 PASS、既存CLI3 FAIL別記、正式外部9群10シナリオ、cross/独立最終R2指摘0）。[会話固定とメモ](../20261204-native-local-work-binding-controls/test-result.md)。設定済みPJの規約・スキル候補/本文/付属資料を参照する通常CLI/TUI入口が残り、T9.04.workspaceの重みは据置。  会話別メモCRUD/検索/分類・記録ToDoをWeb/両通常TTY/読取CLIで受入。Rust66/Web3/正式2 group、固定配布組の外部正式37.850秒。TUI結果不明の最終must1を赤3失敗→green9成功と差分再レビューで解消。追加起動providerは継続。 [会話ツール](../20261204-native-session-tools/test-result.md) [独立点検](../20261204-native-session-tools/review.md) | Linux通常担当の追加23種起動/観測を受入し、担当・予約・拡張の残る通常管理段階をacceptedへ更新。Rust147/Web14/正式5 group、fresh最終指摘解消・strict・main51efb625統合/push済み。[検証](../20261204-native-interactive-agent-providers/test-result.md) [範囲](../20261204-native-interactive-agent-providers/acceptance-scope.md)

### T10

| ID | 機能 | 状態 | 根拠・残る作業 |
|---|---|---|---|
| T10.01 | 立ち絵・会話・通知・設定のネイティブ表示 | 部分受入 | LinuxのGTK通知ウィンドウで、認証済みの実PTYの入力待ち・解消・run交代を表示した。接続切断で旧行を消去して再接続し、認証失効・通常のウィンドウ終了・別セッションの継続を隔離X11で確認した。Webの共有判断を取り込み、先送りを別に表示し対応済みを隠す経路を受入。Linux GTKの会話閲覧、次に開く通知・会話のローカル接続先設定、同梱4素材の静的な立ち絵表示を受入。Linux GTKの作業状態に連動する浮遊立ち絵を受入。同梱素材・サイズ・動きを抑える設定とローカルCOREの話者選択・試聴・保存を受入。さらに実機WSL2+WSLg（`DISPLAY=:0`, `GDK_BACKEND=x11`）で`soda-desktop-assistant`の7ネイティブGTK画面（`portrait`/`portrait --live`/`settings`/`notices`/`conversation`/`reminders`/`screenshot`）の起動・認証済み接続完了・通常閉鎖（exit 0）・サーバーPTY継続（`T10.01.linux-wsl`）を受入し、`docs/desktop-assistant.md`へWSLg提供水準を明記した。 [WSLネイティブ表示](../20261212-native-wsl-desktop-assistant/test-result.md) **2026-12-14 ネイティブ設定（テーマ・窓レイヤー・トレイ常駐：`T10.01.settings-actions`）受入**: `AppearancePreferences`（`theme` / `window_layer` / `tray_enabled`）を `desktop.json` へ永続化し、設定窓・静的／連動立ち絵窓へ反映。実機 Linux X11 + GTK/AT-SPI（`scripts/smoke_desktop_settings_actions.py`）で保存・再起動復元・立ち絵適用・不正値 fail-closed を確認。[設定拡張検証](../20261214-native-desktop-settings-actions/test-result.md) [独立点検](../20261214-native-desktop-settings-actions/review.md)。**2026-12-15 Windows ネイティブ表示・設定（`T10.01.windows`）受入**: `soda-desktop-assistant-win.exe`（PE MZ, SHA-256 `c920ead84de295c2520d412e16e5a4fbef55c9e1ee2ed828266df0a62b36ea70`）で 4 種の実 Win32 トップレベル窓（立ち絵・待機通知・会話・設定）の可視観測と `WM_CLOSE` exit 0、認証境界（exit 2/3）、schema 1 設定永続化＆schema 2 fail-closed 拒否、およびサーバー PTY 継続を確認（`scripts/smoke_windows_desktop_assistant.py`）。[Windows表示検証](../20261214-native-windows-desktop-assistant/test-result.md) [独立点検](../20261214-native-windows-desktop-assistant/review.md)。macOS 実機が残る。 [デスクトップ設定](../20261203-native-desktop-preferences/test-result.md) [連動立ち絵](../20261203-native-desktop-live-portrait/test-result.md)Linux GTKの専用会話からnative ELFのClaude/Codexを明示開始・送信・停止・再開始できる経路を受入。 [会話の操作](../20261203-native-desktop-conversation-actions/test-result.md) Linux GTKの端末別リマインダー（一回予約・削除・本文・確認、停止中の期日と再起動、結果不明の明示解除、実CORE/ALSAの音声と子の回収）を受入。 [リマインダー](../20261203-native-desktop-reminders/test-result.md) Linux GTKの待機と先送りからも共有の判断を保存できる。 [GTKの操作](../20261123-native-desktop-waiting-actions/test-result.md) [待機表示](../20261122-native-desktop-notice-window/test-result.md) [共有判断](../20261122-native-desktop-notice-decisions/test-result.md) [会話閲覧](../20261122-native-desktop-conversation/test-result.md) [接続先設定](../20261122-native-desktop-connection-settings/test-result.md) [立ち絵](../20261122-native-desktop-portrait/test-result.md) |
| T10.02 | 操舵室・エージェント端末のWebViewとウィンドウ連携 | 部分受入 | LinuxのWry/WebKitGTK専用窓で現行Vueを開き、通常のログイン、実キーボードとPTY表示、同一オリジンの制限、窓・WebKit・管理WSの解放と同じPTYの継続を確認した。Linux X11の画像貼り付けも受け入れ、同じ実行の保存・入力と、失効時の生データの破棄を確認した。Linuxのエージェント専用窓も受け入れ、指定したワークスペース・ペイン・runだけを管理WSから表示・操作できた。Linux X11のFcitx5/Mozcで日本語確定と画像貼り付けを受け入れた。Swayの単一座席でWayland画像も受け入れ、座席が増えた場合の破棄を確認した。GTKの待機行から指定した実行を開く経路も受け入れた。さらにWSL2+WSLg（`GDK_BACKEND=x11`）で通常WebView（`操舵室 WebView`）と固定run専用窓（`エージェント端末 WebView`）の起動・通常閉鎖・WebKit回収、およびWSL環境でのローカルX11 `xclip`画像貼付修正（`crates/tui/src/clipboard.rs`）＋実X11ログイン/PTY実行/画像貼付/固定run入力（`T10.02.wsl`）を受入し、`docs/desktop-assistant.md`へWSLg提供水準を明記した。 [WSL WebView](../20261212-native-wsl-desktop-webview/test-result.md) さらにWindows 11実機（`x86_64-pc-windows-msvc` + Microsoft Edge WebView2 Runtime）で `wry` ベースの `soda-desktop-webview.exe` を実装・ビルドし、CLI境界・未認証401・通常窓（ログイン・日本語IME→実PTY・クリップボードPNG貼り付けHTTP 201＆保存＆PTYパス反映・OSC 1337 840px実描画・外部オリジン遷移遮断・`WM_CLOSE` exit 0）・同一ユーザーデータ再起動での資格非残存（`with_incognito(true)`）・専用窓（`#soda-native-agent`固定・同一run PTY継続・固定外遷移遮断・`WM_CLOSE` exit 0・PTY継続）（`T10.02.windows`）を受入した。 [Windows WebView2](../20261212-native-windows-desktop-webview/test-result.md) その他のWayland環境とIME（`T10.02.wayland-input`）も2026-12-17に受入した（実 `labwc 0.7.1` で `wayland-info` の右寄せ `%2u` global ID `name:  9` を `single_wayland_seat` が失敗する不具合を `crates/tui/src/clipboard.rs` で修正＋負対照回帰テスト 13/13 PASS、`scripts/smoke_desktop_webview_wayland_input.py` で純 Wayland Sway 1.9 + IBus/Mozc の preedit 隔離・`日本` 単回確定・PNG 貼付および非 Sway `labwc 0.7.1` の入力・PNG 貼付・終了後ペイン継続を確認）[Wayland IME/labwc](../20261217-20261217-native-wayland-webview-input/test-result.md) [独立点検](../20261217-20261217-native-wayland-webview-input/review.md)。残るは macOS（`T10.02.macos`、実機なし）。 [通常WebView](../20261122-native-desktop-gtk-webview/test-result.md) [X11画像](../20261122-native-webview-clipboard-x11/test-result.md) [専用窓](../20261122-native-desktop-agent-webview/test-result.md) [日本語IME](../20261122-native-webview-japanese-ime/test-result.md) [Wayland画像](../20261122-native-webview-clipboard-wayland/test-result.md) [待機行から開く](../20261122-native-desktop-notice-open/test-result.md) |
| T10.03 | 録音・画面取得・素材取り込み・OS読み上げ | 部分受入 | **2026-12-17 Linux Wayland 画面取得（`T10.03.wayland-capture`）受入**: `soda-desktop-assistant screenshot`（SHA `ae344a65...`）に XDG Desktop Portal (`org.freedesktop.portal.Screenshot`) 経由の非同期 Wayland 取得経路（`O_NOFOLLOW | O_NONBLOCK`・32 MiB/8192 px/16M px/8 MiB PNG 上限・`PendingPortal` 単一クリーンアップ・7/7 単体試験）を実装し、実 Sway 1.9 headless（`GdkWaylandDisplay`）+ 実 `grim` ポータル（`scripts/smoke_desktop_wayland_screenshot.py`）で権限拒否・ユーザー取消・1280×720 実画素取得・プレビュー・破棄・再取得・既存非上書き・`CreateOnly` 保存・正常終了（exit 0）を受入（残るは `T10.03.macos-capture`）。[Waylandスクリーンショット](../20261216-20261217-native-wayland-capture/test-result.md) [独立点検](../20261216-20261217-native-wayland-capture/review.md)。**2026-12-15 ネイティブ録音（T10.03.audio-recording）受入**: `audio_recording` コア・Linux GTK3 録音窓（`soda-desktop-assistant record`）・Win32 `waveIn` RAII 録音バイナリー（`soda-desktop-recorder.exe`, PE MZ, SHA-256 `dbcdf7653dbdf1ac8ace0de163b2b597bd7bddfd78db6fb5909aa55a9af93032`）を実装し、Windows 11 実機マイク 3 台列挙・実録音／停止／WAV 保存・既存非上書き保護・取消、および Linux X11 実 GTK3/AT-SPI 窓での開始／停止／確認／保存拒否／取消／終了を検証（`scripts/smoke_audio_recording.py`）。[検証](../20261214-native-audio-recording/test-result.md) [独立点検](../20261214-native-audio-recording/review.md)。**2026-12-15 OS音声読み上げ・停止（T10.03.os-speech）受入**: `os_speech` コア・`soda-desktop-speech`・Linux `soda-desktop-assistant os-speech` を実装し、Windows 11 実機 `soda-desktop-speech.exe`（PE MZ, SHA-256 `3b3c6c2bb771a75a4815e43c2f22734e97243b0e1b7c932e286eaef18916ce13`）で実 SAPI 音声一覧・実デバイス日本語読み上げ・途中 `stop` 即時停止（0.029秒・残留 0）・非無音 PCM WAV・既存保護・exit 0/1/2 境界、および Linux 未導入時の誠実な `backend_unavailable` を検証（`scripts/smoke_os_speech.py`）。[検証](../20261214-native-os-speech/test-result.md) [独立点検](../20261214-native-os-speech/review.md)。Linux X11のネイティブ窓で既定以外の画面選択と一回の取得、PNGの確認・取消・保存と確定後の終了を受入。物理寸法と実画素、RandR差し替えの拒否、既存ファイルの保持を実X11で確認した。さらにWindows 11実機で `soda-desktop-screenshot.exe`（`--features native-windows-capture`）を実装・検証し、実モニター一覧・更新（0回取得）、`WDA_EXCLUDEFROMCAPTURE`自窓非混入、1回取得・プレビュー・有効PNG保存（3200x2000）・既存ファイル保護・`WM_CLOSE`終了コード0（`T10.03.windows-capture`）を受入した。さらにLinux GTKでカスタム立ち絵素材の有界取り込み（PNG/JPEG/WebP/GIF・8MiB/4096px上限・`0700`/`0600`原子的保存・不正/破損/symlink拒否）・`desktop.json`関連づけ・GTK素材管理窓と`portrait`実描画・上書き/削除後フォールバック（`T10.03.materials`）を受入した。Waylandの取得、macOS、録音・読み上げを続ける。 [X11スクリーンショット](../20261123-native-linux-screen-snapshot/test-result.md) [Windowsスクリーンショット](../20261213-native-windows-screenshot/test-result.md) [素材取り込み](../20261214-native-desktop-materials/test-result.md) |
| T10.04 | 既存Python音声合成とRust側の再生・停止 | 部分受入 | **2026-12-15 Windows Python 合成・`waveOut` 再生・停止（T10.04.windows）受入**: `windows_voice` コアおよび `soda-desktop-voice.exe`（PE MZ, SHA-256 `0f5476e3a16376f6509e295d6f0cbf883ab517a1b3277800deb8e80056e1ba0c`）を実装し、Windows 11 実機で実 `C:\Python314\python.exe`＋`worker.py` 契約ワーカー・実 `waveOut` 出力 5 台列挙・`speakers`・`synthesize` 非上書き保護・実再生完了・途中 `stop` 即時停止（0.044秒）＆同デバイス再再生・残留 `python.exe` 0 件・不正 WAV／不明デバイス拒否を検証（`scripts/smoke_windows_voice.py`）。[検証](../20261214-native-windows-voice/test-result.md) [独立点検](../20261214-native-windows-voice/review.md)。LinuxでRustのCLIと既存Pythonを結線し、VOICEVOX CORE 0.17.1から実際に読み上げWAVを取得した。固定Python資産29ファイルを維持し、同じワーカーで2件の合成、不正応答、プロセス群の停止と回収を確認した。LinuxのALSA再生と停止、さらにWSL2+WSLg（PULSE_SERVER/PipeWire+ALSA aplay）での合成・全PCM照合・default/pipewire/null経路・停止回収を受入。Linux GTKから既存Pythonによる合成・再生・停止を受入。macOSが残る。 [デスクトップ音声](../20261203-native-desktop-preferences/test-result.md) [Python合成](../20261122-native-voice-python-worker/test-result.md) [ALSA再生](../20261122-native-voice-alsa-playback/test-result.md) [WSL音声](../20261212-20261212-native-wsl-voice-playback/test-result.md) |

### T13

| ID | 機能 | 状態 | 根拠・残る作業 |
|---|---|---|---|
| T13.01 | 端末内画像表示、任意ファイルの受け渡し、SSH先への画像ペースト | 部分受入 | LinuxKittyの通常ローカル/SSH TUIの履歴閲覧で、文字・画像・カーソル・マウスの共通viewport、物理WS/run/機器交代の旧選択失効と同run入力を受入。 [履歴の画像と所有](../20261128-native-tui-scrollback-copy/test-result.md) Vueから現在のSSH端末へ4形式の画像を貼り付ける経路を、実ChromiumとOpenSSH、実PTYで受入。同じrunへの入力順と切替での破棄、ローカルHTTPを確認した。ローカルWebではセル指定のiTerm2 PNGを実PTYとChromiumで受入。画素、上書き、履歴、同じrunの再購読、切替と上限時の文字継続を確認した。Linuxの通常Webでは、選択SSH先のセル指定iTerm2 PNG、同UUIDのA/B分離、履歴・同run入力、実物理再接続とB再起動後の画像分離も受入。ローカル任意ファイルのサーバー受信を256MiB、公開境界、停止の実PTYで受け入れた。ローカルVueの単一ファイルドロップ、未選択ペインの入力順、エージェント専用窓を実Chromiumで受け入れた。Linuxの配布Vueでlocal/SSHの一件・複数ファイルをドロップ/実OS pickerから渡す経路を受入。実256MiB、20秒/取消の無貼付、known prefix/unknown、切替・再接続・run交代と入力順を確認した。端末リンクと元パスのローカル/SSH経路も受入済み。Linuxの通常ローカル/SSH WebとX11固定run専用窓で、実Chafa 1.14.0のKitty直接RGBA・明示c/r・分割転送を受入。実画素、履歴と同run入力、focus/selection、機器・物理接続・runの所有、上限と取消/期限後の回復を確認した。Linuxの通常ローカル/SSH WebとX11固定run専用窓で実ChafaのSixelも受入。RGB/HLS、透明余白、分割ST・取消・期限と共有資産枠、実セル寸法、履歴・入力とrun/接続分離を確認した。独立TUIはLinuxローカルの既定Kitty PNG・明示Xterm Sixelを受入。通常起動と明示単一/分割、実入力・更新・resize・再購読・退出、既定Xterm/off/tmuxの文字表示を確認した。Linux独立TUIの実SSH機器選択と対応画像・同run入力、切替/取消/復旧時の画像解除も受入。 [TUI機器選択](../20261128-native-tui-machine-selection/test-result.md) さらにRust端末エンジンへKitty `f=24`(RGB)・`f=100`(PNG分割/メタデータ除去)・`c`/`r`自動寸法・`C=1`(複数行カーソル非移動)・`z`・`a=t`/`a=p`/`a=d`(`d=a`/`d=i`配置除去・`d=A`/`d=I`保存解放・FIFO上限8)・`a=q`(`OK`/`ENOTSUP`)とSixelラスタ省略・2引数ラスタ・VT340既定16色パレットを実装し、`t=f`/`t=t`/`t=s`/`o=z`/`#16`未定義/`#256`・48KB/64000px上限拒否後回復と採用済みVue実ChromiumのSixel画素描画・PTYエコー（`T13.01.extra-protocols`）を受入。 [追加画像命令](../20261211-native-extra-image-protocols/test-result.md) Linux/WSL追加環境（`T13.01.more-linux`）も実機WSL2+WSLg上の採用済みVue実Chromium（OSC 1337/Kitty/Sixel 3方式実画素・単一/複数ファイルドロップ・クリップボードPNG・IME日本語確定・テキスト選択・未認証401）・WSLg WebView（`xclip` PNG貼り付け＋通常閉鎖）・TUI単体試験（clipboard 10/graphics 17/image 5）で受入。 [WSL画像・ファイル](../20261212-native-wsl-media-and-files/test-result.md) 他OSのうちWindows実機ブラウザー（`T13.01.windows`）もWindows 11ネイティブChrome（OSC 1337/Kitty/Sixel 3方式実画素・単一/複数ファイルドロップ・クリップボードPNG）およびEdge（ログイン・OSC 1337実画素・PTY継続）＋未認証401で受入。 [Windows画像・ファイル](../20261212-native-windows-browser-media-files/test-result.md) 残るはmacOS（`T13.01.macos`、実機なし）。 [TUI画像](../20261128-native-tui-inline-images/test-result.md) [Sixel画像CLI](../20261128-native-sixel-cli-images/test-result.md) [Kitty画像CLI](../20261128-native-kitty-cli-images/test-result.md) [SSH端末内PNG](../20261128-native-web-remote-inline-png/test-result.md) [端末リンク](../20261128-native-web-terminal-file-links/test-result.md) [複数・SSHファイル転送](../20261128-native-web-file-transfer/test-result.md) [Webドロップ](../20261123-native-local-web-file-drop/test-result.md) [ファイル受信](../20261123-native-local-drop-file-ingress/test-result.md) [端末内PNG](../20261123-native-iterm-inline-png/test-result.md) [検証](../20261123-native-remote-clipboard-image/test-result.md) |
| T13.02 | 追加質問形式・メディア・成果物と表示パネル・全設定 | 受入済 | 採用済みVueの実Chromium E2Eで設定ダイアログのテーマ・表示・端末・ログイン／接続（`T13.02.terminal-settings`）および通知・エージェント連携（`T13.02.agent-settings`）の変更・保存・リロード後復元と実PTY入力継続を受入。[全設定](../20261211-native-web-settings-acceptance/test-result.md) [検証1](../20261119-native-pane-question-structured/test-result.md) [検証2](../20261116-native-extension-display/test-result.md) Linuxの通常ブラウザーとGTK/Wryで四辺・帯・浮動・保存と実端末復帰を受入。[表示配置](../20261203-native-display-layout/test-result.md) 既受入のTUI 6形式・2TUI競合およびSSH遠隔質問（`T8.20`）に加え、2実Chromium画面での`single`→`show_if`/`multi`/`edit`回答同期と明示取消同期・フォーカス復帰（`T13.02.extended-questions`）を受入し7/7完全受入。[追加質問・画面間同期](../20261211-native-web-extended-questions/test-result.md) |
| T13.03 | ワークスペース・エージェント操作の画面導線、会話・グラフ・利用状況・予約 | 受入済 | 採用済みVueの実Chromium E2Eでダッシュボード利用状況・Codexアカウント利用枠（`T13.03.usage`）およびワークスペース作成・手動グループ作成・タブ追加／切替・リロード後復元・`sodactl`永続状態一致（`T13.03.other-controls`）を受入。[利用状況と画面管理](../20261211-native-web-usage-and-controls/test-result.md) 配布VueのLinuxローカルGit履歴・変更・差分の閲覧を受入。狭幅と実キー操作、未保存編集、PJ・接続・run交代時の旧応答と遅延focusを実Chromiumで確認した。 [Git閲覧](../20261128-native-local-workspace-git-review/test-result.md)  配布VueでLinuxローカルのClaude Code・Codexの過去会話の検索と再開を受入。実Chromiumで開始結果不明時の再送抑止、接続やPJ交代後の古い画面移動の抑止を確認した。 [検証](../20261127-native-local-session-resume-controls/test-result.md) 配布VueでLinuxローカルの予約の管理と履歴を受入。二つの実Chromiumの確定状態の反映、実行の結果不明と再送抑止、再起動後の同じ履歴を確認した。 [検証](../20261127-native-local-schedule-controls/test-result.md) 配布VueでCodexの新規worktree分岐と最初の知らせを受入。実Chromiumで明示選択、通知結果、確定した子への通常入力を確認した。 [検証](../20261127-native-local-codex-worktree-fork/test-result.md) Codexの同じ場所への分岐と、正しい子への通常入力を配布Vueの実Chromiumで受入。 [検証](../20261124-native-local-codex-fork/test-result.md) 既存導線に加え、自動・手動のヘルパーでのVueプレビューの開閉、CLIからの起動、複数表示の切替を受入。現在の会話の要約、モデル選択と取消を受入。連携グラフのローカル線の管理、現在の結果・履歴の更新、自動配送の上限通知、開いているグラフの停止状態の自動更新、上限を下げた保存の別画面への通知を受入。Vueの委任選択の説明と保存、実配送後の履歴・停止、通常通知の併存を受入。遠隔Gitの閲覧は受入済み。実PTY前景`claude`の`SessionStart`/`SubagentStart`/`SubagentStop`・`sodactl agent rename`（`smoke-agent`）・`SubagentListDialog`・`StatuslineSettingsDialog`・ペイン利用状況ポップオーバー・`Escape`自動フォーカス復帰・同一ペイン実PTYエコー（`T13.03.conversation-actions`）を受入。[会話・エージェント操作](../20261211-native-web-conversation-actions/test-result.md) さらに実OpenSSH＋Xvfb＋実Chromium採用済みVueで別機器Bのワークスペース・タブ・分割ペイン作成（`POST /api/v1/terminal-launch`）・実B PTY入出力・SSH経由リモートデスクトップ表示（`Linux / X11`・`1280x800` canvas）＆切断回収・グラフ・予約ローカル専用境界（`T13.03.remote-operations`）を受入し12/12完全受入。[別機器操作](../20261215-native-web-remote-operations/test-result.md) [ローカルの承認委任](../20261123-native-local-approval-delegation/test-result.md) [手動上限の保存通知](../20261123-native-local-graph-lowered-limit-events/test-result.md) [開いているグラフの自動更新](../20261123-native-web-graph-limit-refresh/test-result.md) [Vueの回数上限通知](../20261123-native-web-graph-limit-notices/test-result.md) [Vueの配送結果](../20261123-native-web-graph-run-events/test-result.md) [Vueの線の管理](../20261123-native-web-graph-links/test-result.md) [Vueプレビュー](../20261121-native-web-preview-vue/test-result.md) [検証1](../20261117-native-workspace-files/test-result.md) [検証2](../20261119-native-machine-operator-web/test-result.md) |
| T13.04 | モバイル・アクセシビリティ・CLI／デスクトップとの画面連携 | 部分受入 | 実Chromiumのモバイルコンテキスト（`390x844`/タッチ/`MobileShell`/`PanePicker`/ダッシュボード/`ExtraKeys`/グラフ/設定/実PTY、`T13.04.mobile-features`）、デスクトップのARIAロール・キーボードのみの設定操作・`Escape`フォーカス復帰・`Tab`端末復帰＆実PTY入力（`T13.04.accessibility`）、および実PTY内`sodactl ask`（成果物／コード付き質問）・`sodactl display set|close`・設定／通知音／拡張入口と終了時フォーカス復帰（`T13.04.cli-desktop-integrations`）を受入。[CLI・デスクトップ連携](../20261211-20261211-native-web-cli-desktop-integrations/test-result.md) [モバイル・支援機能](../20261211-native-web-mobile-a11y/test-result.md) [検証1](../20261115-native-web-shell/test-result.md) [検証2](../20261115-native-web-multipane/test-result.md) Windows実機ブラウザー（`T13.04.windows`）もWindows 11ネイティブChrome（IME日本語確定・ARIA＆Escapeフォーカス復帰＋ブラウザーキーボード入力・`sodactl ask`・`sodactl display set`/`close`）およびEdge（ログイン・IME日本語確定）＋未認証401で受入。[Windows画面連携](../20261212-native-windows-browser-integrations/test-result.md) 残るはmacOS（`T13.04.macos`、実機なし）。 |

### T11

| ID | 機能 | 状態 | 根拠・残る作業 |
|---|---|---|---|
| T11.01 | Linux、WSL、Windows、macOSの配布と機能別実機検証 | 部分受入 | Linux x86_64 GNUのコア一体配布および全配布要素（`--full`: `soda`/`sodactl`/`soda-desktop-assistant`/`soda-desktop-webview`・`cursor-summary`・`share/sodashitsu/voice-core`・`manifest.json` SHA-256）をWSL2+WSLgで受入し、機能別提供水準を `docs/linux-release.md` へ記録した。さらに2026-12-17に GitHub Actions 非 WSL ネイティブ Linux（`ubuntu-latest`、実行 `50070502887`）上でコア 2 版（`smoke_linux_release.py` 8/8 PASS）および全配布 2 版（`smoke_linux_native_release.py`、`Xvfb` GTK3/WebKitGTK・Node 拡張・v1→v2 更新・復旧 PASS）を検証し `T11.01.linux-core`・`T11.01.linux-full` を受入した。[非WSL Linux検証](../20261217-20261217-native-linux-ci-acceptance/test-result.md) さらにWindows 11 x86_64 MSVC 統合配布（`sodactl.exe`/`soda-desktop-webview.exe`/`soda-desktop-screenshot.exe`・`INSTALL.md`・`manifest.json`）と実機動作・機能別提供水準（`docs/windows-release.md`、`T11.01.windows`）を受入した。残るは macOS（`T11.01.macos`）。 [コア配布](../20261123-native-linux-core-release/test-result.md) [WSL全配布](../20261212-native-wsl-full-release/test-result.md) [Windows配布](../20261213-native-windows-release/test-result.md) |
| T11.02 | 同条件のNode版とRust版のPSS・CPU・遅延比較 | 部分受入 | **2026-12-17 Windows 11 正式比較を受入（`T11.02.windows`）**: 2026-12-16 利用者判断に基づき Desktop アプリ（`soda-desktop-assistant-win.exe` vs Electron 45 Windows）および TUI クライアント（`soda-tui.exe` vs Node `@sodashitsu/tui`）を Windows 11 上で正式比較（全 24 試行 failure=0）。Desktop Standby（6 試行, 全 4 マニフェスト `protocol.py validate` 通過）は Private Bytes 1.40 vs 144.75 MiB（0.0097×）・Working Set 9.92 vs 380.10 MiB（0.0261×）・CPU 0.000% vs 0.107%、TUI Client 1/9/32p（18 試行）は Private Bytes 0.0161×/0.0154×/0.0158×・CPU 0.000〜0.006% で全予算通過。Windows `server-tui` は Rust `soda serve` が Linux/WSL2 専用のため比較不成立と明示記録。**2026-12-17 非 WSL ネイティブ Linux 正式比較を受入（`T11.02.linux-native`）**: GitHub Actions `ubuntu-latest`（実行 `50071629178`・`50060126030`）で Node 基準版 `adb7e3f5`（`176b2025~1`）vs Rust 固定版 `soda` の 5 シナリオ（`idle` / `load` / `input-latency` / `layout-rpc` / `terminal-snapshot`、30/30 マニフェスト検証通過・failure=0）を正式比較し、idle PSS 0.287×/0.399×/0.594×・CPU 0.026〜0.032%、load PSS 0.284×/0.355×/0.557×・CPU 4.20〜5.14%（32p で 3.17× 低 CPU）、打鍵 p95 0.789〜0.829ms で全予算達成（残: macOS 実機）。[非WSL Linux正式測定](../20261217-20261217-native-linux-ci-acceptance/test-result.md)。[Windows 11 正式測定](../20261216-20261217-native-windows-perf/test-result.md)。 **2026-12-16 WSL2 製品全体・デスクトップ待機・WebView 閉鎖を受入（`T11.02.wsl-full`）**: 初回測定で判明した 3 件の CPU 超過原因（`AgentDisplayWatch` 1024B 上限漏れ・`NativeDisplay.paint()` の毎フレーム `term.options.theme` 代入・`>16` ペイン観測周期不整合＋重複送信）を修正した固定版 `25075a93` で再測定（36/36 試行 failure=0、全 12 マニフェスト検証通過）。製品全体アイドル PSS 0.571×/0.569×/0.568×・CPU 0.690×/0.609×/0.493×（32p 55.81%→3.28%）、製品全体負荷 PSS 0.698×/0.707×/0.693×・CPU 0.865×/0.796×/0.736×、継承デスクトップ待機（0.069× PSS, 0.000% CPU）・WebView 閉鎖（30/30 max 537.6ms）の全条件で予算を通過した。[最適化後正式測定](20261216-native-wsl-product-total-cpu-opt/test-result.md) [初回正式測定](../20261216-native-wsl-product-total-perf/test-result.md)。WSL2の初回アイドル・端末出力負荷・打鍵の生値を保存した。RustのTUIにだけ入っていた検査用中継が打鍵に約40msを加えることを確認した。両版を直結した1・9・32ペインの打鍵から表示のp95はNode 6.559・6.099・7.089ms、Rust 1.846・1.654・2.931msで全条件を受入。直結の端末出力最適化後はPSSを81.7%・74.8%・56.8%削減した。以前のRust版からCPUを32.2%・37.5%・35.2%削減し、Node比の負荷予算は9・32ペインで達成。最終候補のWSL2直結出力負荷で、1・9・32ペインのCPUを同じ組のNodeより10.3%・6.9%・32.4%、PSSを81.2%・74.2%・57.2%削減し、全条件を受け入れた。通常管理WSの構成取得RPCは直結180標本のp95で3条件すべて予算内。直結のアイドル18試行ではPSSを84.3%・68.9%・40.4%削減し、CPUとPSSの予算を全条件で受入。直結の初回端末スナップショットを180標本で測り、Rustのp95は1.154・1.508・1.473msで全条件の予算内。WSL2の冷温起動360試行を受入。初回のキー応答までのp95は、1・9・32ペインの冷温6条件すべてで予算内、Node比42.3〜85.7%短縮。WSL2の30分連続負荷18試行を受入。RustのPSS中央値は全9試行で最初の5分に対し最後の5分が5%の増加以内。ペイン数別の最大増加は0.94%・0.48%・0.27%。他OS（Windows・Linuxネイティブ・macOS）を測る。 [連続負荷](../20261123-native-paired-linux-stability/test-result.md) [冷温起動](../20261123-native-paired-linux-startup/test-result.md) [端末スナップショット](../20261123-native-paired-linux-terminal-snapshot/test-result.md) [管理RPC](../20261123-native-paired-linux-layout-rpc/test-result.md) [1ペインの追加測定](../20261123-native-single-pane-load-cpu/test-result.md) [端末出力の最適化](../20261123-native-terminal-load-cpu/test-result.md) [直結の端末出力負荷](../20261123-native-paired-linux-load/test-result.md) [直結の打鍵](../20261123-native-paired-linux-input-latency/test-result.md) [直結のアイドル](../20261123-native-paired-linux-idle/test-result.md#直結で再採取した正式結果) [実経路の調査](../20261123-native-paired-linux-direct/research.md) |
| T11.03 | 新規インストール、Rust版の通常更新・再起動・障害復旧 | 部分受入 | Linux x86_64 GNUのコア配布物および全配布要素（`--full` 2版アーカイブ）での新規起動、通常更新と再起動（セッション・ワークスペースUUID・承認済み拡張・`desktop.json` 保持、v2音声/WebView/新PTY）、起動失敗時の状態SHA-256不変と復旧をWSL2+WSLgで受入。さらにWindows 11実機での2版アーカイブ導入・通常更新（セッション/ワークスペースUUID/実PTY保持）・改ざん更新アーカイブの切替前拒否と既存バイナリー/状態保全（`T11.03.windows`）および通常更新時の状態スキーマ境界（`session.json`/`auth.json`）も受入済み。Linuxネイティブ（`ubuntu-latest`、実行 `50070502887`）でのコア 2 版・全配布 2 版の導入／通常更新／ポート競合起動失敗保全＆復旧（`T11.03.linux-native`）も2026-12-17に受入した。[非WSL Linux更新・復旧](../20261217-20261217-native-linux-ci-acceptance/test-result.md) 残るは macOS（`T11.03.macos`）。 [コア更新・復旧](../20261123-native-linux-core-release/test-result.md) [WSL全配布更新・復旧](../20261212-native-wsl-full-release/test-result.md) [Windows更新・復旧](../20261213-native-windows-release/test-result.md) [スキーマ境界](../20261211-20261211-native-state-schema-boundary/test-result.md) |

### T12

| ID | 機能 | 状態 | 根拠・残る作業 |
|---|---|---|---|
| T12.01 | 全機能の統合受入と初回移行処理が本体にないことの最終確認 | 受入済 | 初回 Node 引継ぎ処理・旧互換フォールバック非混入（`T12.01.no-initial-migration`）を受入済み。さらに 2026-12-17 の利用者指示（「現時点の対応環境で完成させます。TypeScript版も実機確認は同様にできていません。」）に基づき、対応環境（Linux WSL2/X11/Wayland + Windows 11）の最終統合候補 `d0fab590` について 7 本の Linux リリースバイナリ SHA-256・別 worktree `aidev smoke` 17/17 PASS・AC1〜AC17 統合受入マトリクス・独立最終レビュー `FINDINGS: 0`・`aidev verify --strict` を完了し `T12.01.product-acceptance` / `T12.01.final-review` を受入（未実測の macOS 14 段階・非 WSL Linux ネイティブ 4 段階は `progress.json` 上 `remaining` のまま明示維持）。[非混入監査](../20261211-native-no-initial-migration-audit/test-result.md) [最終統合受入](native-final-acceptance/test-result.md) [独立最終レビュー](native-final-acceptance/review.md) |
| T12.02 | タスク別のローカル履歴を維持して最終push | 受入済 | 2026-11-29 以降タスク別ローカルコミット後 push・PR なし `--no-ff` main 統合を継続。2026-12-17 の最終統合受入完了後、履歴を維持したまま `feature/native-final-acceptance` を push、`main` へ `--no-ff` マージして `origin/main` と一致同期（`T12.02.final-sync` 受入）。[公開記録](../20261128-native-tui-remote-git-review/decisions.md#d14-利用者の最新指示によるgithub作成全履歴push) [最終統合受入](native-final-acceptance/test-result.md) |

## 受け入れの履歴

T6補足（backend slice当時）: native-workspace-operationsでdomain木編集0ce1cc8、Hub/PTY/保存/認証REST d18d2c3。空間Vueは後続。実HTTP/WS/再起動、91domain/server+browser10の101unique、外部17smoke/fresh finalゼロでbackend slice完了。当時はVue操作が未完了で後続した。現在の基盤T6は受入済み、残UIはT13。

T6 Web操作補足: native-web-workspace-controlsの0bca361でtyped構造client、3c064b7で手動tab/追加/右下分割/名前/順序/個別closeを結線。5efd4e7時点では1pane選択表示、同時配置等は未実装だった。7352932の確認集合照合も加え、171unique/外部17smoke/fresh final R2ゼロで操作UI slice完了。

T6同時表示補足: native-web-multipaneでf20c43d/61d7542/24998fd/b76cc7aと3b82f90/b400c18をlocal commit。64購読・個別model/ACK/input/resize、nested layout/ratio/zoomと生存widget所有を実装。182unique、committed専用target外部17smoke（browser27）、fresh final R2ゼロ。画像・フォーム・display・全設定等はT13に未完了として残る。

T7パッケージ管理consumer補足: 02-runtime（501103f/1d954e6/8da9f1a）の管理CLIと実server verifierも完了。native-extension-package-install家族は実Rust/Node/current WS grantの親結合2件・served Vue58・独立targetのcommitted外部69ec893全21smoke GO・fresh final R1指摘0件で受入。証拠は同work/test-result.md。業務service routingとT7以降の残機能は未完了のまま継続する。

T7表示service進行: T7表示serviceは20261116-native-extension-displayで仕様と4子の段階実装を確定した。01-core（a9d268d〜5813541、bidi修正356fd1e）はwire/有限Model/owner/TTL/rate・weak link/current guardを受入済み。02-runtime（e93f228/724c628/ada0f4f/090448d/6eee46b/551c1c2、購読fence修正e82c537）も実Hub同期Source/Broker/現在設定の所有IO/認証HTTP/実WS/actual Dropと操作結果追跡を実装した。current server156＋不変更host46の202 unique、各taskcheck/cross、独立targetのcommitted外部release service58/既存runtime-PTY16と実Rust-Node controllerの3入口GO、fresh final R1指摘0件で単独runtimeを受入。03-rendererの固定frame/隔離を単独受入し、現在04-uiのcurrent API/served Vue/実SDK結合へ自動前進する。親表示serviceとT7全体は未完了、他OS/正式性能も未受入。

表示service補足: 03-renderer（1144337/92fd801/2ddbe27/91dc71c、keyboard修正3474139）を単独producerとして受入。46 unique/32負対照・committed外部4入口＋修正2入口GO・fresh final0。04-uiの現在API/実served Vue/実SDK結合へ自動継続する。表示家族/T7全体は未完了、資源/他OSも未受入。

表示family受入: 04-uiのcurrent DTO/Client/有界body-frame-operation owner/Vue基本面/設定/focus/Rust-Node SDK例をc1ddf9e〜a65dff3で実装。親の実Rust/Node/current grant/served Vueを含む100browserとcommitted外部22恒久入口、親cross/fresh final R1指摘0件で表示serviceを受入した（証拠: 20261116-native-extension-display/test-result.md）。初回slow receiver2退行は正式差し戻し後T10で修正、元のPTY回収と共通80ms/32保留を維持。T7全体は未完了。次はplugin app/instance/semantic operationをaidevで進め、artifact/task/desktop routingと上位残機能/他OS/正式性能も継続する。

アプリfamily受入: 20261116-native-plugin-applicationsの5子と親統合を完了。現在Domain/Hub/Sourceと実run・認証API、Rust/Node SDK、semantic CLI、Vue main/追加view/7固定配置/確認・結果・focusを実装。親117browser＋actual Rust/Node matrix2と恒久23入口（実行head別根拠は同work/test-result.md）、cross/fresh final R1とも指摘0で受入。HTTP失敗時unknown分類・SDK配布fixture・遅い閉鎖通知focusの親差戻し3件は修正/再review済み。各task local commit、途中push無し。T7全体は未完了、artifact HTTP/task/desktop routingと上位T8〜T13・他OS/正式性能を継続する。次はartifact配信をaidevで進める。

成果物family受入: 20261117-native-extension-artifactsの3子と親統合を完了。現在のstrict DTO／Linux pinned FD・owned IO／actual Authority・Source・script世代／短命bearer HTTP／Rust・Node SDK／served Vueを接続。子Core36・server201・SDK/browser215をscope別に保持し、37有効負対照、全子完了後のcommitted独立target @be174a1の実両SDK結合2と親cross R2／fresh final R1指摘0で受入。秘密URLやWebRTC／自己navigationの限界も明記。親R1の失効待ちGETは正しい中断を失敗と混同したためHEAD観測へ修正・再review済み。恒久入口24へ拡張、各task local commit、途中push無し。T7全体は未完了、次はtask／desktop routingとT8〜T13・他OS／正式性能へ自律継続する。証拠は同family/test-result.md。

タスクfamily受入: 20261117-native-extension-tasksの3子と親全結合を完了。current5methods/strict DTO/owned snapshot・pinned cwd/actual Authority・Source epoch/typed Hub/未起動保存・current activation/native PTY/両SDK/static作者/served Vueを接続。家族重複除外804unique/71有効負対照、全子後のcommitted73ce218の独立target恒久--tasksとproduction--server HTTP/WS/TLS、親cross/fresh finalとも指摘0で受入。各task local commit/途中push無し。startedはOS acknowledgementのみ。証拠は同family/test-result.md。T7 operator/task.prompt/desktop routingと上位T8〜T13/他OS/正式性能は未完了で継続する。

共通依存の先行: T7残operator/task.prompt/desktopに必要な作業先サービスがまだ無いため、20261117-native-workspace-filesでT8のPJ一覧/検索/閲覧/保存と最小Web導線を先行する。全体scopeとT7/T8完了条件は維持。Git/machines/remote/agent等を未完了のまま次workへ引き継ぐ。


担当観測family受入: 20261117-native-agent-observationの3子と親全12ACを完了。owned native前面/有限active画面/担当UUID/推定根拠、actual caller/Source/PJ epoch/Hub/run/実IO終結、strict readonly HTTP→current Vue担当情報を接続。観測は明示open/refreshだけ、idle常時pollやready/実報告/入力許可への変換なし。子の回帰を含むfamily検証union969、122論理134variantのactual guard陰性。committed ef5aab1の独立target/private環境で恒久UI64unit+14実browserと同binaryのruntime process1＝79成功、JS/CSS一致・config30本exact復元・externaltrackedcleanを確認。子/親crossとfresh final、修正再review、strict verify通過。UIの期限後本文focusと生成CSS artifactの指摘は正式差し戻し・実陰性/再test/再reviewで解消。親のnative stop/newrun/通常server restartでworkspace/pane UUID維持・旧run409・担当UUID非再利用・停止中noIOを実画面確認した。各task local commit、途中push/PR無し、人間レビュー未実施。T7 operator/task.prompt/desktop routing、T8残work binding/メモ/会話転送・Git/hooks/fork/subagents/usage/conversation/graph/ask/schedules/machines/remote、T9/T10/T13/T11/T12、他OS/正式PSS・CPU比較は未完了で自律継続する。証拠は同family/test-result.mdとdocs/agent-observation.md。

別マシン接続を `20261118-native-machine-connections` の5子と親の全15基準で受け入れた。システム OpenSSH、OS資格を使うRustブリッジ、接続世代付き中継、CLIとVueの通常端末・読み取りを実接続で照合。最終試験は隔離環境で Rust681、Vue136、Chromium5、起動確認3本の825件、失敗0。全Vue509件は別集計。親最終R2の残指摘は0件。T8は引き続きペイン内CLIの接続と認証、作業先固定・会話・Git・エージェント各機能・質問・予約・遠隔操作を進める。T7残、CLI/TUI、デスクトップ、他OS、正式性能、統合配布と最終pushも継続する。[検証記録](../20261118-native-machine-connections/test-result.md)

ペイン内CLIの接続と現行runの認証を `20261118-native-pane-invocation` の全6基準で受け入れた。実PTYとsodactl、実Unix資格、期限・枠・停止後の回収、既存HTTP・ブリッジを独立環境で確認した。Rust706件と実起動2本が成功、独立最終レビュー0件。T8はエージェント報告・会話・作業先固定・Git・質問・予約・遠隔操作へ進む。T7残とT9〜T13、正式PSS/CPU比較・他OS・最終pushは引き続き上位計画で扱う。[検証記録](../20261118-native-pane-invocation/test-result.md)

Claude Code・Codexの会話報告を `20261118-native-agent-reports` の全6基準で受け入れた。実PTYのRust CLIから公式JSON入力を受け、現行runの報告を通常HTTPで参照できる。Rust718件と実起動2本、負対照6件、独立最終レビュー0件。T8では引き続きサブエージェント、作業先固定、メモ・会話、Git・質問・予約・遠隔操作を扱う。実アカウント、他OS、T7残・T9〜T13と正式資源比較は引き続き上位の対象。[検証記録](../20261118-native-agent-reports/test-result.md)


**Linux のサブエージェント報告を受け入れた。** Claude Codeの公式開始・終了フックを実行中のペインと親会話に結び付け、通常ログインのHTTPで現在の件数・種類・IDを参照できる。最大256件を保持して64件を返し、記録上限による件数不明を明示する。同じ会話の再開では保持し、別会話・明示停止・新runで以前の一覧は使えなくなる。配布用ビルド `f1c9c4c` でRust728件と実起動2本、負対照6件、独立最終レビューの残指摘0件。実アカウントのフック発火は未検証。サブエージェントの説明・入れ子・グラフと画面、作業先固定などT8の残りは継続する。[検証記録](../../../.aidev/works/20261118-native-subagent-reports/test-result.md)

**Linux の作業先固定を受け入れた。** 通常ログインで、実行中のClaude CodeまたはCodexの親会話に設定済みプロジェクトを固定し、照会と解除ができる。保存はrevisionで競合を検出する。実体が差し替わると同じinodeが再利用されても失効し、ファイルハンドルを提供しない領域では新規固定を拒否する。隔離した配布用ビルド `8f6ae34` でRust753件と実起動2本が成功し、独立最終レビューの残指摘は0件。作業メモ、遠隔作業先、利用画面とCLIの公開は後続とする。[利用手順](../../../docs/work-binding.md) [検証記録](../20261118-native-work-binding/test-result.md)

**Linux のプロジェクトGit履歴を受け入れた。** 通常ログインのHTTPから現行PJの履歴を最大150件取得できる。リポジトリ直下の空コミットと完全な枝・タグ名、部分PJの絞り込みを実Gitで確認した。子プロセスだけをLandlock ABI 3以上で制限し、共有オブジェクトを使うリポジトリは対象外とする。隔離した配布用ビルド `d82ec9f` でRust774件と実起動2本、負対照6件、独立最終レビューの残指摘0件。Git状態と差分、Vue・TUI表示、ブリッジ経由、対応外の構成は後続の範囲。[利用手順](../../../docs/workspace-git.md) [検証記録](../20261118-native-workspace-git-history/test-result.md)

**Linux の作業メモを受け入れた。** 通常ログインで現在の作業先に固定した親会話とペインに対し、メモを一覧・読取り・版付き保存できる。別ペインの領域は独立し、同じペインとPJを次の会話で再固定すれば引き続き読める。保存途中の残存物は私用の準備領域に留まり、再起動後の一覧と保存を妨げない。隔離した配布用 `f8227de` でRust793件と実起動2本、負対照4件、独立最終レビューの残指摘0件。画面とCLIへの公開、遠隔作業先と実アカウントでの確認は後続。[利用手順](../../../docs/work-memory.md) [検証記録](../20261118-native-work-memory/test-result.md)

**Linux のコミット差分を受け入れた。** 通常ログインのHTTPで、完全なコミットIDから現在のプロジェクト全体または単一ファイルの差分を取得できる。マージは記録された第一親と比較し、浅いクローンで必要な親が欠ける場合は定形エラーを返す。履歴と同じ2枠と8秒の期限で実Gitを使い、隔離した配布用 `3571a77` でRust799件と実起動2本、負対照5件、最終独立再レビューの残指摘0件を確認した。未コミット差分、Vue・TUI表示、ブリッジ経由のGitは後続。[利用手順](../../../docs/workspace-git.md) [検証記録](../20261118-native-workspace-git-commit-diff/test-result.md)

**Linux のGit変更一覧と未コミット差分を受け入れた。** 通常ログインで、現在のプロジェクトの変更一覧、ステージ済みと未ステージの差分、安全に読める単一未追跡ファイルを取得できる。子Gitの仮想アドレス空間は96MiB、CPU時間は3秒まで。履歴・コミット差分と同じ2枠と8秒の期限を使い、Gitの内容は取得前後で一致した。配布用 `011cefb` のRust851件・実起動2本、負対照4件と独立最終再レビュー0件を確認した。Vue・TUIへの接続と他OSは後続。[利用手順](../../../docs/workspace-git.md) [検証記録](../20261118-native-workspace-git-working-tree/test-result.md)

**Linux のペインの利用状況を受け入れた。** 通常ログインのHTTPで、Claude Codeは親と確認できたサブエージェントの記録分、Codexは記録にある累計と文脈の利用を返す。要求時のみ、同時2件・4秒・読取り4MiBまで。隔離した配布用 `38b6a58` でRust824件と実起動2本、負対照6件、最終独立再レビューの残指摘0件を確認した。画面・CLI、ほかのエージェント、会計とアカウントの枠は残る。[利用手順](../../../docs/agent-usage.md) [検証記録](../20261118-native-agent-usage/test-result.md)

**Linux の操作元への起動依頼を受け入れた。** 通常ログインで現行のペインとPJにClaude Code・Codexの依頼を作り、実WebSocketで一度だけ引受・拒否・結果を報告できる。引受画面の切断では進行中の物理照合を取り消し、再起動で台帳は空になる。配布用 `cbcceb4` のRust736件と実起動2本、負対照3件、最終独立再レビューの指摘0件。操作元でプロセスを起動する連携、SSH経由、拡張の `task.prompt` と画面はT7の続き。[利用手順](../../../docs/operator-requests.md) [検証記録](../20261119-native-operator-requests/test-result.md)

Linuxのペイン内質問を `20261119-native-pane-questions` の全5基準で受け入れた。実行中のペインの資格で実sodactlから質問し、登録済みの通常WebSocketで表示と回答を扱う。テキスト・単一選択・複数選択、競合、期限、枠の回収を確認した。配布用 `4cd7f89` のRust824件と実起動1本、負対照6件、独立最終再レビューの残指摘0件。Vueの描画、追加フォームとメディア、SSH中継は後続。[検証記録](../20261119-native-pane-questions/test-result.md)

このPCのVueの質問画面を `20261119-native-pane-questions-web` の全5基準で受け入れた。Linuxの実 `sodactl ask` と通常のWebSocket、テキスト・単一選択・複数選択、IME、他画面の競合、再接続、期限と撤回をブラウザーで照合した。配布用 `09f6129` のRust17件・Vue521件・Chromium5件、独立最終R2の残指摘0件。SSH先、追加フォーム・メディア、TUIの表示は後続。[検証記録](../20261119-native-pane-questions-web/test-result.md)

**Linuxの操作元から、引き受けた依頼で実PTYを起動する経路を受け入れた。** 実WebSocketで引き受けた同じ通常接続から、設定プロジェクトのClaude CodeまたはCodexを新しいタブで一度だけ起動する。配布用 `060b3ea` でRust809件と実起動1件、独立最終R3は指摘0件。T7の残りは拡張の依頼元、SSH中継と画面、`task.prompt`、専用デスクトップへの接続。 [検証記録](../20261119-native-operator-launch/test-result.md)

**ローカルVue端末のクリップボード画像を受け入れた。** LinuxでPNG・JPEG・GIF・WebPを保存し、現在の実PTYへパスを渡せる。元run・フォーカスの消失では保留を破棄し、非公開領域に保存、期限切れと異常終了時の準備を回収する。配布用 `67b345b` のRust12件・Vue525件・Chromium10件、最終独立R3は指摘0件。SSH先の画像、任意ファイル、端末内画像表示、スタンドアロンTUIの画像はT9・T13で続ける。 [検証記録](../20261119-native-terminal-clipboard-image/test-result.md)

**ローカルVueの複合質問を受け入れた。** 実ペインのsodactlで文面編集、並べ替え、表の行別選択を要求できる。実Chromiumと実CLIでIME、編集ID、キーボード・ドラッグ、フォーカス、10,000 Unicodeコードポイントの回答を確認した。隔離配布用7b1f967の558件と最終独立R2が通過。SSH先、画像・音・コード・成果物、条件分岐とTUIは後続。 [検証記録](../20261119-native-pane-question-structured/test-result.md)

**接続先側の拡張から操作元への起動依頼を受け入れた。** Bで動く実Rust・Node拡張は、承認されたアプリと現在の物理PJでClaude Code／Codexの依頼を登録できる。通常の認証と同じWSから一覧・拒否できる。Bの本文は最初の受理時に保持し、物理の失効は照合した旧依頼だけに適用する。隔離配布用05e1442でRust803件・Node65件、独立最終R5の指摘0件。AとのSSH受け渡し・承認と実起動、追加指示・画面はT7で続ける。 [検証記録](../20261119-native-extension-operator-requests/test-result.md)

**予約のRustコアを受け入れた。** 一回・間隔と手動実行、次の時刻の計算、実行の重複と4枠、登録128件・履歴500件、失敗と中断、厳密な保存文書と復元を検証した。配布用2c4986aの21件と最終独立R3の指摘0件。T8では状態領域・現在の認証・実PTYと子プロセス、T9/T13では操作画面を接続する。 [検証記録](../20261119-native-schedule-core/test-result.md)

**T7の別マシン向け起動依頼の通信契約を受け入れた。** 専用Open、対象の一覧・引受・照合、本文64 KiB、外側のフレームと本文サイズの境界が定まった。配布用 `a05c5df` のRust54件とコーデック実行6件、最終独立R2の指摘0件。実Bの所有とAの現在の遠隔接続を結線してから、Aの実起動・追加指示・画面の連携へ進む。 [検証記録](../20261119-native-machine-operator-protocol/test-result.md)

**T7の別マシン間の起動依頼の受け渡しを受け入れた。** Bの現行Actor・物理PJ・期限、Aの現在の接続と通常ログイン、専用チャネルの一覧・引受・照合を結線した。実OpenSSHと両SDK、配布用 `3b6ea6a` のRust851件・Node12件・実起動3本、`288e700` の応答喪失を含む再検証2件、最終独立R2の指摘0件。Aの明示承認・実PTY起動、作業用ツールと追加指示、利用者画面を続ける。 [検証記録](../20261119-native-machine-operator-relay/test-result.md)

**T7で、接続先の拡張が作った依頼を操作元で承認し実PTYを起動できるようにした。** 実OpenSSH、両SDK、64 KiBの保持本文、同時承認に対する単一起動、応答喪失後の再送防止、作業先が公開された場合の拒否、CLI不在、停止と通常シェルとしての復元を確認した。配布用 `c20014d` のRust865件・Node12件・実起動3本、`be008af` のVue137件・Chromium5件、最終製品 `3f68544` の対象Rust140件・実起動2本、独立最終再レビューの残指摘0件。Vueの承認画面、操作元から接続先で作業するツール、追加指示とデスクトップ連携を続ける。 [検証記録](../20261119-native-machine-operator-launch/test-result.md)

**T7のVueで、接続先の担当依頼を一覧し、操作元での明示承認と結果照会、実行したペインへの移動を接続した。** Bの回線更新とAの画面切断、応答喪失、101件目の受理、結果不明の保持、実行先と別の既定フォーカスを使ったブラウザー検証が通過。隔離配布用 `df3f4f8` のVue532件・Chromium2件、独立最終再レビューの指摘0件。Bの元の拡張への結果通知、追加指示、作業用ツール、デスクトップ連携を続ける。 [検証記録](../20261119-native-machine-operator-web/test-result.md)

**T7で、操作元の担当起動結果を接続先の拡張が取得できるようにした。** 成功・既知の失敗・不明が元の依頼へ一度反映される。配布用 `0f40a44` でRust871件、Node SDK13件、実プロセス3件。独立最終で見つかった切断後の内部起動先消失を直し、`a51ae67` の対象Rust29件、Node SDK13件、実OpenSSHで両SDKの成功・失敗と別Actor・重複・再接続・相互照会の拒否を確認した。独立再レビューの指摘0件。追加指示のB側受付、Aへの配信、Bの作業ツール、デスクトップ連携を続ける。 [検証記録](../20261119-native-machine-operator-result/test-result.md)

**T7で、別マシンの担当への追加指示を接続先Bで受け付ける。** 現行の元アプリ・拡張実行・Actor・物理PJと起動成功を照合し、64 KiBの本文を一件保持する。同名の明示再要求と照会は同じ受付を返す。隔離配布用 `0f8bb8b` のRust189件、Node SDK14件、実OpenSSH1件、独立再レビューの指摘0件。BからAへの引き渡し、Aの実入力と状態、Bの作業ツール、デスクトップ連携を続ける。 [検証記録](../20261119-native-machine-operator-prompt-queue/test-result.md)

**T7で、接続先Bから操作元Aへ追加指示を一度渡す専用経路を受け入れた。** 元のActor・引受・run・物理PJを照合し、受付時の64 KiBを一件引き渡す。重複は空、応答を読む前に切断して同じrealmを再開した接続は拒否。配布用 `9c642f7` のRust138件、Node SDK14件、実OpenSSHと通常ブリッジ各1件。修正 `79c8507` は対象Rust32件、Node SDK14件と実プロセス2件、独立再レビューの残指摘0件。現在のAの担当を確認した後の端末入力と結果、Bの作業ツール、デスクトップ連携を続ける。 [検証記録](../20261119-native-machine-operator-prompt-transfer/test-result.md)

**T7で、接続先Bが追加指示の結果を一度受け付け、元のRust・Node拡張へ返す経路を受け入れた。** 実OpenSSHで `sent`・`failed`・未確定切断の `unknown`、応答喪失後の照会と再送拒否を確認。配布用 `40f75cc` のRust44件・Node SDK14件・実接続2件、独立最終R4指摘0件。元PJを差し替えると履歴が失効し、物理照合の遅延で他の操作を長時間止めない。操作元Aで現行の担当へ実際に入力し、その結果をこの経路へ送る実装は後続。 [検証](../20261119-native-machine-operator-prompt-completion/test-result.md)

**T7で、操作元Aの現行ペインと会話の入力待機を報告する経路を受け入れた。** Claude Codeの待機と、Claude Code・Codexの入力送信による撤回を現行runに結び付ける。手入力の受理・会話の更新・停止・15秒の期限で古い待機は失効する。配布用 `825463d` のRust97件、実PTY・sodactl・ローカルソケットと通常ブリッジの実検証、最終独立指摘0件。実エンジンでのフック発火と、この根拠を使った自動入力は後続。 [検証](../20261119-native-agent-input-readiness/test-result.md)

**T7のA側入力が使う、期限付きのPTY書込み受領値を受け入れた。** 実PTYで全量、部分、未書込み、期限と通常入力の順序を確認した。配布用 `0ebd1cf` のRust45件と実Linux PTYスモーク、独立最終R2指摘0件。結果はカーネルが受けたバイト数の記録であり、現在の担当へ指示を送る経路は後続で結線する。 [検証](../20261119-native-pty-input-receipt/test-result.md)

**T7で、接続先Bから操作元Aの現在のClaude Codeの担当に一件の追加指示を送る経路を受け入れた。** 実OpenSSHと実PTY、実sodactl、Rust・Node.js SDKで64KiBの本文を保持し、同じ待機の案内を各一度だけ入力し、Bへの結果と停止時回収を確認した。配布用 `fa82417` のRust 100件・Node.js SDK 14件・結合3種と、最終独立再レビュー指摘0件。実Claude Codeの通知発火、Codex、長時間・連続指示、B側ワークスペース操作の残りとデスクトップ連携は続ける。 [検証記録](../20261119-native-machine-operator-prompt-input/test-result.md)

**T7で、同じ起動担当への連続追加指示を受け入れた。** Bは現行本文一件と確定を含む最大16受付を保持する。Aは前件の確定応答を確認し、次の待機で入力する。両SDKの実OpenSSHで二件ずつ受け付け、実PTYに順に一回ずつ入力し、二つのrunの並行停止で4ファイルを回収した。配布用 `4a54662` のRust 65件・Node.js SDK 14件・結合3種、最終独立再レビュー指摘0件。長時間待機、実Claudeの通知発火、Codex、B側の作業ツール、デスクトップ連携は続ける。 [検証記録](../20261119-native-machine-operator-sequential-prompts/test-result.md)

**T7で、操作元Aの担当から接続先Bのファイルを読む経路を受け入れた。** 起動確定した同じペインのRust CLIが、元のログイン・物理回線・Bの元アプリと物理PJに結び付く。両SDKから起動した4つの実PTYで、Aに同名のファイルを置いた場合にも実OpenSSH経由でBの64 KiBだけを返した。run・アプリの終了、PJの差し替え、回線停止を拒否した。配布用コミット `b45cba1` でRust 105件・Node.js SDK 14件・実結合4種、最終独立再レビュー指摘0件。ディレクトリ一覧、検索、更新などの作業ツール、長時間待機、Codexの追加指示、デスクトップ連携を続ける。 [利用手順](../../../docs/operator-requests.md#接続先のプロジェクトのファイルを読む) [検証記録](../20261119-native-machine-operator-project-read/test-result.md)

**T7で、操作元Aの担当から接続先Bのディレクトリを一覧する経路を受け入れた。** 既存のファイル読み取りと同じ権限・期限・同時処理枠を使い、Bの固定した物理PJからルートとサブディレクトリを一覧する。実OpenSSHでRustとNode.jsの拡張から起動した4ペインの一覧8件と本文4件、同時枠の拒否、元PJの途中失効を確認した。配布用コミット `4c36bc5` でRust 110件、Node.js SDK 14件、実結合4種、最終独立再レビュー指摘0件。接続先の検索を次に進める。 [利用手順](../../../docs/operator-requests.md#接続先のディレクトリを一覧する) [検証記録](../20261119-native-machine-operator-project-list/test-result.md)

**T7で、操作元Aの担当が接続先Bの固定プロジェクトを名前と本文で検索できる。** 読み取り・一覧と同じ認証、期限、同時枠を使う。子の初回照合と列挙・項目検査・本文を同じFDに結び付け、観測した失効で部分結果を破棄する。配布用コミット `5e5dfaf` でRust 149件、Node.js SDK 14件、実結合4種が通過。OpenSSHと4つの実PTYで名前・本文8件、打ち切り4件、Aの同一相対位置にある別内容の除外を確認した。独立最終R3は指摘0件。接続先の既存ファイルを更新する保存基盤と操作を続ける。 [利用手順](../../../docs/operator-requests.md) [検証記録](../20261119-native-machine-operator-project-search/test-result.md)

**T7で、接続先編集の保存基盤を受け入れた。** 読み取った物理PJとファイルの版を固定し、同じ親FDで照合と置換を行う。保存準備後の差し替えや、最終版照合が期限を使い切った場合に書き換えを拒否する。置換開始後は実際の効果と後処理を追跡する。配布用コミット `890aab1` のRust 121件、Chromium 24件、実HTTP結合1件が成功。独立最終再レビューの必須・推奨指摘は解消した。Bの編集票・保存受付とAの実行内CLIの結線を進める。 [検証記録](../20261119-native-fixed-project-file-save/test-result.md)

**T7で、接続先Bの既存ファイル編集を受け入れた。** 現行の依頼と固定PJに結び付いた票で最大512 KiBを読み書きし、通常Webと物理保存枠を共有する。管理パスへの票発行と保存を拒否する。保存受付後に個別チャネルが切れても、別チャネルで進行中と終結の状態を照会でき、結果が不明な場合も同じ票を保存し直さない。配布用コミット `d0a1f97` でRust延べ152件、Node.js SDK 14件、実プロセス結合4種が通過。最終独立R3の指摘は0件。操作元Aの実行内ソケットとCLIの結線は後続作業で進める。 [検証記録](../20261119-native-machine-operator-project-edit-b/test-result.md)

**T7で、操作元Aの担当ペインから接続先Bのファイル編集を受け入れた。** 同梱の `sodactl work file` で編集用読取り、版付き保存、結果照会を行う。RustとNode.jsから起動した4つの実PTYの最大512 KiBをシステムOpenSSHで読み書きし、Aの同名ファイルを変更しなかった。未送信の拒否と送信後の結果不明を区別し、開設中に回線が途切れたときも物理回収まで枠を保持する。配布用コミット `c2a683d` でRust延べ242件、Node.js SDK 14件、実プロセス結合4種が通過。最終独立R3の指摘は0件。次に固定プロジェクトのGit状態取得を進める。 [利用手順](../../../docs/operator-requests.md#接続先の既存ファイルを編集する) [検証記録](../20261119-native-machine-operator-project-edit-a/test-result.md)

**T7で、接続先Bの固定プロジェクトのGit状態取得を受け入れた。** 現行の担当を認可する端末専用チャネルから、ステージ済み・作業ツリー・未追跡の変更を元プロジェクトの相対パスで取得できる。既存Gitと処理枠を共有し、Git処理中の元プロジェクト差し替えや、公開前のGitメタデータ差し替えを拒否する。隔離した配布用コミット `9a9f097` でRust延べ213件、Node.js SDK 14件、実プロセス結合6種が通過。最終独立レビューの残指摘は0件。次にAの担当ペインと同梱CLIへ結線する。 [検証記録](../20261119-native-machine-operator-project-git-status-b/test-result.md)

**T7で、操作元Aの担当ペインから接続先BのGit状態取得を受け入れた。** 同梱の `sodactl work git status` で固定PJのステージ済み・未ステージ・未追跡の変更を一件のJSONで読める。RustとNode.jsが依頼した4つの実PTYで別のAのGit状態とBの固定範囲外を除いた。接続先のファイル操作と同じ二件枠を使い、開設失敗や切断の後も物理回収まで枠を保持する。配布用コミット `e293ed3` でRust延べ204件、Node.js SDK 14件、実プロセス結合6種が通過し、独立再レビューの残指摘0件。次に未コミット差分を進める。 [利用手順](../../../docs/operator-requests.md#接続先のgit状態を確認する) [検証記録](../20261120-native-machine-operator-project-git-status-a/test-result.md)

**T7で、接続先Bの固定プロジェクトの未コミット差分を受け入れた。** 現行端末Actorから、ステージ済み・未ステージの差分と指定ファイルの未追跡本文を読み取れる。固定ルートFDとGitの処理枠を共有する。コミット `7615192` の配布用検証でRust延べ207件、Node.js SDK 14件、実プロセス結合6種、修正後 `3b8b3e1` で実ブリッジ17件と差分経路の実OpenSSH試験が通過した。独立再レビューの残指摘は0件。担当ペインのCLIへの結線を続ける。 [検証記録](../20261120-native-machine-operator-project-git-worktree-diff-b/test-result.md)

**T7で、操作元Aの担当ペインから接続先Bの未コミット差分を取得できるようにした。** `sodactl work git diff` はステージ済み・未ステージの差分と、指定した未追跡テキストを取得する。配布用 `b4cc121` のRust 210件、Node.js SDK 14件、実プロセス結合6種が通過した。修正 `39544ae` でRust 5件、実OpenSSHの4つの実PTYで差分取得24件を確認した。引数がオプションと紛らわしい場合は拒否し、対応するファイル名は明示できる。独立R2は必須・推奨0件。次にBの固定プロジェクトの履歴を進める。 [利用手順](../../../docs/operator-requests.md#接続先の未コミット差分を確認する) [検証記録](../20261120-native-machine-operator-project-git-worktree-diff-a/test-result.md)

**T7で、接続先Bの固定プロジェクトのGit履歴を受け入れた。** 元の依頼に対応する端末Actorから、通常Gitと同じ履歴を固定範囲から最大150件返す。隣接コミットを除き、該当する151件目で打ち切りを示す。リポジトリの実体または不存在と固定PJを公開前に再照合する。配布用 `1379a48` でRust延べ221件、Node.js SDK 14件、実プロセス結合6種が通過した。実OpenSSHを通した両SDKの履歴と通常履歴が一致し、独立最終レビューは指摘0件。次に操作元Aの担当ペインへ結線する。 [検証記録](../20261120-native-machine-operator-project-git-history-b/test-result.md)

**T7で、操作元Aの担当ペインから接続先BのGit履歴を取得できるようにした。** `sodactl work git history` が固定範囲の履歴を最大150件、一件のJSONで返す。承認画面を閉じても現行ログインで取得でき、ログアウト後は同じペインでも拒否する。配布用 `e4e9fa0` でRust延べ224件、Node.js SDK 14件、実プロセス結合6種が通過した。実OpenSSHと両SDKの4つの実PTYで8回取得し、別ディレクトリでもBの通常Gitと一致した。AのローカルとBの隣接コミットを除き、既存の差分24件を確認した。独立最終レビューは指摘0件。次に固定範囲のコミット差分を進める。 [利用手順](../../../docs/operator-requests.md#接続先のgit履歴を確認する) [検証記録](../20261120-native-machine-operator-project-git-history-a/test-result.md)

**T7で、接続先Bの固定プロジェクトのコミット差分を受け入れた。** 端末専用の経路は、同じ固定範囲の現行履歴150件から選んだ完全IDを、実際の第一親か空ツリーと比較する。範囲外の既知IDと未知IDは同じ結果とし、対象内の空差分と区別する。配布用 `66e7552` のRust延べ231件、Node.js SDK 14件、実プロセス結合6種が通過した。両SDKでの実OpenSSHの通常差分との照合、物理回収と公開前の再検証を確認し、独立最終レビューは指摘0件。次に同梱CLIへ結線する。 [検証記録](../20261120-native-machine-operator-project-git-commit-diff-b/test-result.md)

**T7で、操作元Aの担当ペインから接続先Bのコミット差分を取得できるようにした。** `sodactl work git show COMMIT [--path FILE]` は固定範囲の現行履歴150件に載った完全IDを使う。実OpenSSHと両SDKの4つの実PTYで全体・変更のある一件・空差分など16件が通常Bと一致した。AのID、範囲外、未知のIDは同じ結果となり、Bの隣接変更は含まれなかった。配布用 `75a75da` でRust延べ234件、Node.js SDK 14件、実プロセス結合6種が通過し、独立最終レビューは指摘0件。接続先のGit状態・履歴・未コミット差分・コミット差分が揃った。次はBの非対話コマンドとプロセスの所有・回収を進める。 [利用手順](../../../docs/operator-requests.md#接続先のコミット差分を確認する) [検証記録](../20261120-native-machine-operator-project-git-commit-diff-a/test-result.md)

**T7で、接続先BのLinux非対話コマンド実行基盤を受け入れた。** 固定した実体の作業位置でシェルを起動し、標準出力と標準エラーを各64 KiBまで保持する。物理回収まで枠を保持し、直接起動した子が別グループに移った場合も回収する。配布用 `585845b` でRust70件、実サーバーのGitとファイルの起動確認が通過し、最終独立再レビューの必須・推奨指摘は0件。次にBの端末専用経路へ開始・状態照会・停止を結線する。 [検証記録](../20261120-native-machine-operator-project-exec-core/test-result.md)

**T7で、接続先Bの非対話コマンドの開始・照会・停止を受け入れた。** 端末専用チャネルで固定PJと現行の元依頼を照合し、同じ実行IDの開始は一度だけ受理する。両SDKの実OpenSSHで個別応答を失った後の照会、時間切れと明示停止、実回線切断時に両方の子が回収されることを確認した。配布用 `716930b` のRust118件・Node.js SDK14件・実プロセス5種、元依頼期限の追加検証 `d41ac72` のRust8件・実OpenSSH1種が通過し、独立再レビューは指摘0件。操作元Aの担当ペインと同梱CLIへ結線を続ける。 [検証記録](../20261120-native-machine-operator-project-exec-b/test-result.md)

**T7で、操作元Aの担当ペインから接続先Bで非対話コマンドを実行するCLIを受け入れた。** `sodactl work exec` は固定PJで開始し、同じ実行IDと入力の照合で状態取得や停止を行う。Rust・Node.js両SDKの実OpenSSHと4ペインで、両出力、期限・停止・切断による回収、応答喪失後の一回限りの副作用を確認した。配布用 `0a64428` のRust283件・Node.js SDK14件・実プロセス5種、最終修正 `af6a8d4` のRust6件・実OpenSSH 2種が通過した。独立再レビューは指摘0件。MCPへの公開とエンジンからの接続を続ける。 [検証記録](../20261120-native-machine-operator-project-exec-a/test-result.md)

**T7で、同梱stdio MCPから固定PJの実行を受け入れた。** 担当ペインの `sodactl work mcp` は `remote_work` で開始・照会・停止を扱い、既存CLIと同じペイン・保持ログイン・SSH経路を使う。両SDKの4実PTYで、stdout喪失後の照会と正常終了、副作用一回、明示停止と切断による物理回収を確認した。配布用 `bdcb532` のRust91件・Node.js SDK14件・実OpenSSH3種、最終修正 `773ab94` のRust6件・実OpenSSH1種が通過し、独立再レビューは指摘0件。ファイル・スキル・メモの公開と実エンジンへの登録を続ける。 [検証記録](../20261120-native-machine-operator-project-exec-mcp/test-result.md)

**T7で、同梱stdio MCPから固定PJの本文・一覧・検索を受け入れた。** RustとNode.js両SDKの実PTYで、Aの同名データとBの隣接プロジェクトを除き、CLIと同じBの結果を返した。保持ログインの失効でBの本文と拒否応答をともに止め、元のMCP IDにローカルの失効結果だけを返す。配布用コミット 1f20374 のRust101件・Node.js SDK14件・実OpenSSH3シナリオ、7de6b9e の公開競合4件が通過。独立再レビューの必須・推奨の残指摘は0件。次に実エンジンの起動時登録を進める。 [検証記録](../20261120-native-machine-operator-project-file-mcp/test-result.md)

**T7で、担当のCodex・Claude CodeへのMCP自動登録を受け入れた。** 同じ配置場所の実行可能な sodactl を使い、固定Bで使う remote_work の、その起動の登録名を初期指示でも案内する。両SDKと両エンジンの4実PTYでBの本文と一度だけの実行、切断後の同じPTYによる拒否を確認した。別のMCPも同名ツールを公開する場合に、両実エンジンが今回の登録を区別できる。配布用 9f9344b のRust193件・Node.js SDK14件・実OpenSSH4種・両実エンジン・Chromium1件、修正後 2900789 のRust14件・両実エンジン・実OpenSSH1種が通過。独立再レビューの残指摘は0件。次に既存CLIと同じ固定GitをMCPに公開する。 [利用手順](../../../docs/operator-requests.md#担当ペインのmcpから実行する) [検証記録](../20261120-native-machine-operator-engine-mcp/test-result.md)

**T7で、担当MCPから固定BのGit状態・履歴・未コミット差分・コミット差分を受け入れた。** CLIの入力型・固定先・応答を共用し、各書き込み中に現在の保持ログイン・物理回線・runを確認する。RustとNode.js両SDKの4実PTYで、Aのプロジェクトルートと実作業ディレクトリ、Bの隣接変更を除き、通常B・CLI・MCPを照合した。配布用 fb8e5e2 でRust110件・Node.js SDK14件・実OpenSSH3種と両実エンジンの検出が通過し、最終独立レビューの指摘は0件。次に既存ファイルの版付き編集をMCPへ公開する。 [検証記録](../20261120-native-machine-operator-project-git-mcp/test-result.md)

**T7で、担当MCPの固定Bに既存ファイルの版付き編集を追加した。** CLIと同じ票、版、同時処理枠を使う。Rust・Node.js両SDKの4実PTYで512 KiBの保存と再読取り、1バイト超過、Aの二つの同名ファイル、別担当・通常ペイン・旧実PTYを確認した。Bが保存した後の応答喪失では同じ票で結果を照会でき、自動再送と追加の保存効果はなかった。配布用96fee69でRust125件・Node.js SDK14件・実OpenSSH3シナリオ・実エンジン2件、最終の68965efで入力終端のRust20件と実stdio6ケースが通過。独立最終R3の残指摘は0件。規約・スキル、作業メモ、実エンジン入力とデスクトップ連携を続ける。 [検証記録](../20261120-native-machine-operator-project-edit-mcp/test-result.md)

**T7で、CLIと担当MCPから固定Bの規約・スキル・付属資料を参照できるようにした。** 両SDKと実OpenSSHの4実PTYで、Aのルートとcwd、Bの親・隣接・HOMEに異なる規約やスキルを置き、固定Bの本文と版を両入口で照合した。Aは同じ担当の一覧と読取りを公開完了まで順序付け、Bはエンコード後の最終認可とI/Oの確認でカタログを更新する。配布用 `deb1065` はRust284件・Node.js SDK14件・実OpenSSH4シナリオ・実エンジンのツール検出2件、修正 `a7fb4cd` はRust38件・実OpenSSHと4実PTYが通過。最終独立再レビューの残指摘は0件。作業メモ、実エンジンの対話入力、デスクトップ連携を続ける。 [検証記録](../20261120-native-machine-operator-project-skill-mcp/test-result.md)

**T7で、担当MCPから固定Bの作業メモを受け入れた。** 接続先の元ペインで保存領域を固定し、通常の作業メモと同じ版・サイズ・保存処理を使う。両SDKの実OpenSSHで新規保存と更新の競合を発生させ、別接続の読み取りでBの物理I/O二枠が同時に占有されたことを確認した。領域の差し替えとリンクを拒否し、返信が失われたときは再送せずに読み戻す。メモの受入で詳細67件のうち38件が受入済み。 [検証](../20261120-native-machine-operator-project-memory-mcp/test-result.md)

**T7で、Claude CodeとCodexの初回指示、Claude Codeの待機通知中の追加指示を受け入れた。** RustとNode.js両SDKの4つの実runで、現在のMCP登録と初回指示をモデル入力で照合した。Claude Codeの2件は、公式フックの後に次のモデル入力も受け取った。入力の形式はTypeScript版の現行ペーストモードと1秒後のEnterを参照した。手入力の受付時は古い待機での確定を防ぐ。長時間待機とCodexの自動追加入力を検証に残すため、T7.13と総数38/67は部分受入のままとする。 [検証](../20261120-native-machine-operator-real-initial/test-result.md)

**T7で、現行の実Claude Code・Codexの空の入力欄を通常の担当観測で識別できるようにした。** 両SDKの4実runで、公式報告が無いときの画面由来のIdleと手入力後の非Idleを確認した。待機中に指示を送る認可は既存の条件で引き続き判断する。長時間待機の指示とCodexの自動追加入力はT7.13に残る。 [検証](../20261120-native-machine-operator-live-ready-screen/test-result.md)

**T7で、Claude Codeが長く待機した後の追加入力を受け入れた。** RustとNode.jsの両SDKで、公式通知を確認して17秒以上経った同じ会話に、元の指示IDの入力が一回ずつ届いた。前面と実行ファイル、空欄、認可を実書き込みに結びつけた。T7.13はCodexの公式Stopからの追加入力を待っている。 [検証](../20261120-native-machine-operator-deferred-claude/test-result.md)

**T7.13の実モデル経路を受け入れた。** 配布ビルドでCodexの信頼済み公式StopとClaude Codeの短時間・長時間待機を両SDKから確認した。計39/67項目を受入済みとした。T7.14はデスクトップ連携を待つ。 [検証](../20261120-native-machine-operator-codex-stop/test-result.md)

**T8.14で予約コマンドのサーバー運転を受け入れた。** 固定TypeScript版の開始記録、作業先選択、同時4件、履歴と再起動を参照し、Rust予約コアと子グループの所有を接続した。配布ビルドの予約コア21件・サーバー17件、現行APIと実シェルの停止・再起動が成功した。T8.14はエージェント指示を残すため部分受入、総数は39/67。 [検証](../20261120-native-schedule-command-runtime/test-result.md)

**T8.14のエージェント指示を受け入れた。** 現行の予約APIから実Claude CodeとCodexの元の会話に手動・自動とも一回配送した。保存前と失敗時は実端末へ書かず、本文後の停止は配送不明に残す。再起動で同じ実行IDを中断にし、次の予定を新しいIDで配送した。受入済みは40/67項目。 [検証](../20261120-native-schedule-agent-runtime/test-result.md)

**T8.19のペイン表示を受け入れた。** 実CLIの作成と操作待機、画面の再接続、同名の作者境界、表示版、スクリプト許可、元runの終端を配布版で確認した。受入済みは41/67項目（61.2%）。 [検証](../20261120-native-pane-display/test-result.md)

**T8.20のSSH経由の質問と回答を受け入れた。** AとBの質問を分離し、約30KiBの回答、上限超過、元の保留の復元、資格失効、確定結果の一回性を確認した。受入済みは42/67項目（62.7%）。 [検証](../20261120-native-remote-pane-questions/test-result.md)

**T8.12の条件・添付・成果物付き質問を受け入れた。** 固定TypeScript版の条件評価と表示の扱いを参照し、実CLI、ローカルと実SSHのChromium、配布版Rustで検証した。受入済みは43/67項目（64.2%）。 [検証](../20261120-native-pane-question-rich-content/test-result.md)

**T8.07の現在の会話の読取りを受け入れた。** 固定TypeScript版の抽出規則を使い、Rustの現行WSと隔離実OpenSSHで現在の本文と失効を検証した。当時の完了は全体43/67項目（64.2%）。 [検証](../20261120-native-agent-conversation/test-result.md)

**T8.07の過去履歴の検索と再開を受け入れた。** Claude CodeとCodexの検索、実PTYでの設定済みPJと固定argv、旧記録の差し替え・SSH切断による拒否を確認した。配布候補 `a21af129` のサーバーテスト939件・runtime結合7件、修正候補 `e4426de9` の実OpenSSH両経路と、見出し修正 `f20cab12` の別作業ツリーの確認、最終独立レビューR2の残指摘0件を記録した。別作業先への会話転送が残るため部分受入。全体43/67項目（64.2%）。 [検証](../20261120-native-agent-session-history/test-result.md)

**T8.07の会話の書き出しを受け入れた。** 固定TypeScript版の完結行の抽出と検証を、Linuxの匿名FDとRustの実I/Oの枠に結んだ。通常Aと実SSHのBからClaude Code・Codexの本文を64KiBの片で復元し、両端のSHA-256と旧接続への拒否を確認した。最初の配布候補のサーバー953件・結合7件、修正候補 `1b1dd35e` の外部releaseの記録40件・転送14件と実OpenSSH、独立最終R2残指摘0件を記録した。転送先での受取り・保存・標準履歴登録とCLIを続ける。全体43/67項目（64.2%）。 [検証](../20261120-native-agent-session-export/test-result.md)

**T8.07の会話の受取りとPJ保存を受け入れた。** 固定TypeScript版の記録検査と保存先を参照し、通常WSと実OpenSSHでAのClaude Code・Codexの原文をBの指定PJに保存した。受付前のB物理切断とPJ差し替えで未公開、公開後の応答喪失では固定受領先から確認できることを検証した。配布候補 `b2f421c3` のサーバー972件・結合7件、最終候補 `bf6aa43f` の転送・WS・中継・質問28件と実SSH、独立最終R2の残指摘0件を記録した。標準履歴への登録・CLIが残り、全体43/67項目（64.2%）。 [検証](../20261121-native-agent-session-import/test-result.md)

**T8.07の標準履歴への登録を受け入れた。** 固定TypeScript版のエンジン別パス・cwd・案内付き引数を参照し、両エンジンを設定済みPJの標準履歴へ非上書きで登録した。受領アーカイブを残し、実OpenSSHの切断前後、PJの変更、後続の別操作での実PTY再開を確かめた。最終候補 `e07c94bb` は別作業ツリーで対象345件と起動確認8本、最終独立レビューR3の残指摘0件。送受をまとめるCLIが残り、全体43/67項目（64.2%）。 [検証](../20261121-native-agent-session-install/test-result.md)

**T8.07の会話引き継ぎを受け入れた。** 配布版の `sodactl work handoff` が、実OpenSSHで両エンジンの原文とClaudeのメモを同じBのPJに保存・登録した。途中変更では追加送信や別PJへの登録を防ぎ、応答喪失時は確認済みの効果と受領IDを出す。最初の配布候補 `80f06d8c` は対象280件と起動確認11本、最終候補 `8e700e27` は対象40件と起動確認8本、最終独立レビューR2の残指摘は0件。全体44/67項目（65.7%）。 [検証](../20261121-native-agent-session-transfer-cli/test-result.md)

**T8.15のペインCLI起動と同じ表示先の複数表示を受け入れた。** 実PTY、配布Vue、Chromium、OpenSSHでCLIと受理の依頼UUIDを照合した。個別の閉鎖とCLI切断の競合も調べ、同一の他表示・共有ヘルパー・Aの端末が継続する。最終候補 `e4de3b6f` は外部releaseの753件と起動確認7本、最終独立レビューR2の残指摘0件。ヘルパー自動起動は次の作業に残り、全体は44/67項目（65.7%）。 [検証](../20261121-native-web-preview-pane-open/test-result.md)

**T8.15の手動・自動共用Rustヘルパーを受け入れた。** 固定TypeScript版と同様に、手動CLIとRustからの直接呼出しが同じゲートウェイを使う。直接呼出し元の停止と管理切断で上流TCP、ループバック待受を閉じる。暫定・閉鎖中の待受も終了を待つ。最終候補 `0571e32e` は外部releaseのRust試験206実行と実Chromium/OpenSSHの2シナリオ、起動確認5本が成功。独立最終再レビューの残指摘0件。サーバーからの管理接続と自動起動が残り、全体は44/67項目（65.7%）。 [検証](../20261121-native-web-preview-managed-core/test-result.md)

**T8.15のサーバー内の認証済み管理接続を受け入れた。** 同じログインの現行操作WSが許可した表示先で、共用ヘルパーへ接続する。上流で実SSEとアプリWSを流し、切断・ログアウト・run終了・サーバー停止を別々に検証した。隔離試験で子プロセス、PTY、認証ファイル、TCP管理待受の増加は0件。転送用待受は1件。候補 `54a6bff8` は外部releaseのRust試験227実行と実Chromium/OpenSSH、起動確認4本が成功。最終独立レビューの残指摘は0件。全体は44/67項目（65.7%）。 [検証](../20261121-native-web-preview-managed-local/test-result.md)

**T8.15のブラウザーPC確認を受け入れた。** 実Chromiumで許可親だけが証明を受け取り、Rustが一度だけ消費した。TCPの16枠、ヘッダー上限、期限と終了を実ソケットで確認し、IPv6リテラルの親は待受を発行する前に拒否した。候補 `96997c4b` は外部releaseのRust試験230実行と実Chromium・OpenSSH、起動確認3本が成功。最終独立再レビューの残指摘0件。全体は44/67項目（65.7%）。 [検証](../20261122-native-web-preview-loopback-proof/test-result.md)

**T8.17の配布Vueの通知操作を受け入れた。** 実PTYの待機IDから現在の通知と保存済み判断を同じ管理接続で表示する。旧購読、ワークスペース削除、実OpenSSHの切替、認証を保持した再接続を確認した。候補 `709cdaf2` は固定リリースの136件と起動確認3本が成功した。ワークスペース削除と旧購読の期限切れは両方の負対照を行い、最終独立再レビューR3の残指摘は0件。要約セッション・TUI・配信が残り、全体は44/67項目（65.7%）。 [検証](../20261122-native-notification-vue/test-result.md)

**T8.15のローカル管理WSでの開始・停止を受け入れた。** 通常の認証済みWSで、物理の同一PCか同じ表示先に束縛された一度限りの証明を使う。停止と表示許可取消が起動成功の最初のTCP書込みを抑止し、実上流のSSEとアプリWSを回収することを確認した。別接続のアプリと同じ既存PTYが維持された。候補 `df65e4c0` は固定リリース196件、配布版の実Chromium・OpenSSHと起動確認3本に成功。最終独立再レビューR2の残指摘は0件。Vueの画面導線と別機器での管理開始は後続で、全体は44/67項目（65.7%）。 [検証](../20261122-native-web-preview-controller-local/test-result.md)

**T8.17のネイティブ要約キャッシュを受け入れた。** Claude CodeとCodexの既存Readerで有界な差分を取得し、現行の会話・認証と照合して原子的に保存する。実ファイルと保存先を交換する回帰、呼出し元の取消と実読取りの回収、同じ会話だけの再起動後の再利用を確認した。候補 `3b4c7e76` は固定リリース104実行、既存会話の実OpenSSHと起動確認3本に成功。最終独立再レビューR2の残指摘は0件。専用モデルの起動、要約の画面と通知配信が残り、全体は44/67項目（65.7%）。 [検証](../20261122-native-summary-cache/test-result.md)

**T8.17の専用要約セッションを受け入れた。** Claude CodeとCodexの実CLIフィクスチャを通常管理WSから起動し、差分、明示再構築、専用IDの再開、発行世代の切替、失効の回収を確認した。固定候補 `24261bf0` は外部worktreeのリリース試験131実行、実OpenSSHと起動確認3本に成功。60秒を超える無通信からの完了も、同じ配布バイナリで確認した。独立再レビューR2の残指摘は0件。要約の画面と通知配信が残り、全体は44/67項目（65.7%）。 [検証](../20261122-native-summary-runner/test-result.md)

**T8.15のSSH先での管理ヘルパー起動を受け入れた。** 実OpenSSH・Chromiumで現行Bの選択、開始、転送と終了、再接続前の証明の拒否を確認した。A/Bの混在32枠の回収保留と再受付を、確認と起動の双方で検証した。固定候補 `28df0af2` は外部リリースのRust試験12件、管理と手動の実接続、スモーク4本に成功。最終独立再確認の残指摘は0件。Vueの画面導線が残り、全体は44/67項目（65.7%）。 [検証](../20261122-native-web-preview-controller-remote/test-result.md)

**T8.15の遠隔Webプレビューを受け入れた。** 配布Vue、実Chromium・OpenSSHでA/Bの実アプリを開き、二つのアプリで同じヘルパーIDを照合した。旧確認の拒否、操作元WSだけの交代、再試行と手動切替を確認した。固定候補 `5883592d` はクライアント100件と実ブラウザー4シナリオ、フォーカス修正候補 `0d318a3c` は外部リリースの起動確認3本に成功した。最終独立再レビューの残指摘は0件。全体45/67項目（67.2%）。 [検証](../20261122-native-web-preview-auto-vue/test-result.md)

**T8.17の配布Vueの会話要約を受け入れた。** 現行ペインのClaude CodeとCodexの報告、接続先のモデル候補、差分・再作成・中止をつないだ。実Chromium・OpenSSHで部分要約、旧キャッシュの遅着、切替での実子回収を確認し、修正候補 `10baf885` のクライアント107件と外部起動4本が通過した。最終独立再レビューの残指摘は0件。外部への通知配信とTUIが残り、全体は45/67項目（67.2%）。 [検証](../20261122-native-summary-vue/test-result.md)

**T8.17のWeb待機通知を受け入れた。** 実PTYの待機を画面内とOS通知へ届け、受け取る画面とブラウザー許可、二画面の共有判断、実OpenSSH切替と切断、上限8件、通知用の追加定期送信0件を確認した。旧runとズーム中の無効化で移動を拒否した。固定候補 `93765fbc` の実Chromium10件、Vue123件と外部スモーク4本が通過し、最終独立再レビューの残指摘は0件。TUIとデスクトップ通知は続けるため、全体は45/67項目（67.2%）。 [検証](../20261122-native-notification-web-delivery/test-result.md)

**T9.02のLinux端末表示を受け入れた。** 同じローカル実行を認証済み管理WSで読み、内外の実PTYでセル・カーソル・表示後のACK・終了後の復元を確認した。固定候補 `ff9467b6` のTUI11件・端末モデル4件と配布版の外部スモーク4本に成功し、最終独立再レビューの残指摘は0件。キー・IME・ペイン操作・再接続が残り、全体は45/67項目（67.2%）、部分受入7項目。 [検証](../20261122-native-tui-terminal-view/test-result.md)

**T9.02のLinux端末入力を受け入れた。** 同じ選択ペインのキー、UTF-8、テキスト貼り付けと終了、実行交代・切断・失効・期限切れでの保留破棄を内外の実PTYと通常管理WSで観測した。固定候補 `7c997401` のTUI38件と外部スモーク4本が通過し、最終独立再レビューの残指摘は0件。全体は45/67項目（67.2%）、部分受入7項目。 [検証](../20261122-native-tui-terminal-input/test-result.md)

**T9.02のLinux同一タブ内のペイン巡回を受け入れた。** 固定候補 `c80cc681` のTUI単体40件、端末配信14件、配布バイナリを使った実PTYの閲覧・入力・巡回3本が合格した。初回投影の管理WS確認中に対象を再起動しても旧画面や入力は出ず、元の同じrunへ復帰した。最終独立レビューの残指摘は0件。全体は45/67項目（67.2%）、部分受入7項目。 [検証](../20261122-native-tui-pane-cycle/test-result.md)

**T9.03のローカルLinux X11画像貼り付けを受け入れた。** 固定候補 `d18fe6ee` のTUI単体46件・端末配信14件・配布バイナリの実PTY4本が合格した。隔離したXvfbの実データと、描画停止中の期限、応答保留中の実行交代・ログアウトを観測した。最終独立レビューの残指摘は0件。全体は45/67項目（67.2%）、部分受入は8項目。 [検証](../20261122-native-tui-clipboard-x11/test-result.md)

**T9.03のローカルLinux Wayland画像貼り付けを受け入れた。** SwayとXvfbに登録した実画像、管理HTTPとWS、外側・内側PTYの入力順と復元を確認した。TUI単体47件、端末配信14件、実PTY5本が合格し、最終候補 `87048a96` でWaylandとX11を再検証した。最終独立レビューの残指摘は0件、全体は45/67項目（67.2%）、部分受入8項目。 [検証](../20261122-native-tui-clipboard-wayland/test-result.md)

**T10.04のLinuxのPython音声合成を受け入れた。** 固定Pythonを変更せず、Rustの所有するワーカーを通して実CORE 0.17.1が生成した24 kHzのWAVをCLIから取得した。期限・Future破棄・SIGINT/SIGTERM・実子の退出保留・出力停止を検証した。固定候補 `b48e94f7` は17件の検証が合格し、最終独立レビューの残指摘は0件。全体は45/67項目（67.2%）、部分受入は9項目。 [検証](../20261122-native-voice-python-worker/test-result.md)

**T10.04のLinuxの音声再生と停止を受け入れた。** 既存Pythonが実COREで生成した音声をRust CLIからALSAへ再生し、PCM 45,056バイトを隔離して照合した。SIGINT・SIGTERM・期限・出力異常で所有プロセスを回収し、次の再生を確認した。固定候補 `c6e6635d` は15件と外部起動確認3コマンドが成功し、最終独立レビューの残指摘は0件。全体は45/67項目（67.2%）、部分受入9項目。 [検証](../20261122-native-voice-alsa-playback/test-result.md)

**T10.01・T8.17のLinuxネイティブ待機通知を受け入れた。** GTKの通知ウィンドウで実PTYの待機・解消・run交代・切断・認証失効・終了を観測した。固定候補 `39591350` は72件と外部起動確認6コマンドが成功し、最終独立再レビューの残指摘は0件。全体は45/67項目（67.2%）、部分受入10項目。 [検証](../20261122-native-desktop-notice-window/test-result.md)

**T10.01・T8.17のデスクトップ通知への共有判断を受け入れた。** 実Chromiumの配布Vueから行った先送り・対応済みをGTKの画面で確認した。旧runの判断と新しい待機、初回の片方だけが届いた状態、再接続を実環境で観測した。固定候補 `2fadce11` は20件と外部起動確認3コマンドが成功し、最終独立再レビューの残指摘は0件。全体は45/67項目（67.2%）、部分受入10項目。 [検証](../20261122-native-desktop-notice-decisions/test-result.md)

**T10.02のLinuxの独立WebViewを受け入れた。** Wry/WebKitGTKで配布Vueの通常ログイン・実PTY入力を観測し、閉じた窓の描画子・ネットワーク子・管理WSの終了と別接続の継続を確認した。固定候補 `f0e395ef` は21件と外部起動確認4コマンドが成功し、最終独立再レビューの残指摘は0件。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261122-native-desktop-gtk-webview/test-result.md)

**T10.02のLinux X11画像貼り付けを受け入れた。** 実WebKitからPNG・JPEG・GIF・WebPと16 MiBちょうどの画像を保存し、同じ実行へのパスを確認した。失効後の生画像イベントを修正前で再現し、修正版で消えることを確認した。固定候補 `f3d3e000` は外部起動6本と独立再レビューを通過した。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261122-native-webview-clipboard-x11/test-result.md)

**T10.02のLinuxエージェント専用窓を受け入れた。** 固定した一つの実行に通常キーと画像を届ける窓を作った。認証の失効、管理WSの交代、異なる対象、実行交代と同一オリジン内の別文書移動を実WebKitで確認した。修正候補 `04753a1b` は129件・外部起動確認4本が合格、最終独立再レビューの残指摘は0件。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261122-native-desktop-agent-webview/test-result.md)

**T10.02のLinux X11の日本語IMEを受け入れた。** 実Fcitx5/MozcとWebKitで、変換中は入力も画像送信も抑え、確定した「日本」は一度だけ同じPTYに届いた。Mozcを有効にした直後の画像貼り付けはPNGと宛先を照合した。固定候補 `ee578e9d` は外部起動5本と独立再レビューに成功した。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261122-native-webview-japanese-ime/test-result.md)

**T10.02のSway単一座席でのWayland画像貼り付けを受け入れた。** 通常窓と専用窓、4形式と16 MiB、通常キーと同じPTYを照合した。座席が複数になった場合は画像を破棄した。修正版 `34223f6a` の外部起動6本と独立再レビューが合格した。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261122-native-webview-clipboard-wayland/test-result.md)

**T10.02の待機通知から専用窓を開く経路を受け入れた。** GTKの両分類から同じ実行を指定し、専用窓の独立ログイン、両窓の個別終了、同じPTYの継続を確認した。共有判断の発行順の競合と同梱窓の異常終了は修正前の失敗を再現した。固定候補 `d417b444` の外部起動5本と独立再レビューが合格した。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261122-native-desktop-notice-open/test-result.md)

**T10.01のLinuxネイティブ会話閲覧を受け入れた。** 実GTKで最新100件と手動更新、旧会話の応答を保留した切替、表示中のrun停止、接続交代と認証失効を確認した。固定修正版 `5f4b19e1` の外部起動3本が通過し、独立再レビューの残指摘は0件。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261122-native-desktop-conversation/test-result.md)

**T10.01のLinuxネイティブ接続先設定を受け入れた。** 二つの実サーバーで、設定を次の通知・会話に反映し、既存窓が元の接続を保つことを確認した。競合、失敗、閉鎖時の保存回収を隔離X11で観測した。固定候補 `4cbc2b5a` の外部起動4本が通り、独立再レビューの残指摘0件。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261122-native-desktop-connection-settings/test-result.md)

**T10.01のLinuxネイティブ立ち絵を受け入れた。** 固定TypeScriptと同じ3枚のPNGと製品アイコンのSVGをGTKに描画し、実X11で画素、縦横比、64〜512の選択、二つの窓の独立した終了を照合した。固定候補 `c98f50ed` の外部起動4本が通り、最終独立レビューの指摘0件。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261122-native-desktop-portrait/test-result.md)

**T9.02のLinux端末の再接続を受け入れた。** 閲覧と入力で初回の確定と描画・ACK後に同じ実行へ復帰した。待機中のキーを破棄し、認証失効・別run・期限・分割入力は端末を復元した。固定候補 `d626be14` のRust50件・再接続8シナリオと外部起動6本が通り、独立再レビューの残指摘0件。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261122-native-tui-reconnect/test-result.md)

**T9.02のLinux端末の日本語IMEを受け入れた。** 隔離X11のGTK VTEとFcitx5/Mozcで、候補の間はVTE・管理WS・実PTYの入力が増えず、Enterで「日本」が同じ実行に一度届いた。確定後の通常キーとTUI終了後のペイン継続も確認した。固定候補 `39bb12c3` の外部起動4本が通り、最終独立レビューの指摘0件。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261122-native-tui-japanese-ime/test-result.md)

**T9.02のLinux端末の複数ペイン表示を受け入れた。** 1・9・32ペインの実PTYを一つの管理WSで購読し、外側の分割と再描画、描画後ACK、変更後と終了後の同じ実行を確認した。最初の投影保留時に後続購読が出た問題を修正した。固定候補 `0fda2191` のRust54件と外部起動7本が通り、独立再レビューの残指摘0件。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261122-native-tui-tab-view/test-result.md)

**T9.02のLinux複数ペインの通常入力を受け入れた。** 一つの管理WSで1・9・32の本文を描画し、選択のrunへ通常キー・確定UTF-8・テキスト貼り付けを送った。18列の選択表示と他画面の配置変更が先に届いた場合の入力抑止を修正した。固定候補 `d2207edd` のRust57件・外部起動8コマンド、独立再レビューの残指摘0件。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261122-native-tui-tab-input/test-result.md)

**T9.03のLinux複数ペインでの画像貼り付けを受け入れた。** 実X11と単一座席Waylandで、選択runにPNGの保存パスが入力順どおり届いた。HTTPと切替キーの競合ではパスを破棄し、終了時に実取得プロセスを回収した。固定候補 `5197fbde` のRust58件と外部起動7コマンド、最終独立レビューの指摘0件。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261123-native-tui-tab-clipboard/test-result.md)

**T9.02のLinux複数ペインの選択カーソルを受け入れた。** 本文と実カーソルを選択と外側リサイズに追従させ、別ペインの更新後も位置を保った。実外側PTYの出力を止め、同じ投影の描画とACKを確認した。固定候補 `7941f11f` のRust60件と外部起動7本が通り、最終独立再レビューの残指摘は0件。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261123-native-tui-tab-cursor/test-result.md)

**T9.02のLinux複数ペインの再接続を受け入れた。** 閲覧・操作の1・9・32ペインで同じrunを新たに購読し、選択とカーソルを復帰した。最後の確定応答後に物理出力を止め、同じ投影のACKと打鍵の境界を観測した。固定製品のRust60件、外部起動9本、最新候補 `17023495` の外部2本が通過し、独立再レビューの残指摘は0件。全体45/67項目（67.2%）、部分受入11項目。 [検証](../20261123-native-tui-tab-reconnect/test-result.md)

**T9.02のLinux修飾キーを受け入れた。** 実XTermのmodifyOtherKeysと基本CSI uで、同じrunへControl・Alt・Shift、切替・終了・実PNG保存パスを届けた。最初の投影確定前の打鍵は破棄した。固定修正版 `3b78f6e1` のRust65件と外部起動9本が通り、最終独立再レビューの残指摘は0件。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261123-native-tui-extended-keys/test-result.md)

**T9.01・T9.02のLinuxローカル接続を受け入れた。** 実TCPを止めて描画、入力、ペイン切替、PNG貼り付けを確認した。別rootの記録と別カーネルUIDを拒否した。サーバー停止中にTUIを終了すると認証が残る問題を、元のUnix接続の切断で失効するメモリー内認証に修正した。固定候補 `a16f2fc4` のRust82件と外部起動9本が通り、最終独立再レビューの指摘0件。全体は45/67項目（67.2%）、部分受入11項目。 [手元の状態から接続](../20261123-native-tui-local-attach/test-result.md)

**T9.01・T9.02のLinux端末版の引数なし起動を受け入れた。** 二つの実TTYで一つのサーバーと一つのペインを共有し、初回トークンは一方にだけ届いた。後から同じrunへ接続し、再起動後は同じペインIDで新しいrunを開いた。保存したcwdが消えた場合も正常なペインを操作できた。固定候補 `0f37444c` のRust77件と外部起動8本が通り、最終独立再レビューの指摘0件。全体は45/67項目（67.2%）、部分受入11項目。 [引数なし起動](../20261123-native-tui-default-launch/test-result.md)

**T9.02のLinux端末版のタブ移動を受け入れた。** 実TTYで前後・番号・折り返しを使い、停止済みのタブからも移動できた。外側の描画を止めた間は入力を破棄し、最新の配置と全runが一致するときだけ新しいフォーカスを保存した。固定候補 `cbad2017` のRust76件と外部起動8本が通り、最終独立再レビューの指摘0件。全体は45/67項目（67.2%）、部分受入11項目。 [同じ作業先のタブ移動](../20261123-native-tui-tab-navigation/test-result.md)

**T9.02のLinux端末版のワークスペース選択を受け入れた。** 実TTYで表示済み番号とUUIDの対応、グループ順、停止済みの移動先、保存と再起動を照合した。出力更新中のサーバー停止と取り消しを再検証した。固定候補 `7d3344e9` のRust77件・実端末35観測・外部起動7本が通り、最終独立再レビューの残指摘は0件。全体は45/67項目（67.2%）、部分受入11項目。 [ワークスペース選択](../20261123-native-tui-workspace-navigation/test-result.md)

**T9.02のLinux端末版のペイン拡大・復帰を受け入れた。** 実TTYで選択runと元の分割を維持し、外側の描画を止めた間のキーと貼り付けを抑止した。古い配置・ズーム・runを拒否し、描画途中の対象削除とサーバー停止から外側端末へ戻った。固定候補 `4e04da90` のRust78件・実端末40観測・外部起動8本、独立最終レビューの指摘0件。全体は45/67項目（67.2%）、部分受入11項目。 [ペイン拡大・復帰](../20261123-native-tui-zoom/test-result.md)

**T9.02のLinux端末版の右・下へのペイン分割を受け入れた。** 実TTYで分割と拡大解除、新しいrunへの入力と元runの継続、固定cwdと保存cwd、描画途中の削除と起動失敗を確認した。固定候補 `b07ae6ff` のRust79件、実端末45観測、外部起動9本に成功し、独立最終レビューの指摘0件。全体は45/67項目（67.2%）、部分受入11項目。 [ペイン分割](../20261123-native-tui-pane-split/test-result.md)

**T9.02のLinux端末版の方向移動を受け入れた。** 実TTYで上下左右の対象、方向の端・拡大時の動作、選択の保存、描画中の入力抑止と別画面の変更保持を確認した。固定候補 `4a28cb4a` でRust81件・実端末51観測・外部起動10本に合格し、コンパイル条件の修正版 `40996fd8` は外部起動3本と独立再確認を通過した。全体は45/67項目（67.2%）、部分受入11項目。 [方向移動](../20261123-native-tui-direction-focus/test-result.md)

**T9.03・T8.17のLinux端末版の待機件数を受け入れた。** 実CLI報告と実TTYで待機、通常入力による解消、run停止、別作業先と新規接続、同じ入力先・カーソルを確認した。管理WSの追加接続と定期問い合わせは発生しない。固定候補 `eed0a514` のRust82件・実端末55観測・外部起動11本に成功し、独立最終レビューの指摘0件。全体は45/67項目（67.2%）、部分受入11項目。 [TUI待機件数](../20261123-native-tui-waiting-notices/test-result.md)

**T9.03の質問の配信制御を受け入れた。** 単純選択だけを受信できる画面と全形式の画面で、受付、通知、本文と媒体、回答と取消の範囲を分けた。固定候補 `17715221` はChromium 16件、Vue 591件、Rust 38件と実CLIを検証し、`6b14f138` の実WSによる通知追試も通った。端末での表示と回答は別作業で進行中。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261123-native-question-screen-capability/test-result.md)

**T9.03のLinux端末版の単純選択を受け入れた。** 実CLIからの質問表示、番号とEnter、Esc、狭い画面の長文、別の画面での回答、run停止、描画中のキー・貼り付けの破棄を検証した。固定候補 `80b5bc38` の実機では背後で更新があっても同じ管理接続のまま回答し、元のrunの最新表示に戻った。Rust87件と外部14コマンドに合格し、独立最終レビューの残指摘0件。全体は45/67項目（67.2%）、部分受入11項目。 [検証](../20261123-native-tui-single-questions/test-result.md)

**T11.02のWSL2正式アイドル比較を受け入れた。** 固定Node版とRust版の実サーバーと操作用TUIを交互に18試行測定した。1・9・32ペインのPSSを80.4%・68.9%・38.8%削減し、アイドルCPUとPSSの予算を全条件で満たした。全体は45/67項目（67.2%）、部分受入12項目。 [正式な条件と全生データ](../20261123-native-paired-linux-idle/test-result.md)

**T8.17・T9.03のLinux端末版の入力待ち一覧を受け入れた。** 同じタブと別タブで現在の待機を開き、入力が選択したrunにだけ届くことを実PTYで確認した。18列で短縮IDを識別できる。保存準備後に待機やrunが終了した場合はフォーカスの保存を見送る。固定候補 `0df246ee` で外部16コマンドとRust91件に成功し、最終独立レビューの残指摘は0件。全体は45/67項目（67.2%）、部分受入12項目。 [検証](../20261123-native-tui-waiting-list/test-result.md)

**T11.02のアイドル受入を取り消して再採取を開始した。** NodeとRustの実行物は同じものを使い、両版でTUIと寸法保持がサーバーに直接つながる。診断で中継は打鍵p95を約40ms引き上げた。以前のアイドル・負荷・打鍵の試行と30分試験の中断は保存した。全体は45/67項目（67.2%）、部分受入11項目。 [診断](../20261123-native-paired-linux-direct/research.md)

**T11.02のWSL2直結での打鍵を受け入れた。** 実外側TTYで各版・各ペイン数の30打鍵を測り、全180件から求めたp95は全部で予算内。固定採取候補 `57ec24e1` は両版の2接続のソケットを採取の前後に照合し、独立レビューの残指摘0件。全体は45/67項目（67.2%）、部分受入12項目。 [検証](../20261123-native-paired-linux-input-latency/test-result.md)

**T11.02のWSL2直結での出力負荷を測定した。** 両版の実TTYで全18試行の描画完了を確認し、PSSは全条件で目標を満たした。CPUはRust 15.821〜16.194%、Node 8.486〜10.225%で全条件超過。負荷CPUの改善と続く測定を残す。全体は45/67項目（67.2%）、部分受入12項目。 [検証](../20261123-native-paired-linux-load/test-result.md)

**T11.01・T11.03のLinux基盤配布、新規起動、通常更新と復旧を受け入れた。** WSL2の異なるRust固定版をアーカイブから展開し、認証、実PTY/TUI、Vue、保存状態、旧runの終了、ポート競合失敗からの回復を確認した。固定検証 `4360199a` の外部2コマンドと独立最終レビューの残指摘0件。全体は45/67項目（67.2%）、部分受入14項目。 [検証](../20261123-native-linux-core-release/test-result.md)

**T11.02のWSL2直結での管理RPCを受け入れた。** 1・9・32ペインで通常管理WSの構成取得を各版30回ずつ測り、Rust版のp95は0.517・0.629・0.833ms。全標本と等価な構成を照合し、独立最終レビューの残指摘0件。全体は45/67項目（67.2%）、部分受入14項目。 [検証](../20261123-native-paired-linux-layout-rpc/test-result.md)

**T11.02のWSL2直結での出力CPUを改善した。** 1・9・32ペインで改善前Rustより32.2%・37.5%・35.2%減った。9・32ペインはNode版以下、1ペインは13.0%超過。固定36試行、実TTY30場面、Vue28試験、横断点検と独立最終レビューの残指摘0件。全体は45/67項目（67.2%）、部分受入14項目。 [検証](../20261123-native-terminal-load-cpu/test-result.md)

**T11.02のWSL2直結アイドルを受け入れた。** 18試行の3240点からPSSを1・9・32ペインで84.3%・68.9%・40.4%削減し、CPUとPSSの予算を全条件で満たした。30分の連続負荷試行も同じ直結で開始した。全体は45/67項目（67.2%）、部分受入14項目。 [固定条件と全生データ](../20261123-native-paired-linux-idle/test-result.md#直結で再採取した正式結果)

**T8.17・T9.03のLinux通常TUIの共有通知判断を受け入れた。** 実TTYと別の認証済みWSで同じ待機の先送り・対応済みを双方向に確認した。結果不明の切断後の再送なし、通常入力の復元、サーバー再起動後の保存、横断点検と独立最終レビューの残指摘0件。全体は45/67項目（67.2%）、部分受入14項目。 [検証](../20261123-native-tui-waiting-decisions/test-result.md)

**T8.17・T10.01のGTKからの共有通知判断を受け入れた。** 実GTKと実Chromiumで双方向に先送り・対応済みを反映し、応答を失った切断で再送せず、現行の端末を独立したWebKitで開くことを確認した。失敗対照、横断点検、独立最終レビューの残指摘0件。全体は45/67項目（67.2%）、部分受入14項目。 [検証](../20261123-native-desktop-waiting-actions/test-result.md)

**T9.04の通常管理CLIによるエージェント読取りを受け入れた。** 固定候補 `038b1632` で実PTYから担当・利用量・サブエージェントを取得し、現行HTTPと結果を照合した。認証失効とrun交代の終了コードと空の標準出力も確認した。独立最終レビューの残指摘0件。全体は45/67項目（67.2%）、部分受入15項目、未着手7項目。 [検証](../20261123-native-cli-agent-reads/test-result.md)

**T11.02のWSL2直結出力負荷のCPUとPSS予算を受け入れた。** 固定候補 `3eb815fd` の同組比較で1・9・32ペインが全条件に合格した。前後36試行、実TTY24場面、外部4コマンド、独立最終レビューの残指摘0件。30分連続負荷、端末のスナップショット、起動と他OSの比較が残る。全体は45/67項目（67.2%）、部分受入15項目。 [検証](../20261123-native-single-pane-load-cpu/test-result.md)

**T13.01のSSH先への画像貼り付けを受け入れた。** 固定Vueで4形式のBでの保存物とブラウザーの画像を照合し、同じrunの実PTYへの入力順、切替時の破棄、転送枠の回復を確認した。ローカルWeb 10件、実SSH 1件、関連Rust 59件、Vue 115件。切断時の負対照と独立最終レビューの残指摘0件。全体は45/67項目（67.2%）、部分受入16項目。 [検証](../20261123-native-remote-clipboard-image/test-result.md)

**T8.18のローカルグラフの読取りを受け入れた。** 固定候補 `1d8a10fa` で実PTYの構成、停止・再起動、現在の担当と子の未取得・1件・0件、応答直前の認証失効を確認した。Rust5件、外部2コマンド、独立最終レビューの残指摘0件。全体は45/67項目（67.2%）、部分受入17項目。 [検証](../20261123-native-agent-graph-local-projection/test-result.md)

**T8.18のWebのローカル連携グラフを受け入れた。** 固定配布Vueの同名ペインと停止・稼働の識別、既存端末への移動、キーボードと失効・古い移動の抑止を、実Chromium5件、Vue595件、外部4コマンドと負対照で確認した。独立最終レビューの残指摘0件。全体は45/67項目（67.2%）、部分受入17項目。 [検証](../20261123-native-web-graph-local-view/test-result.md)

**T11.02のWSL2直結での初回端末スナップショットを受け入れた。** 同じ実PTYと3直結接続で、各版・各ペイン数30回の比較が全3条件で予算内。Rustの受信p95は1.154・1.508・1.473ms。空の履歴の試験ではペイロードはRust 66,757バイト、Node 47バイト。30分の連続負荷、起動と他OSの比較を続ける。全体は45/67項目（67.2%）、部分受入17項目。 [検証と全生データ](../20261123-native-paired-linux-terminal-snapshot/test-result.md)

**T13.01のローカルWeb端末でiTerm2のインラインPNGを受け入れた。** 実PTYと配布VueのChromiumで3場面、関連Web13件、端末58件、サーバー1件、文字TUI13件とVue600件に合格した。固定ビルドからの起動確認と独立最終レビューも通過した。残りの画像方式と他の表示先、任意ファイルを続ける。全体は45/67項目（67.2%）、部分受入17項目。 [検証](../20261123-native-iterm-inline-png/test-result.md)

**T13.01のローカル任意ファイル受信を受け入れた。** 固定配布版と実PTYでSHA-256・空・256MiB・21秒の低速送信と正常停止を確認した。実HTTPと永続化、既存画像、隔離起動と独立最終レビューが通過した。全体は45/67項目（67.2%）、部分受入17項目。 [検証](../20261123-native-local-drop-file-ingress/test-result.md)

**T13.01のローカルVueでのファイルドロップを受け入れた。** 配布Vueの一般端末とエージェント端末で実ファイル・順序・キーモードを確認した。独立最終レビュー、Vue611件、実Chromium17件、選択中のフォーカスを失う負対照を通過した。全体は45/67項目（67.2%）、部分受入17項目。 [検証](../20261123-native-local-web-file-drop/test-result.md)

**T7.14のLinux操舵室WebViewで拡張メインアプリを受け入れた。** RustとNode.js上のJSの両方を実プロジェクト承認で起動し、実GUI、旧操作の404と新run、窓の２プロセスと接続の回収、別セッションの実PTYを確認した。固定の起動確認3本と独立最終レビューが通過した。全体は45/67項目（67.2%）、部分受入18項目。 [検証](../20261123-native-desktop-extension-webview/test-result.md)

**T11.02のWSL2直結での冷温起動を受け入れた。** 固定NodeとRustを1・9・32ペインの各冷温条件で30回ずつ、合計360試行を測定した。初回キー応答のp95はRustで0.266〜6.358秒、6組とも予算内。初回の接続照合失敗と後続の全生データを保存し、独立最終レビューの残指摘0件。全体45/67項目（67.2%）、部分受入18項目。 [検証](../20261123-native-paired-linux-startup/test-result.md)

**T10.03のLinux X11のスクリーンショットを受け入れた。** GTKと実RandRで非既定モニターの画素と1回の取得、同じ位置への出力差し替えで0回、奇数の実寸法と保存確定後の完了を確認した。Rust17件、固定起動確認3本、独立最終レビュー残指摘0件。全体45/67項目（67.2%）、部分受入19項目、未受入3項目。 [検証](../20261123-native-linux-screen-snapshot/test-result.md)

**T8.18のローカル連携グラフの設定と保存を受け入れた。** 通常管理WSと実PTYで競合、取消、資格失効、原子的な拒否、通常再起動を観測した。保存を3.2秒止めた負の対照は端末ACKの1013と別接続の入力結果不明を再現し、固定版で同じ入力・ACK・旧グラフ読取りが通った。独立最終レビュー残指摘0件。全体45/67項目（67.2%）、部分受入19項目。 [検証](../20261123-native-agent-graph-local-links/test-result.md)

**T8.18のローカル連携グラフの自動観測を受け入れた。** 実PTYの作業中から待機までの完了1回、画面を閉じてログアウト後の継続、過去の世代の拒否と、別端末の通常観測・入力を確認した。固定版102件、負の対照2件、独立最終レビューの残指摘0件。全体は45/67項目（67.2%）、部分受入19項目。 [検証](../20261123-native-local-graph-sampling/test-result.md)

**T8.18のLinuxローカル完了トリガの配送を受け入れた。** 現在の両端に対する本文と送信キーの実配送、同じ先への複数待機、保存と入力の順序、再起動後の上限、手動入力・明示再開・停止後の旧送信の抑止を確認した。固定版256件、負の対照4件、独立最終レビューの残指摘0件。全体は45/67項目（67.2%）、部分受入19項目。 [検証](../20261123-native-local-graph-trigger-delivery/test-result.md)

**T8.18のローカル配送履歴を受け入れた。** 実PTY・管理WebSocketで配送、回数上限による見送り、部分と書込み結果不明、再起動と削除を確認した。Rust60件、Vue618件、実Chromium9件、負の対照3件、独立最終レビュー残指摘0件。全体は45/67項目（67.2%）、部分受入19項目。 [検証](../20261123-native-local-graph-history/test-result.md)

**T11.02のWSL2直結30分の安定性を受け入れた。** 固定Node・Rust両版の18試行が失敗0件。最初と最後の実負荷5分のPSS中央値を比較し、Rust全9試行で5%の上限を満たした。最大増加0.94%。独立最終レビュー残指摘0件。全体は45/67項目（67.2%）、部分受入19項目。 [固定条件と生値](../20261123-native-paired-linux-stability/test-result.md)

**T8.18のローカル連携線の描画を受け入れた。** 固定TypeScriptの線計算と印を持ち込み、Vueの実ノードで端点・種類と向き・停止・同じ寸法での並び替え・設定失効・通常端末入力を確認した。固定版Vue627件、実Chromium11件、負の対照2件、独立最終レビュー残指摘0件。全体は45/67項目（67.2%）、部分受入19項目。 [検証](../20261123-native-web-graph-edges/test-result.md)

**T8.18・T9.04の通常CLIによるローカルグラフの構成と履歴を受け入れた。** 固定配布版で実PTYに届いた本文とEnter、現在の線、停止端末、完全・部分ID、同じ接続の切断と認証拒否を確認した。Rust127件、実バイナリの2経路、負の対照2件。独立最終レビュー残指摘0件。全体45/67項目（67.2%）、部分受入19項目、未受入3項目。 [CLIの構成と履歴](../20261123-native-cli-local-graph-reads/test-result.md)

**T8.18の自動配送の回数上限到達を通常管理接続で受け入れた。** 固定版で実PTYのEnterより前に上限通知が出ず、完全・部分・結果不明の決着と保存枠を照合した。二つの接続と別購読の履歴、現在の線の変更・削除・資格失効、欠落と再登録、通常再起動を確認した。Rust97件、配布バイナリ2経路、負の対照2件、独立最終レビュー残指摘0件。全体45/67項目（67.2%）、部分受入19項目、未受入3項目。 [上限到達の管理配信](../20261123-native-local-graph-limit-events/test-result.md)

**T8.18・T13.03の自動配送の回数上限通知を配布Vueで受け入れた。** 二つの実Chromiumで同じ実PTY配送の通知を通常画面とグラフ内に一度ずつ確認し、別機器の画面では既存のローカル監視で受信した。最新3件、元の4秒、旧接続の消去と既存操作を検証。Vue637件と実Chromium16件の計653件、負の対照2件と空の状態表示の修正、独立最終レビュー残指摘0件。全体45/67項目（67.2%）、部分受入19項目、未受入3項目。 [Vueの回数上限通知](../20261123-native-web-graph-limit-notices/test-result.md)

**T8.18・T13.03の上限到達後の線の自動更新を受け入れた。** 実PTYの上限1の配送と同じ改訂の停止、描画と管理欄、下書きとフォーカス、初回・履歴復旧・保存・送信前取消・再接続との順序を確認した。固定版のVitest637件とChromium19件の計656件、負の対照1件、独立最終レビュー残指摘0件。全体45/67項目（67.2%）、部分受入19項目、未受入3項目。 [開いているグラフの自動更新](../20261123-native-web-graph-limit-refresh/test-result.md)

**T8.18・T13.03の手動上限の保存通知を受け入れた。** 実PTYの使用実績から確定した上限の保存、保存元の物理接続だけの通知抑止、未決予約の返金と確定、三つの実Chromiumの停止表示と通知を確認した。固定版Rust77件、Vitest637件、Chromium20件で計734件、負の対照2件、独立最終レビュー残指摘0件。全体45/67項目（67.2%）、部分受入19項目、未受入3項目。 [手動上限の保存通知](../20261123-native-local-graph-lowered-limit-events/test-result.md)

**T8.18・T9.04の現在のローカルエージェントへのキー送信を受け入れた。** 配布CLIと実PTY、通常の物理接続で、自己指定、カーソルモード、同じrun内のinstance交代、認証失効、実際の部分書込み1024/1792バイトと再送なしを確認した。固定版Rust208件と配布CLIの9シナリオ、負の対照2件、独立最終レビュー残指摘0件。全体45/67項目（67.2%）、部分受入19項目、未受入3項目。 [CLIのキー送信](../20261123-native-cli-agent-send-keys/test-result.md)

**T8.18・T9.04・T13.03のLinuxローカル承認委任を受け入れた。** 配布CLIと実PTYで各一バイトの確定・取消、完全配送、現在の宛先、同時要求、切断、失効と再送抑止を確認した。固定版1137件と負の対照2件、独立最終レビューの残指摘0件。全体45/67項目（67.2%）、部分受入19項目、未受入3項目。 [ローカルの承認委任](../20261123-native-local-approval-delegation/test-result.md)

**T8.18のローカル監督役への配下一覧を受け入れた。** 固定TypeScriptの集約と待機を使い、配布CLIと実PTYで通常再起動、現在の構成、手動入力、部分と不明、再送抑止を確認した。固定版97件、負の対照2件、独立最終レビューの残指摘0件。全体45/67項目（67.2%）、部分受入19項目、未受入3項目。 [ローカル監督役の配下一覧](../20261123-native-local-supervision-notice/test-result.md)

**T8.18のローカルグラフの座標保存を受け入れた。** 固定配布版とChromiumで通常管理接続の競合、現在端末とアプリ、停止・削除・解除、再起動後の小数位置、保存と並行する通常入力を確認した。固定版119件、負の対照2件、独立最終レビュー残指摘0件。全体45/67項目（67.2%）、部分受入19項目、未受入3項目。 [ローカルの座標保存](../20261123-native-local-graph-layout-positions/test-result.md)

**T8.18の囲いと置き場所の計算を受け入れた。** 固定TypeScript版との座標照合、Rust65件と配布版2シナリオ、負の対照2件、独立最終レビュー残指摘0件。現在の構成とサーバーの確定順、配布Vueへの接続が残る。全体45/67項目（67.2%）、部分受入19項目、未受入3項目。 [囲いと置き場所の計算](../20261123-native-local-graph-frame-geometry/test-result.md)

**T8.18のローカルグラフの自動配置を受け入れた。** 固定版126件と二つの負の対照、補足の実PTY64個・Node SDKアプリ・Chromium、独立最終レビュー残指摘0件。全体45/67項目（67.2%）、部分受入19項目、未受入3項目。 [自動配置の確定](../20261124-native-local-graph-arrangement/test-result.md)

**T8.18のローカルグラフの手動配置を受け入れた。** 固定TypeScriptの補正候補と同じ順で、通常管理WebSocketから64件までの現在座標と囲いを一括で確定できる。未配置を補完しても改訂の確定は一回で、直接指定の重なりは同時の線更新も含め一括で拒否する。固定候補 `b0d78038` は142件が通過し、負の対照と修正前の4件の失敗も再現した。最終独立再レビューの残指摘は0件。自由配置を操作するVue画面が残り、全体は45/67項目（67.2%）。 [検証](../20261124-native-local-graph-manual-placement/test-result.md)

**T8.18の配布Vueの自由配置を受け入れた。** 確定したRustの座標と囲いを実際に描き、通常のポインターとキーから保存した。改訂競合と結果不明を分け、二画面と実PTY、狭い画面への切替、線とフォーカスを検証した。固定候補 `5df3f48a` の187件、横断修正前の失敗、二つの負の対照を照合し、独立最終レビューの残指摘は0件。全体は45/67項目（67.2%）。 [検証](../20261124-native-web-graph-placement/test-result.md)

**T8.18の通常管理接続への確定改訂の配信を受け入れた。** 実PTYと二つの通常管理接続で線と配置の確定、待機中の最新状態、保存不明からの確認、解除と資格失効を確認した。固定候補 `edc5fcc6` の125件と二つの負の対照。独立最終レビューは必須の指摘0件、試験範囲の補足1件。全体は45/67項目（67.2%）。 [検証](../20261124-native-local-graph-revision-watch/test-result.md)

**T8.18のLinuxローカルのGit worktreeの構成を受け入れた。** 実Gitの本体、二つのlinked worktree、同じworktreeの代表と交代、実PTYのcwdに基づく配置と保存前の再確認を検証した。固定候補 `b17d4d83` の関連22件、前段の固定版174件、複数の負の対照、独立最終レビューの残指摘0件。全体は45/67項目（67.2%）。 [検証](../20261124-native-local-graph-worktree-topology/test-result.md)

**T8.18の開いているVueグラフへの確定改訂の反映を受け入れた。** 二画面で保存の確定、位置と線の反映、下書きとフォーカス、旧購読の抑止、同一改訂に戻る結果不明の読み直しと実PTYへの復帰を検証した。固定候補 `9edef83e` の208件と複数の負の対照、独立最終レビュー残指摘0件。全体は45/67項目（67.2%）。 [検証](../20261124-native-web-graph-revision-refresh/test-result.md)

**T8.18の現行分割からの自動連携線を受け入れた。** 固定候補 `9edef83e` の対象100件、配布CLIと実PTY、停止したrunの拒否、通常入力、三つの負の対照を確認した。別件のプレビュー試験2件は修正前にも再現。全体は45/67項目（67.2%）。 [検証](../20261124-native-local-agent-lineage-split/test-result.md)

**T8.18のVueのGit worktreeの囲いを受け入れた。** 固定候補 `adf6585d` の289件、実Gitの本体と2つのlinked、外枠・仮移動・二画面の確定、代表交代、狭い画面と実PTYを確認した。独立最終レビューの残指摘0件、全体は45/67項目（67.2%）。 [検証](../20261124-native-local-graph-worktree-frames/test-result.md)

**T8.18のローカルグラフの分岐元記録を受け入れた。** 同じ場所とGit worktreeの実PTY、二つの通常管理接続、通常再起動、端点の削除を確認した。起動未確認時に注記が増えず、注記の保存結果が不明でも既存の配送と購読が続くことを検証した。固定候補 `a8afac81` のスモーク3件とサーバー13件、負の対照2件、独立最終再レビューの残指摘0件。Vueの描画は後続。全体45/67項目（67.2%）。 [検証](../20261124-native-local-fork-graph-annotations/test-result.md)

**T8.18の配布Vueで分岐元の表示を受け入れた。** 実分岐の破線、視界外の元の印、実DOMの矩形・ズーム・移動・短縮ID、手動更新と再接続、現行端点の削除、編集途中の値とフォーカスを確認した。固定候補 `098a9313` のChromium 25件とVitest 661件、固定旧Vueほかの負例、独立最終レビューの残指摘0件。全体45/67項目（67.2%）。 [検証](../20261124-native-web-fork-graph-annotations/test-result.md)

**T8.18の新しいworktreeへの最初の知らせをサーバーで受け入れた。** 実Gitの作成先と元ルート、40行の実PTYと通常管理WebSocketで、明示選択・許可待ち・認証待ち・初回観測前の手動入力・切断・通常入力と確定結果の照会を確認した。固定候補 `5f8a37bf` の登録スモーク3本とRustの関連11件・20件、修正前の再現、独立レビュー残指摘0件。Vue・TUI・CLIの操作が残る。全体45/67項目（67.2%）。 [検証](../20261124-native-agent-fork-worktree-notice/test-result.md)

**T8.18の新しいworktreeへの最初の知らせを配布Vueで受け入れた。** 選択した実Gitと実PTYで、許可待ち・本文とEnter・端末移動後の終端表示・再接続・PC切替を観測した。固定候補 `d55638c7` のVitest 664件、Chromium 7件、固定旧版と修正前の対照、独立レビュー残指摘0件。CLIとTUIの操作が残る。全体45/67項目（67.2%）。 [検証](../20261124-native-web-worktree-first-notice/test-result.md)

**T8.18・T9.04のCLIでworktreeへの最初の知らせを受け入れた。** 実Gitと実PTYで選択・未選択、許可保留、本文とEnter、同じ接続での待機、物理切断と期限、確定済みの作成先と操作IDを照合した。固定候補 `efb6f82b` の登録スモーク2本、関連する先行スモーク3本、RustのCLI79件・共通14件・TUI4件、独立レビュー残指摘0件。TUIの操作が残る。全体45/67項目（67.2%）。 [検証](../20261124-native-cli-worktree-first-notice/test-result.md)

**T8.18・T9.04のLinux端末版でworktreeへの最初の知らせを受け入れた。** 実Gitと内外PTYで、明示選択と再描画後の確認、一度の本文とEnter、表示タブの移動と接続の再確立、開始接続の切断、通常入力、退出後の作成パスを確認した。固定候補 `ebfc93f5` のRust99件と登録スモーク8本、修正前の再現、独立最終再レビュー残指摘0件。Claude Codeはサーバー・Vue・CLI・端末版で確認済み。全体45/67項目（67.2%）。 [検証](../20261124-native-tui-worktree-first-notice/test-result.md)

**T8.18・T9.04・T13.03のLinuxローカルのCodexの同じ場所への分岐を受け入れた。** 固定候補 `39fbb1fe` の独立worktreeからのaidev smoke 2本、実ChromiumのCodex 1件・Claude Code 3件、CLIと端末版の既存経路を確認した。独立最終レビューの残指摘は0件。Codexのworktree分岐は後続で扱う。全体45/67項目（67.2%）。 [検証](../20261124-native-local-codex-fork/test-result.md)

**T8.18・T9.04・T13.03のLinuxローカルのCodex worktree分岐と最初の知らせを受け入れた。** 固定候補 `2d8ae7f3` のaidev smoke 6本、実Chromiumの対象5件、確定旧版と元UUID条件を外した対照、本文とEnterの実PTY検証を確認した。独立最終レビューの残指摘0件。全体45/67項目（67.2%）。 [検証](../20261127-native-local-codex-worktree-fork/test-result.md)

**T9.04・T13.03のLinuxローカルのWeb・端末版の予約操作を受け入れた。** 固定候補 `06705c5b` の隔離aidev smoke 4本、実Chromium・実TTY、保存と再起動の履歴、受付結果不明と再送抑止を確認した。独立最終再レビューの残指摘0件。予約サーバーは既受入のT8.14を使用。全体45/67項目（67.2%）。 [検証](../20261127-native-local-schedule-controls/test-result.md)

**T9.04・T13.03のLinuxローカルの過去会話検索と別タブ再開を受け入れた。** 固定候補 `bac6f117` の隔離aidev smoke 2本、実Chromium 7件、Claude CodeとCodexの実TTY、元・子の通常入力、応答喪失時の再送抑止を確認した。独立最終レビューの残指摘0件。履歴と起動のサーバーは既受入のT8.07を使用。全体45/67項目（67.2%）。 [検証](../20261127-native-local-session-resume-controls/test-result.md)

**T8.17・T9.03・T10.01・T13.03のLinuxローカルの通知と見返しを受け入れた。** 固定候補 `4ae2e140` の隔離aidev smoke 9本、実Chromium・OpenSSH・TTY・GTK、実Codex 0.172.0の `--no-daemon`、通知の発生時刻・先送り・同一runの失効、三つの条件を外した負の対照を確認した。独立最終レビューの指摘は0件。全体45/67項目（67.2%）。 [検証](../20261127-native-local-notification-followup/test-result.md)


**T8.17・T10.01・T13.03のLinuxローカル通知の作業要約と明示返信を受け入れた。** 同じ通知のモデル起動1回、2実行枠、180秒期限、実ChromiumとGTKの資料表示、編集と確認、初回書込み前の画面変更の入力0、同一セッションの完全・部分・不明結果の復旧を確認した。公式Codex0.172.0のno-daemon完了も同じ担当へ返信できた。固定別worktreeの9系統は同じ製品ソースの4系統と5系統に分けて確認。最終独立レビューの指摘0件。親の未完了範囲が残るため全体45/67項目（67.2%）を維持する。 [検証](../20261127-native-local-notification-work-reply/test-result.md)

**T9.04・T13.03のLinuxローカルGit閲覧をWebと通常端末版で受け入れた。** 固定product候補 `ccab30ad` の作業外aidev smoke 8本、実TTY 6シナリオ、配布Chromium 12件、画面fixture 4件、Web688・TUI127の関連単体検証、旧コードでの失敗と実PTY入力0を確認した。最終独立レビューの残指摘0件。遠隔UI・通常管理CLIの新設は対象外で、全体は45/67項目（67.2%）のまま。 [検証](../20261128-native-local-workspace-git-review/test-result.md)


**T13.01のLinux local/SSH端末へのファイル転送を受け入れた。** 固定product候補 `6eacae9a`、配布Chromium/実OpenSSH/B/PTY、実OS chooser、256MiBの保存バイトと引用・入力順、20秒/明示取消、応答喪失・切替・物理再接続を確認した。関連Web698・server23、既知の重複を除く検証766ケースと作業外smoke2件、cross/fresh final指摘0件。SSH256MiB単回15.895秒、明示遅延では20.215秒で無貼付/保留キー解放。端末リンク・元パス解決と他画像表示先は未完のため、全体45/67項目（67.2%）を維持。 [検証](../20261128-native-web-file-transfer/test-result.md)


**T13.01のLinux local/SSH端末ファイルリンクと元パスの利用を受け入れた。** 製品修正 `71b0cc48`、試験修正固定候補 `a0548e45`。配布Webの通常端末と専用窓でnativeセル・OSC8・数値名の候補を選び、同じPCでファイル/ディレクトリを開くか、SSH先の通常ファイルをブラウザーへ保存できる。読める元URIを同じ入力FIFOへ引用して渡し、読めないdirectoryやURIのみの不明な対象は貼らない。Web723・関連server38、累積の重複を除く2408検証ケース、C3 local8/SSH6/保持1、実TLS/OpenSSH、作業外固定smoke2コマンド(local2/SSH1)成功。最終独立R1の2shouldは負対照と是正後検証で解消、R2の残指摘0件。15 ignored等の未検証は記録に保持。T13.01には他画像表示先や他OS/TUIの未完範囲が残るため、全体45/67項目（67.2%）を維持。 [検証](../20261128-native-web-terminal-file-links/test-result.md)


**LinuxのWebで選択したSSH先のGit閲覧を受け入れた。** 固定product `2c94f8b5` の配布Vue・実OpenSSH・Git・PTYで四POST、部分プロジェクト、両モードの差分、接続/PJ/run交代と古い結果の破棄、同run端末への復帰を確認した。関連server138・wire11・Web725・DOM15、配布remote8/local12/既存machine1、TUI6を記録し、重複を除く916ケース/シナリオと固定commit外部起動2本が成功。全serverの一括再実行ではない。初回suspend時の既存機能初期化の退行は負対照と是正後検証で解消。cross指摘0、最終独立レビューの文書nit1は是正して再点検0。要求間の同一パス実体の連続性と観測外のPJ往復は保証外。他OS・遠隔TUI・Git書込みは残る対象外で、全体45/67項目（67.2%）を維持。 [検証](../20261128-native-web-remote-git-review/test-result.md)

**T13.01のLinux WebのSSH先端末内PNGを受け入れた。** 固定候補の配布Vueと実PTY/OpenSSHで、同UUIDのA/Bの画素とセル位置、履歴/上書き/通常代替、同runの入力・再購読・実物理再接続、別runとB実停止/再起動後の分離、8資産/不正入力後の文字、focus維持を確認した。履歴頭部削除時のwidget行数ずれを修正し、production条件を戻す負対照と自然な容量trimの選択維持を確認した。固定コミット `6fbc42c3` の外部smokeと749 unique検証が成功し、fresh final R1は指摘0。Kitty/Sixel、独立TUIなどは残り、全体45/67（67.2%）、部分19、未受入3を維持する。 [検証](../20261128-native-web-remote-inline-png/test-result.md)


**T13.01の実Chafa画像CLIを受け入れた。** Linuxの通常ローカル/SSH Webと固定runのX11 WebKit窓で、直接RGBAの分割、実rawに合う画素、文字/履歴/次入力、現在対象とfocus/selectionを確認した。固定候補はsource `18837a4e` と配布資産 `a60caf3b`、試験のbbox同期修正 `594bb450`。1004 uniqueと外部worktreeの起動pass、fresh finalと文書再点検は指摘0。既存vendorの7失敗は変更前と照合して別backlogへ記録し、globalallgreenとは扱わない。Sixel/独立TUI/他のKitty命令が残るため全体45/67（67.2%）、部分19、未受入3を維持する。 [検証](../20261128-native-kitty-cli-images/test-result.md)


**端末vendorの既知7試験と継続検証入口を整えた。** OSC6件とタイトル1件を現行契約の境界・終端・順序の試験へ更新し、製品ロジックは変更していない。通常入口でVTE 55/35/57件・kernel150件、各失敗/skip/絞り込み0。既存の関連端末21件と偽Cargo7ケース、固定commit `5a2d433a` の外部worktree起動も成功。fresh final指摘0。全体45/67（67.2%）、部分19、未受入3は変えない。 [検証](../20261128-native-terminal-vendor-tests/test-result.md)

**T13.01のLinux Sixel画像CLIを受け入れた。** 固定候補`5b3db263`の通常ローカル/実SSH Web、X11 WebKitGTK専用窓で実Chafa 1.14.0を確認。vendor構成実行305（論理215）、terminal71、server8、Web735、DOM5、実CLI4、GTK1、負対照2と外部通常入口の起動が成功。最終独立レビューは指摘0。独立TUIと他OSなどが残るため、全体45/67（67.2%）、部分19、未受入3は維持する。 [検証](../20261128-native-sixel-cli-images/test-result.md)

独立TUI画像の次作業`20261128-native-tui-inline-images`は、現行Linuxローカル入口で画像と文字を読んで同runへ入力する範囲。現物で未実装と分かったTUIのSSH機器接続・選択と本文scrollback操作は親の後続対象として残す。画像投影における通常履歴行/代替画面の整合は同画像workで扱う。要件の根拠は同workのdecisions D2。

**T9.03・T13.01のLinuxローカル独立TUI画像を受け入れた。** 製品実装4d5bab10と通常入口の試験3548449d、固定v5のTUI153・未変更関連11/3・実端末/TTY16・既存7本が成功。欠落画像と先行ACKの負対照2条件、コミット済み外部worktreeのaidev smoke、crossとfresh final指摘0を確認した。Xterm390の長い明示Sixelによる通常画像の保持制限と、xdotool不足の追加キー試験を明記。全体45/67（67.2%）、部分19、未受入3を維持し、独立TUIのSSHなどを続ける。 [検証](../20261128-native-tui-inline-images/test-result.md)

**T9.02・T9.04・T13.01のLinux通常TUIの接続先選択を受け入れた。** T1 `cc627ca3`、T2 `ef2bca59`、T3 `40c3df0e` と固定v8で、実OpenSSH/bridge・実Kittyの文字/画像・PTY入力・取消/復旧と手元復帰を確認した。主計数190件、変異負対照2条件と旧v7の取消復旧負例、コミット済み外部worktreeのaidev smoke、cross/fresh final指摘0。private leaseのGUI単独失効と対向OpenSSH sshd固有の相互運用は未観測。全体45/67（67.2%）、部分19、未受入3を維持し、本文scrollbackと選択/コピーなど残る利用経路を続ける。 [検証](../20261128-native-tui-machine-selection/test-result.md)


**T9.02・T9.03・T13.01のLinuxKitty通常TUIの履歴閲覧・選択・コピーを受け入れた。** T1 `15a084e0`、T2 `2e3de77d`、T3 `9fe7d87c`、追加回帰記録 `512e709e` と固定v5で、実OpenSSH/Kitty/clipboard/PTYの一連操作を確認した。295 unique、全角padと早期復帰の2変異、タスク点検の3個別release負対照とカーソルのrelease不検出/checked式対照、同じ保存正例への復元、コミット済み外部worktree起動が成功。cross0、最終独立R1の記録不足must1を解消してR2残指摘0。VTE・OS clipboard helper・他OSや他のTUI操作が残るため、全体45/67（67.2%）、部分19、未受入3は維持する。 [検証](../20261128-native-tui-scrollback-copy/test-result.md)


**T9.04のLinux通常TUIの選択SSH先Git閲覧を受け入れた。** T1 `61a42bfb`、T2 `954377f4`、T3 `70cf3790` と固定v2で、同可視絶対パス/UUIDの別repoのBだけを閲覧し、実Gitの履歴・変更・四POST・部分PJ、失効/取消/子回収と同run入力復帰を実SSH/TTY/PTYで確認。227 unique、4変異の意図した失敗とcmp/同保存正例への復元、committed外部worktree起動が成功。taskcheck2件/cross/fresh final R1は指摘0。観測外run/PJ往復・連続inode同一性や個別認証失効の新しい実SSH実演は保証しない。T9.04の他の補助操作と他OSなどが残るため、全体45/67（67.2%）、部分19、未受入3を維持。 [検証](../20261128-native-tui-remote-git-review/test-result.md)


**T9.02のLinux通常TUIの個別ペイン改名・終了を実装・検証した。** T1 `25fc34e1`、T2 `d440b9fa`、T3 `43c99b4a` と固定候補で、UTF-8名と消去の再起動後保持、停止・zoom・親cascade・証明済みReturn、競合と対象run交代、結果不明と再送ゼロ、ACK前後の入力隔離、固定scopeと実SSHの拒否を確認。Rust129・既存TTY41・新TTY17の187 unique、6実負対照の失敗と実復元、正式外部worktree smokeが成功した。最終点検と着地の結果はleaf記録を参照する。入替え・比率変更・別tab/workspace移動は残るためT9.02.pane-managementの1/36は加算せず、固定基準81.00929336003963%・完全受入45/67を維持する。 [検証](../20261129-native-tui-pane-management/test-result.md)

**T9.02のLinux通常TUIの同一タブ内ペイン配置を実装・検証した。** T1 `3e9c1b55`、T2 `19a2b082`、T3 `1fbe1bbc` と固定製品で、三葉の入替え、直近親の縦横調整と上下限、四辺移動、確認付き置換、全存続run/PIDと保存・通常再起動を確認。Rust147 unique、新TTY12 named／旧8利用入口、4実負対照と実復元、committed外部worktreeの正式smoke、cross／fresh final指摘0。停止元と非表示run、64件の末尾、ACK前後の分割paste、応答喪失・Apply一回、固定／実SSHの通常入力を検証した。別tab／workspace移動が残るためT9.02.pane-managementの1/36は加算せず、固定基準81.00929336003963%・完全受入45/67を維持する。 [検証](../20261129-native-tui-pane-arrangement/test-result.md)

**T9.03のLinuxローカル通常TUIの追加質問フォームを受け入れた。** T1 `b1657be7`、T2 `b21697cd`、T3 `b95600b6`、T4 `9f409be0`。固定最終候補の実CLI・PTYと実Chromium・2TUIを含む固有539チェック、別worktreeの正式aidev smoke、横断と最終独立レビュー指摘0。6形式・補足・条件、狭幅・長文・12問、先着1回・遅い応答の拒否、描画入力保持と確定隔離、応答喪失の再送なしを確認した。T13.02の遠隔等を含む残範囲と他OSは受入済みにせず、固定重みのT9.03.extra-questionsだけを加算する。 [受入記録](../20261129-native-tui-question-forms/test-result.md)

**T13.02のLinuxローカル表示面の配置・操作を受け入れた。** 契約T1 `c8718c4a`、配置T2 `2868e05d`、操作T3 `c91dc6e2`、結合T4 `b019e2c3`、帯の最終修正T5 `98ea7cc0`。固定通常候補と実CLI/Rust・Node SDK、Chromium/GTK/Wry・実SSH・同PTYで269固有ケース、コミット済み外部worktree正式smokeとsource/binary/mode一致を確認した。最終R1の帯must1/should1を修正し、旧通常配布物の期待失敗と同保存正例への復帰、cross R2と最終focused R2の残指摘0を確認。独立TUI文書・遠隔display配信・他OS・incognito host再起動後の保存は対象外。固定基準の`T13.02.display-layout`だけを加算し、他の未完了段階は変更しない。 [受入記録](../20261203-native-display-layout/test-result.md)

**T10.01の端末別リマインダーを受け入れた。** Linux GTKの一回予約・本文・確認・期限前後の削除・再起動・別インストール・結果不明と音声の停止/回収を検証した。関連Rust79件、固定通常pairを使うコミット済み外部worktreeの正式smoke、独立最終レビューが通過。固定基準2026-11-29-v2のT10.01.reminder（重み1/11）だけを受入済みにし、重み率は81.4%から81.5%、完全受入45/67（67.2%）は維持した。 [検証](../20261203-native-desktop-reminders/test-result.md)

**T10.01の専用会話の操作を受け入れた。** Linux GTKからの開始・日本語/複数行送信・確認停止・回収後の再開始と、結果不明/認証/旧対象/草稿/focusを確認した。e3912903/23acea9a/77e26ac6/20eadc3dで実装・修正・結合検証。関連Rust490件、固定普通三成果物を使うコミット済み外部worktreeの正式smoke、fresh独立最終レビュー指摘0件。固定基準のT10.01.conversation-actions（重み1/11）だけを受入済みとし、重み率81.5%から81.7%、完全受入45/67（67.2%）は維持。Linux native ELF限定で、他OSやscript/Node wrapper等を受入へ含めない。 [検証](../20261203-native-desktop-conversation-actions/test-result.md) [点検](../20261203-native-desktop-conversation-actions/review.md)

**T10.01の作業状態と連動する浮遊立ち絵を受け入れた。** T1 `5676e648`、T2 `86170bc0`、T3 `9d666a83`、正式検証用commit `06bafb43`。Linux GTKの状態/動き・抑制・WM移動・workarea fit・focus・明示専用会話と独立子・認証/切断/server再起動を確認した。関連Rust61件、通常三成果物の外部worktree正式smoke52.663秒、旧通常版workarea負対照と同保存正例replay、cross/fresh final指摘0を通過。固定基準のT10.01.portrait-live（重み1/11）だけを受入済みにし、重み率81.7%から81.8%、完全受入45/67（67.2%）を維持する。実複数モニター/他OS/追加環境/声や素材設定は含めない。 [検証](../20261203-native-desktop-live-portrait/test-result.md) [点検](../20261203-native-desktop-live-portrait/review.md)


**T10.01のLinux外見・CORE設定の一部と、T10.04のデスクトップ音声を受け入れた。** T1 `916aa42f`、T2 `08a0460d`、T3 `7fb5c412`、T4/正式候補 `61eb941b`。実GTKから草稿試聴・保存と次回の静的/連動表示・新着告知、全体CAS/不明保存、WM/会話/別PTY非干渉を確認した。実CORE/実aplayの私有ALSA出力と途中停止/既知PID回収/再試行、関連Rust85 unique、通常3成果物のコミット済み外部worktree正式smoke 3入口175.746秒、旧通常GUI負対照と同保存正例replay、cross/fresh最終指摘0を通過。固定基準2026-11-29-v2のT10.04.desktop（重み1/6）だけを受入済みへ変更し、重み率81.8%から82.1%、完全受入45/67（67.2%）を維持する。T10.01.settings-actionsはテーマ・トレイ・レイヤー等が残りremaining。他OS・物理音声機器は含めない。 [検証](../20261203-native-desktop-preferences/test-result.md) [点検](../20261203-native-desktop-preferences/review.md)

**T9.03のローカル通常TUI通知一覧を受け入れた。** 関連Rust344件、実PTY・配布Vue・実SSHのscope回帰、現在sourceの旧通常実identity失敗と同じ保存済み修正pairでの再通過、コミット済み外部worktreeの正式起動、独立最終R3の残指摘0を確認した。固定基準2026-11-29-v2のT9.03.notification-history（重み1/11）のみを受入。重み率は82.0554694062%から82.1911546165%、完全受入45/67（67.2%）を維持。他OS・新規遠隔横断・性能未測定の台帳は据置。 [検証](../20261203-native-tui-notification-list/test-result.md)

**T8.18のLinuxローカル通常TUI連携グラフを受け入れた。** 通常両起動の閲覧/操作・既存run窓と通常復帰・線CRUD/停止・既存tabへのshell/engine追加と部分成功後の同一pane継続を確認した。候補9c623ccfと通常pair v18で実TTY・画像/clipboard・遅延/競合/失効・実SSH境界、Vue6/CLI strict、900 distinct Rust成功、コミット済み別worktree正式smoke全5スクリプト103.610秒、cross/fresh最終指摘0。既存preview診断失敗1/ignored8は別記を維持。固定基準2026-11-29-v2のT8.18.graph-tui（重み1/11）だけを受入済みにし、重み率82.1911546165%から82.3268398269%、完全受入45/67（67.2%）を維持。他OS・遠隔グラフ・性能は加算しない。 [検証](../20261203-native-tui-agent-graph/test-result.md) [点検](../20261203-native-tui-agent-graph/review.md)

**T9.03のLinux通常TUIのファイル送信を受け入れた。** 製品8149356f・固定normal-v9、TUI350件、実経路の通常7/状態11、既存入力8/X11画像4/質問1/グラフ2/Web2の重複を除く385検証を記録。通常両入口と実PTY/OpenSSHクライアント・隔離対向、256MiB、入力予算、取消・期限・保存/入力結果不明・旧入力隔離を確認。コミット済み別worktreeの正式aidev smokeは221.496秒で成功し、source1865/runtime476/binaries/HEADを前後照合、設定完全復元。cross R1のshould1は修正・実負対照・同一正例再通過・R2指摘0で解消し、新しい独立最終must/should/nit0。固定基準2026-11-29-v2のT9.03.file-transfer（重み1/11）のみ加算し、完全受入45/67は維持。 [検証](../20261203-native-tui-file-transfer/test-result.md) [正式起動](../20261203-native-tui-file-transfer/evidence/formal-smoke-files-v1.json)

**通常CLI/TUIの会話固定とメモを受け入れた。** `20261204-native-local-work-binding-controls` の修正候補 `12e06ea7` からcommitted外部正式smokeを通過し、実TTY/PTY・通常CLIで固定→版付きメモ→再起動/再報告→読取りと解除を確認した。未保存本文は記録を経由しても確認し、退役した権限は復活させない。Rust780 PASSと既存CLI3 FAILの留保、2追加の単独負対照/同一positive復元、fresh最終R2指摘0。T9.04.workspaceは通常の規約・スキル参照が残り、固定基準の受入率82.462525%（82.5%）、完全45/67、140/225段階を維持する。 [検証](../20261204-native-local-work-binding-controls/test-result.md) [範囲監査](../20261204-native-local-work-binding-controls/acceptance-scope.md)

**通常CLI/TUIの規約・スキル参照を検証した。** 20261204-native-local-work-inspection-controls のproduct e820bb9fで、通常CLIと両通常TUI、原文/出所/部分結果、相対資料、取消/失効、同run描画/ACKと新入力を確認。Rust527、実TTY16件と関連回帰、正負対照/同positive復元、コミット済み外部正式smoke、cross/fresh最終R1指摘0。T9.04.workspaceはstrict/main統合確認後に加算し、他OS/SSH/desktopやT8.02の二重加算はしない。 [検証](../20261204-native-local-work-inspection-controls/test-result.md) [範囲](../20261204-native-local-work-inspection-controls/acceptance-scope.md)

**T9.04.workspaceの通常操作を受け入れた。** 規約/スキル参照を含む通常CLI・Linux両通常TUIはmain b47d12e1へ履歴保持で統合・push済み。527 Rust、実TTY16件と関連回帰、NC/同positive、外部正式smoke、cross/fresh final0、strict OKを確認。固定基準の受入率82.58690314660464%（82.6%）、完全45/67、141/225段階。T9.04の担当・予約・拡張等/遠隔/他OSと他の未受入経路を続ける。 [検証](../20261204-native-local-work-inspection-controls/test-result.md) [範囲](../20261204-native-local-work-inspection-controls/acceptance-scope.md)

**通常CLIの拡張管理と検証負担の見直し。** 20261204-native-local-extension-cli-controlsでext list/log/reload/restartを確認。7 unique Rust、固定配布の正式別worktreeで実拡張の4操作/認証/通常sessionを一回PASS、cross/fresh final残指摘0。AGENTSに影響範囲別試験・結合一本化・簡潔な証跡・新機能での一律mutant義務なしを明記。残る担当管理等があるためT9.04.agent-schedule-extensionsはremaining、全体82.6%/45/67/141/225を据置。予約専用CLIの新設は移行必須範囲に追加しない。[検証](../20261204-native-local-extension-cli-controls/test-result.md)

**通常CLIのローカル連携設定を確認した。** 20261204-native-local-graph-cli-controlsでgraph link add/set/rm/pause/resumeと全体pause/resumeを結線。32 unique Rust PASS、コミット済み別worktreeの実サーバー/実PTYの正式結合一回PASS（5.051秒）、cross/fresh final残指摘0。既受入のサーバー/domain/Vue/配送/保存を再設計せず、共有clientに既存RPC一種を追加。担当の残る通常管理があるためmilestoneはremaining、受入率82.6%/45/67/141/225を維持。以前のplugin_managed3FAILはuser namespaceのUID変換による検証条件の問題で、製品不変/同binary/real UIDの私有環境で11PASSと切分けた。[検証](../20261204-native-local-graph-cli-controls/test-result.md)

**通常CLIで担当を見つけて確認・待機する操作を検証した。** 20261204-native-local-agent-monitor-cliでagent list/read/waitを既存APIへ結線し、未報告担当/通常shell/停止paneの区別、可視画面と末尾、開始時run/agentIDの固定と状態待機を確認。17 unique Rust、committed外部worktreeの実server/PTY/CLI正式結合一回7.689秒、cross/fresh最終R1指摘0。サーバー/TUI全面試験や新機能全guard変異は追加せず、以前の合格範囲は再実行しなかった。prompt/start/rename等が残るため段階受入は増やさず82.6%/45/67/141/225を維持。[検証](../20261204-native-local-agent-monitor-cli/test-result.md)

**通常CLIの保護された指示送信と任意待機を確認した。** 20261204-native-local-agent-prompt-cliでtyped agent_promptを通常権限から既存protected ownerへ結線。workspace/pane/run/instance固定、本文/Enterと予定byteの全/部分/未書込/不明、ACK後の活動を要する待機、失敗後もwrittenを保持し無再送を確認した。unique40 Rust/no-featurecheck/fmt/build、committed外部worktreeの実UID・実server/PTY/CLI正式一回13.732秒、cross/fresh final残指摘0。既存のVue/PTY本体/保存/互換には追加しない。起動/命名等の残りの提供範囲をnative既存操作で確認し、未受入段階を維持するため82.6%/45/67/141/225は据置。[検証](../20261204-native-local-agent-prompt-cli/test-result.md)

**通常指示送信の追加競合修正。** native-local-agent-prompt-cli T3で新Local callbackが手入力mutexをInputGate内から取得する逆順を発見・修正した。実authorityの有界回帰は旧Localだけを戻すと狙いFAIL、source bytes/mode復元後に同一保存positiveでPASS。関連6ケース/配布build、修正fixtureのcommitted外部正式smoke12.593秒を確認。全体42unique Rust。元の40/13.732秒の履歴と失敗ラウンドを残す。進捗段階の追加受入には数えず82.6%/45/67/141/225を維持する。[根拠](../20261204-native-local-agent-prompt-cli/test-result.md)

**通常CLIの既存shell起動と準備確認。** 20261204-native-local-agent-start-cliで通常WSから同runの空きPOSIX shellへClaude/Codexと引用argvを起動する経路を実装。CtrlCと本文を別追跡し、外側期限でも既知firstを保持、全書込後の同instance idleを確認する。Rust unique38/no-featurecheck/fmt/配布build、committed外部実CLI正式一回1.796秒、cross/fresh final0。実Bashで未完了行破棄/特殊argv/fakeCodex一回/ready/忙しい前面拒否、guard専用rawreceiverで物理CtrlC後manual→secondunwrittenを確認（行編集証明とは区別）。標準shell・Linuxローカル/fakeproviderの範囲、OS因果保証なし。担当命名等の残りを確認するため82.6%/45/67/141/225は維持。[検証](../20261204-native-local-agent-start-cli/test-result.md)

**T9.04のローカル担当名を受け入れた。** 名前の設定・変更・解除、初期名の予約/確定/解放、明示@NAMEの開始時UUID固定、同像TTL再確認と旧UUID拒否、通常Web/TUI表示を結線した。Rust48 unique、Vitest187、固定pairのcommitted外部WT正式actualCLI/TTY/servedDOM3経路が23.756秒で成功、fresh独立最終0。残る通常管理の実在入口と既受入代替を照合し、広いT9.04.agent-schedule-extensions段階は未受入のまま加点しない。全体82.6%、完全45/67、141/225を維持。 [検証](../20261204-native-local-agent-names/test-result.md) [点検](../20261204-native-local-agent-names/review.md)


**T9.04の通常CLIで連携状態を確認できる。** 20261204-native-local-agent-integrations-statusで現行報告対応3種のCLI検出とユーザーフック状態を読み取り専用で公開。11 unique Rustとcommitted外部WT1669e217での私有CA/実WSS正式1ケース0.388秒が成功し、cross/fresh独立最終0。会話別notes/todosと追加起動providerを残し、広い段階の追加受入には数えない。全体82.6%、完全45/67、141/225を維持。[検証](../20261204-native-local-agent-integrations-status/test-result.md) [点検](../20261204-native-local-agent-integrations-status/review.md)

**ローカル担当・予約・拡張の通常管理段階を受け入れた。** 23種の対話起動、bounded前面/画面観測、通常表示、既存TUIからの起動をmain51efb625へ履歴保持統合・push。166 unique検証、全結合37.739秒と最終修正の実TTY6.057秒、fresh最終R1 SHOULD1を回帰の赤→緑で解消しR2追加0。T9.04.agent-schedule-extensionsだけを加算し、142/225段階。Vueグラフの新規pane・任意監督はT13.03.other-controlsの次の利用操作として継続する。 [証拠](../20261204-native-interactive-agent-providers/test-result.md) [受入範囲](../20261204-native-interactive-agent-providers/acceptance-scope.md)

**Linux通常Webグラフのペイン追加・初期担当名・任意監督を受入。** current contractのWeb/TUI、確認、段階別結果、現在端末への移動、失敗後の同pane続行、結果保持/再接続と通常保存を確認。最終製品8925cbbb/fixture df3e5de8、253単体・契約+TTY2群+browser3件、fresh独立最終指摘0。T13.03.other-controlsの残る配置/work binding等は未受入なので、固定重み82.7%・45/67・142/225を維持し自律継続する。[証拠](../20261204-native-web-graph-pane-create/test-result.md) [範囲](../20261204-native-web-graph-pane-create/acceptance-scope.md)

**Linux通常Webの別tabへの端末移動を受入。** 既存Rust/TUIのmove ownerを通常HTTPへつなぎ、atomic画面read、Vue確認/一回確定/unknown保持/再接続後Verifyを実装。同UUID/runの入出力、source tab/workspace閉鎖と通常再起動の配置、確認/完了の自然focusを確認。191 unique、正式外部WTとfocus実RED→GREEN、fresh最終R1 SHOULD1解消/R2追加0。最終製品feba707d。T13.03.other-controlsの同tab内配置等が残るため82.7%・45/67・142/225の固定基準を維持して自律継続する。[検証](../20261204-native-web-pane-transfer/test-result.md) [範囲](../20261204-native-web-pane-transfer/acceptance-scope.md)

**Linux通常Webの同tab内配置を受入。** 既存ownerを公開し、入替え・辺移動・明示置換をVueへ結線した。同UUID/runと全存続出力、停止sourceの見出し、通常再起動後の配置、応答喪失と再接続後Verifyを実ブラウザで確認。Rust3/Web191/browser4の198 unique、fresh独立最終0。最終製品e2d2ccc8/fixture43c03051。workspace命名・順・手動group等の実在する残管理を次に照合し、架空のwork binding GUIは増やさない。固定T13.03.other-controlsは未完了のため82.7%・45/67・142/225を維持し自律継続する。[検証](../20261205-native-web-pane-arrangement/test-result.md) [範囲](../20261205-native-web-pane-arrangement/acceptance-scope.md)
