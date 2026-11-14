# Rust端末状態コアの段階受入

`sodashitsu-terminal`は有限入力の状態解析・採用試験用libraryです。実server/TUI/PTYへはまだ接続していません。

```sh
cargo test --locked -p sodashitsu-terminal
./scripts/smoke --terminal
```

`Session::new(Config)` / `new_with_context(Config, QueryContext)`、`write(&str)`、非reflow resize、borrowed view、不変checkpoint/restore、新batchへ戻すresetを提供します。通常/代替bufferのhistory/cell/行wrap/cursorを借用観測し、必要な時だけprojectionを所有できます。Nodeはfixture採取だけで、library/smokeの実行には不要です。

| 対象 | 成立範囲 |
|---|---|
| 文字幅 | frozen headless Unicode6/TUI Unicode11のscalar幅。grapheme/画像描画全体の保証ではない |
| 状態 | 属性/link/blink/overline/OSC8論理下線、mode45/DECSTR、非reflow resize、両buffer/historyと入力分割/checkpoint |
| query | DA/DSR/CPR/DECRQM/DECRQSS、色/pixel/appearanceの固定原典比較、順序と無応答。唯一のPTY応答所有者との実結線は次工程 |
| metadata | immutable snapshotのtitle/progress/cwd、設定・通知・path helperの比較。pathの存在やアクセス許可は調べない |
| 未移植 | 継続live/ANSI snapshot・history serializer/画像/ファイル/貼付け/clipboard/IME/PTYとの結線/handoff/ConPTY/UI/実OS検証 |

frozen HEADは176b20258b2082fa92b70abebc07e08e3023caef。原典oracle.jsonの47case、attributes-modes.jsonの92caseを保持し、query-metadata.jsonの133case×2幅profileでactive診断projection・応答の順序/有無・typed metadataが一致します。文字分割/内部checkpointは両buffer/history/flags/行wrap/mode/metadata/応答を比較します。pathは原典34に追加16を含む50caseをLinux上で両platformの字句処理として検査しています。Windows/macOSの実PTY/GUI検証の代わりではありません。

`known-differences.json`はこの133caseで残差ゼロを要求します。null cellと印字spaceはprojectionで同じ空白へ正規化しています。全hidden stateや未採取ANSIの全面互換を意味しません。Replica11は幅の選択です。応答の所有は別のResponseRole::Owner/Replicaで明示します（下記）。実TUIの画像filterやPTYとのownership結線は未移植です。Web/TUIの二重応答を防ぐ責務は今後の結線で維持します。

`take_responses()`は今回比較した互換応答を返します。旧take_native_responsesはdeprecated aliasです。未完成のlive/PTYへ直接つなぎません。QueryContextはPalette/Appearance/CwdPlatformの値で、update_contextは設定を変えるだけ、notify_appearance_may_have_changedは2031登録中の実際の明暗変更だけ通知します。queryは完了時点の設定を読みます。HexColorは入力#RRGGBBを検証し内部6桁のcaseを保持、不正は原典と同じ黒のfallbackです。

metadata()はprivate Arc<str>を共有するimmutable Metadataを返し、title()/progress()/cwd_hint()から読めます。titleは前後空白を保持、progressは原典のOSC9 body文字列です。無効OSC7はcwdをnull、無効OSC9;9は以前の値を維持します。識別子だけのOSC2はtitle空、OSC7はcwd nullにします。入力RISはmetadata/current contextを保持し2031を解除、DECSTRは2031も保持します。cursorBlink/convertEol optionsと描画overrideは別の寿命です。Session.resetは元寸法/初期context/空metadataへ戻す別の新batch操作です。

checkpointはprivate op journalを同じparserへ再生する内部形式で、ANSI/保存形式/WebSocketではありません。context変更/通知も順序を記録し、再生応答をopごとに排出、保存時点の未取得分だけ戻します。多数のcheckpoint/snapshotをcallerが保持する場合のメモリはcaller側にも残ります。

入力はUTF8文字列で、byte decoderは後続PTY層の責務です。Unicode C1 codepointを7bit表現へ変換し、ST以外は未完了stringを先に取消します。UTF8 continuation一般をC1扱いしません。制御列は複数writeの間でも保持します。累計UTF8入力は既定4MiB/最大64MiB、操作数65536/最大1M、history<=10000。requested各辺1..4096、内部幅>=2、visible面積<=1M、論理cell admissionはcols*(2*rows+history)、既定2M/最大48Mです。

admission拒否は状態を変更しません。共有response queueは64KiB/1024件、超過時は部分処理を伴うsticky Poisonedとなりresetまで変更/checkpointを拒否します。owned projectionはmetadataとコピーするtext/linkの論理payloadを先に数え8MiB超ならObservationBudget。選択OSC/DCS handlerには原典の10000000 UTF16 unit上限を適用します。raw parserの一時領域や既存Storageの各grid最大1000未使用行cache/Vec容量は論理admissionそのものではありません。sizeofやこれらの予算をRSS上限・削減率とは呼びません。継続liveの資源制御は別途必要です。

所有kernelはalacritty_terminal0.26.0（Apache-2.0、宣言MSRV1.85.0）、VTE0.15.0（Apache-2.0 OR MIT、宣言MSRV1.62.1）。std opt-in constructors/borrowed hooks/u32 main32-sub32、属性/行wrap/query stateを所有し、default/nativeと非stdを独立検査します。Cell16bytes/Row40bytesは今回Linux ABIでの観測で、他OSやRSSの保証ではありません。Cell flagsはu32、native_flags/native_mode_bits/ABI/optional serdeは製品wire/persistence形式ではありません。元wrappedはnative末尾cell marker診断、wrapped_from_previousが独立Row状態です。query callbackにhost/GUI/clipboardサービスは持たせません。

URL解析はurl2.5.8を固定。packageのMSRV1.63とlocked transitive graphの最低版は別で、workspaceはRust1.100を使用します。依存license/lock/追加28packageの記録はquery workのt4-dependencies.json、所有source/hash/patch/更新noticeはtools/compat/terminalとvendor内にあります。width/parameter契約のxterm MIT noticeも保持しています。

整形はcargo fmt -- --checkでworkspace memberを対象にします。--allは固定外部crateまで異なる規則で再整形するため付けません。foreign sourceはhash/patchで別途監査します。親T3は未完了。engine予備比較とcompact Cellの改善を反映し、次に継続session資源制御/役割の製品結線/追加ANSI・history wire/PTYとOS検証を進め、正式性能は親T12で判定します。


## セルの保持と意味

通常cellはchar・lower31 flags・native Color2個を16byteへ保持し、結合文字/underline color/hyperlink等がある場合だけArcのrare dataを共有します。pointerの整数化は行わず、COW/clone/drop/unwindの所有をprivate moduleへ閉じています。論理flag31は私的tagから分離して保持するため、native_flagsの全u32が保存されます。

native optional serdeは従来のc/fg/bg/flags/extraだけを読み書きし、私的tag/pointerは復元しません。NoneとSome(empty)も区別し、元の330caseで意味を比較します。これは製品の保存・移行形式の完成を意味しません。owned kernel内部のfg/bg/flagsはgetter/setterへ変わりますが、Session/CellRefの公開形は維持します。

省メモリ化の実測と限界は[エンジン比較](migration/terminal-engine-memory.md)に記録します。有限journalは引き続き存在し、live用の資源設計と正式server/TUI性能は未完了です。

## 応答の所有役割

既存`Session::new(config)`/`new_with_context(config, context)`は`ResponseRole::Owner`で、従来どおり互換queryと明暗の継続通知を返します。表示用の複製には`Session::new_with_role(config, ResponseRole::Replica)`または`new_with_context_and_role(config, context, role)`を使います。幅profileは役割と独立です。役割は途中変更できず、`response_role()`で確認できます。

Replicaは文字・属性・モード・metadataを解析し、compat query/明暗通知の返答生成を抑止します。native `PtyWrite`も受口で廃棄し、応答queueを消費しません。`take_responses()`と旧aliasは空で、問い合わせが多くても応答overflowのためにPoisonedにはなりません。有限input/operation/cell/projection予算は引き続き有効です。

checkpoint/restore/resetは役割を維持します。Replicaの明暗通知はoperation journalへ追加しないため、Ownerとのoperation数は必ずしも一致しません。元133caseを両幅・両役割・文字分割Replicaへ与え、各op後の両bufferの状態/native mode/metadata一致と、Ownerの元応答/Replicaの空応答を検証します。応答内部のlast-reported appearanceはrole間比較の対象外です。

これはサーバだけが応答するためのlibrary準備です。TUI/PTYの実結線と継続liveの資源制御は未完了で、finite Sessionをそのままlive paneへ接続できません。

Linuxのraw PTY primitivesは[独立adapter](pty.md)で採用試験を進めています。有限Sessionへ直接接続する許可ではなく、UTF8 streaming decoder・継続sessionの資源制御・ANSI再接続/保存と製品結線は後続です。
