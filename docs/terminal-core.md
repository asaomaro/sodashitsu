# Rust端末状態コア

`sodashitsu-terminal`は有限診断Sessionと継続入力LiveSessionを持つnative端末状態libraryです。実PTY結合probeは確認済み、製品serverのPTY ownerへ接続済みで、current WSのsemantic描画配信へ接続済みで、基本Vue adapterへ接続済みで、全機能UI/TUIは後続です。旧幅profile/table、xterm専用Params/Mirror callback/opt-in、旧metadata/path/固定query再現とaliasを削除しました。標準UTF8/VT、通常native reflow/WRAPLINE、unicode-widthを直接使います。

```sh
cargo test --release --locked -p sodashitsu-terminal
./scripts/smoke --terminal
./scripts/smoke --terminal-vendor
```

`--terminal-vendor` は Python 3.11 以上を使い、VTE の std/ANSI・no_std core・no_std/ANSI と kernel の既定機能（serde を含む）の単体試験を順に全件実行します。一時 workspace が現在の checkout のソースを参照し、既存の `CARGO_TARGET_DIR`（未指定時は checkout の `target`）を共有します。依存の取得が不要な環境では `CARGO_NET_OFFLINE=true` を指定できます。固定 lock は Kitty 画像検証時の隔離 workspace の lock に由来し、毎回 root lock の package identity と照合します。依存変更で一致しなくなった場合は隔離 workspace で lock を手動再生成し、root lock と照合して4構成を実行してから fixture を更新してください。

Configはcols/rows/scrollback/limits。Session::new/new_with_context、write、resize、borrowed view、checkpoint/restore/resetを提供します。checkpointは同じparserへ再生するprivate journalで、製品保存形式ではありません。保持するcheckpointのメモリはcaller側にも残ります。finite facadeの累計journalを継続liveへ接続しません。

LiveSession::new(LiveConfig, QueryContext, ResponseRole)は継続利用の入口です。raw byteのfeedをchunk間で同じparserへ渡し、UTF8をchunkごとに変換しません。入力journalや累計操作履歴を保持しないため、累計出力量による終了はありません。LiveConfigはcols/rows/scrollback/allocated_cells/max_chunk_bytesで、chunk既定8192・上限65536bytes、超過はChunkBudgetで無変更です。resize/update_contextも非journalの同じkernelへ反映します。view/metadata/take_responses/reset/role/health/validate_resize/finish_inputを提供し、finite checkpointは公開しません。

同期更新は最大2MiB、期限150msです。所有者はnext_deadline()で期限を取得し、出力がidleでもflush_expired(now)を駆動し、EOFではfinish_input()で期限前の同期更新も確定します。library自身はtimer taskを起動しません。同じcellの追加結合文字は64charまでで、超過は部分変更を含むPoisonedです。Owner/Replica両方を停止し、resetまでmutationを拒否します。通常Cell16byte/Arc COWを維持しています。grid/history/文字列/queue/projectionは有界ですが、allocator/RSSのhard capではありません。

実PTYの--terminal smokeは独立Python fixtureとRust所有者でUnicode/raw/query/resize/逆圧・再開/idle同期期限/正常終了/paused停止/FD不変を確認します。Pythonは試験fixtureだけの依存です。live query応答を取った後はcallerがbytesを所有し、PTY input Full時も捨てずに再送するか失敗を明示します。累計64MiB超/100万feed超/7万resize-contextとjournal0はrelease単体負荷試験で確認しています。

OSCは64KiB/16fields、DECRQSS keyは16ASCIIbytes。OSCはBELまたは完全なST（ESC-backslash）、DCSは完全なSTでcommitし、CAN/SUB/不正ESC/超過は全messageを破棄して回復します。途中入力はcheckpointでも保持します。Unicode C1のESC再解釈、linkのunderline化、tabのspace化はしません。通常SGR/blink/overline・reverse-wrap45はnative状態で処理します。DECSTRは現在表示と座標を保つ通常subset、RISは動的状態をresetします。

QueryContextは型付きPalette/Rgb、Option<Appearance>、Option<CellPixels>です。pixelは正のu16寸法を明示した場合だけ返し、画面pixel積はu32で計算します。架空寸法や不正色の黒化はありません。色は現在override/host paletteから、DECRQSSは実SGR/scroll-region/cursor-styleから返し、未知keyはNACKです。2031購読と996問い合わせは実appearanceを使い、contextの明暗またはpalette変更を通知します。

Metadataはimmutable snapshotのtitle/progress/cwd。title4KiB/stack32、progress state0..4/percent0..100、cwd file URI16KiB（host保持）/現在OSのabsolute rawpath4KiBです。不正hintは前の正常値を維持し、FSを開く権限にはしません。RISはmetadata/購読/動的色を消してhost contextを保持し、Session.resetは初期context/寸法へ戻します。

ResponseRole::Owner/Replicaは応答所有です。通常constructorはOwner、複製はnew_with_role/new_with_context_and_roleでReplicaを明示します。Replicaは解析してもqueueを使わず、context/resize/checkpoint/reset後も役割を維持します。native kernelが生成した一時response Stringは破棄される場合があります。実PTY probeで唯一の応答所有者を確認し、製品serverは唯一のquery ownerとして結線し、基本Vue描画へ接続済みで、全機能UI/TUIは後続です。

累計入力は既定4MiB/最大64MiB、操作数65536/最大1M、history最大10000。requested各辺1..4096、内部幅2以上、visible面積1M以下、cell admissionはcols*(2*rows+history)、既定2M/最大48M。拒否はstateを変えません。応答64KiB/1024件のoverflowはsticky Poisonedでresetが必要です。owned projection論理payloadは8MiB以内。実RSS上限ではありません。

通常Cellは16bytes、追加属性は必要時だけArcで共有します。private storageのprovenance/COW/clone/drop/unwindとRowのsafe Vec swapを保持し、所有9試験を通しました。sizeofは正式製品性能の代用ではありません。結合文字/全角/現行emoji、native parser/state/metadata/query、予算/role/replayとliveを手製42試験で確認しました。通常LNMのC0/ESC D分離、CSI 1 Jの境界とpixel積の回帰はfix-only負対照/復元/再buildで検証済みです。

所有kernelはalacritty_terminal0.26.0/VTE0.15.0、license/manifestsはthird_partyに保持します。使わない旧oracle/tools/fixture/hashpatch台帳は削除しました。出所はnative-engine workのupstream hash記録とGit差分に残します。通常VTの対応は全ANSI/画像/clipboard/IME対応の保証ではありません。

[メモリ比較](migration/terminal-engine-memory.md)の数値は過去の有限engine測定です。製品live結線/保存/他OS/正式server+TUI性能は未完了。[PTY](pty.md)も参照してください。整形はcargo fmt -- --check（--allなし）です。

RenderCacheはcurrent描画観測のlibraryです。両buffer/historyの行をUTF8文字列1本・columnごとのpacked長/幅・semantic style/link spansで表し、palette/cursor/input modes/title/cwd/progressも観測します。native flag数値やparser実行状態はwireへ出しません。途中UTF8/VT/REP/syncはserverの唯一のparserに残り、確定描画状態だけが更新されます。kitty keyboardはcurrent native機能として有効です。

変更のない行は内部stampでArcを再利用し、cacheは現在の両bufferの行だけを持ちます。RenderCache自体はtimer/PTY/購読を起動せず、呼び出し側が購読期間だけ所有します。既定のcopied row payloadはpane16MiB、複数cacheでRenderBudgetを共有すると全体128MiB。古いsnapshotが行を保持している間もchargeを保持し、最後のArcがdropされた時だけ枠を戻します。これはallocator/RSSの上限ではありません。観測予算の超過はObservationBudgetで、端末解析/query所有のhealthとは独立です。server ownerがcurrent WS購読期間だけcacheを所有し、同じparserからsnapshot/差分を配信します。

current RenderSnapshotはhost_paletteとlimitsも持ちます。QueryContextの基準RGB/256色とConfig由来の有効grid寸法/cell/履歴上限を公開し、frontendが独立の値を推測しないようにします。動的override paletteは別に保持し、host context変更もsame_displayの比較対象です。

semantic描画のcolumn契約では、width2のglyphの直後にはwidth0の継続cellを置き、孤立したwidth0を公開しません。ECH/ICH/DCH/ELなどの片側編集でraw gridに残る不完全なwide glyphの半分は、描画projectionでは空白1columnになります。raw parser状態・borrowed diagnosticsは変更しません。計測pass/生成passの両方でこの現在のcolumn表現を使い、変更行のcacheとcopied payload予算を維持します。現在のVue adapterは[ブラウザ画面](web.md)を参照してください。

Sixel は実セル寸法に基づいて完成画像を既存の画像セルと共有資産枠へ配置します。未終端・取消・期限切れ・寸法や処理予算超過は画像を確定せず、通常の端末入出力を継続します。対応範囲と実 CLI の検証方法は [Web の端末内画像](web.md#端末内の画像) を参照してください。
