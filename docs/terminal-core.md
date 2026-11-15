# Rust端末状態コア

`sodashitsu-terminal`は有限入力のnative端末状態libraryです。実server/TUI/live PTYには未接続です。旧幅profile/table、xterm専用Params/Mirror callback/opt-in、旧metadata/path/固定query再現とaliasを削除しました。標準UTF8/VT、通常native reflow/WRAPLINE、unicode-widthを直接使います。

```sh
cargo test --locked -p sodashitsu-terminal
./scripts/smoke --terminal
```

Configはcols/rows/scrollback/limits。Session::new/new_with_context、write、resize、borrowed view、checkpoint/restore/resetを提供します。checkpointは同じparserへ再生するprivate journalで、製品保存形式ではありません。保持するcheckpointのメモリはcaller側にも残ります。finite facadeを継続liveへそのまま接続しません。

OSCは64KiB/16fields、DECRQSS keyは16ASCIIbytes。OSCはBELまたは完全なST（ESC-backslash）、DCSは完全なSTでcommitし、CAN/SUB/不正ESC/超過は全messageを破棄して回復します。途中入力はcheckpointでも保持します。Unicode C1のESC再解釈、linkのunderline化、tabのspace化はしません。通常SGR/blink/overline・reverse-wrap45はnative状態で処理します。DECSTRは現在表示と座標を保つ通常subset、RISは動的状態をresetします。

QueryContextは型付きPalette/Rgb、Option<Appearance>、Option<CellPixels>です。pixelは正のu16寸法を明示した場合だけ返し、画面pixel積はu32で計算します。架空寸法や不正色の黒化はありません。色は現在override/host paletteから、DECRQSSは実SGR/scroll-region/cursor-styleから返し、未知keyはNACKです。2031購読と996問い合わせは実appearanceを使い、contextの明暗またはpalette変更を通知します。

Metadataはimmutable snapshotのtitle/progress/cwd。title4KiB/stack32、progress state0..4/percent0..100、cwd file URI16KiB（host保持）/現在OSのabsolute rawpath4KiBです。不正hintは前の正常値を維持し、FSを開く権限にはしません。RISはmetadata/購読/動的色を消してhost contextを保持し、Session.resetは初期context/寸法へ戻します。

ResponseRole::Owner/Replicaは応答所有です。通常constructorはOwner、複製はnew_with_role/new_with_context_and_roleでReplicaを明示します。Replicaは解析してもqueueを使わず、context/resize/checkpoint/reset後も役割を維持します。native kernelが生成した一時response Stringは破棄される場合があります。実PTY/Web/TUIの唯一の応答所有者への結線は後続です。

累計入力は既定4MiB/最大64MiB、操作数65536/最大1M、history最大10000。requested各辺1..4096、内部幅2以上、visible面積1M以下、cell admissionはcols*(2*rows+history)、既定2M/最大48M。拒否はstateを変えません。応答64KiB/1024件のoverflowはsticky Poisonedでresetが必要です。owned projection論理payloadは8MiB以内。実RSS上限ではありません。

通常Cellは16bytes、追加属性は必要時だけArcで共有します。private storageのprovenance/COW/clone/drop/unwindとRowのsafe Vec swapを保持し、所有9試験を通しました。sizeofは正式製品性能の代用ではありません。結合文字/全角/現行emoji、native parser/state/metadata/query、予算/role/replayを手製35試験で確認しました。通常LNMのC0/ESC D分離、CSI 1 Jの境界とpixel積の回帰はfix-only負対照/復元/再buildで検証済みです。

所有kernelはalacritty_terminal0.26.0/VTE0.15.0、license/manifestsはthird_partyに保持します。使わない旧oracle/tools/fixture/hashpatch台帳は削除しました。出所はnative-engine workのupstream hash記録とGit差分に残します。通常VTの対応は全ANSI/画像/clipboard/IME対応の保証ではありません。

[メモリ比較](migration/terminal-engine-memory.md)の数値は過去の有限engine測定です。live/保存/他OS/正式server+TUI性能は未完了。[PTY](pty.md)も参照してください。整形はcargo fmt -- --check（--allなし）です。
