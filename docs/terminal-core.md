# Rust端末状態コア

`sodashitsu-terminal`は有限入力の端末状態libraryです。実server/TUI/live PTYにはまだ接続していません。現在は単一のnative文字幅を使い、旧xterm Unicode6/11の幅profile API・固定table・kernel callbackは削除済みです。

```sh
cargo test --locked -p sodashitsu-terminal --test native_width --test response_role
./scripts/smoke --terminal
```

Configはcols/rows/scrollback/limitsです。文字幅はowned alacritty_terminalが既に使うunicode-widthの通常判定を用います。結合文字と全角spacerを保持し、幅選択や旧幅へのfallbackはありません。手製native入力でASCII・結合e+acute・漢字・現行emoji・分割feed・RIS・両buffer/history・resize/checkpointを確認しています。grapheme/画像描画全体の保証ではありません。

Session::new/new_with_context、write、非reflow resize、borrowed view、checkpoint/restore/resetを提供します。checkpointは同じparserへ再生するprivate journalで、製品保存形式や移行形式ではありません。保持するcheckpointのメモリはcaller側にも残ります。finite facadeを継続liveへそのまま接続しません。

ResponseRole::Owner/Replicaは文字幅とは別の応答所有です。通常constructorはOwner、複製はnew_with_role/new_with_context_and_roleでReplicaを明示します。Replicaも状態を解析しますが応答queueへ投入せず、context/resize/checkpoint/reset後も役割を維持します。多量の問い合わせを送っても応答overflowでpoisonしないことと、Owner/Replica/文字分割の通常状態一致をnative試験で確認しています。実PTY/Web/TUIの唯一の応答所有者への結線は後続です。

累計入力は既定4MiB/最大64MiB、操作数65536/最大1M、history最大10000です。requested各辺1..4096、内部幅は2以上、visible面積は1M以下。cell admissionはcols*(2*rows+history)、既定2M/最大48Mです。拒否はstateを変更しません。応答queueは64KiB/1024件、overflowはsticky Poisonedでresetが必要です。owned projectionの論理payloadは8MiB以内。allocatorやgrid cacheを含む実RSS上限の保証ではありません。

通常cellのchar・lower31 flags・Color2個を16bytesに収め、結合文字/underline color/hyperlink等がある場合だけArcのrare dataを共有します。private moduleでclone/drop/COW/unwindとpointer provenanceを扱い、幅変更ではこの構造に触れていません。今回のnative試験でもLinux ABIでCell16bytesを確認しました。sizeofは製品RAMや正式性能合格の代用にはしません。

## 端末整理の残り

幅以外のxterm state/query/parser/metadata quirk、旧take_native_responses alias、旧oracle matrixとtools/compat/台帳は親native-sodashitsu T3の後続leafで撤去します。現在のkernelにはblink/overline/reverse-wrap/query等の独自変更が残り、幅をnativeへ戻しただけで全体を標準化済みとは扱いません。通常VT・色・title/cwd・応答・画像/clipboard/IME等の必要機能は、新規仕様と正負試験を定義して残します。旧byte一致はcurrent受入条件ではありません。

所有kernelはalacritty_terminal0.26.0とVTE0.15.0です。license/manifestsはthird_partyに保持します。旧source hash/patch台帳も整理対象で、現在の幅削除後sourceと一致する監査資料としては使いません。parameter契約に使われるxterm noticeは当該codeの整理まで保持します。

有限engineの過去測定と現在probeの使い方は[メモリ比較](migration/terminal-engine-memory.md)、PTY primitiveは[PTY](pty.md)。製品live/ANSI再接続/保存、OS実機、正式server/TUI性能は未完了です。整形はcargo fmt -- --checkを使い、vendorまで再整形する--allは付けません。
