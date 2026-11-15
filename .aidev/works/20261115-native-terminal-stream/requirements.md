# 要件: native端末の継続配信と再接続

## 背景 / 課題
親T4は新規server/認証/HTTP/WS/TLS/CLI、親T5の最初の2sliceは継続端末/実PTYとworkspace/PTY操作を40e91acまでで実装・検証した。現在のWSはstate_readだけで、端末出力を継続配信せず、HTTPのvisible textは色/全buffer/途中parser状態を復元するsnapshotではない。Vueへ結線する前に現在のnative stream契約を成立させる。charterなし。

## 目的 / ゴール
認証した利用者が新規Rust管理paneを購読して出力を連続表示し、切断後も同じUUID/runを現在の端末状態から再開できる状態。遅い接続や失効・resize・再起動で、出力を黙って失ったり古いpane runへ入力したりしない。全処理は現行Rust状態の通常機能で、旧Node/state/PTY/sessionを取り込まない。

## ユーザーストーリー
- US1: 利用者としてshell/agentの出力をリアルタイムに読み操作したい。HTTPの手動再読取りでは日常操作できないから。（AC1,AC2）
- US2: 利用者として接続が切れても今の画面/履歴/色/代替画面・入力modeを再取得して続けたい。実行中processを再起動せず作業を続けるため。（AC2,AC3）
- US3: 利用者として遅い接続/失効/古いrunの入力を明示的に拒否してほしい。接続差し替えや再起動後の新processへ古い操作を誤送信したくないから。（AC3,AC4,AC5）

## 対象 / 対象外
現行native terminal stateを表す有界snapshot、端末継続出力/状態/終了・domain変更のWS配信、購読/解除・再接続、snapshotと後続出力の原子境界、run/sequenceを用いた古い更新・入力の拒否、認証/失効/停止と有限queue、実WS/TLS/PTY受入と利用手順。通常VT/UTF8/色/属性/cursor/履歴/代替画面/入力mode/metadataと途中sequenceを扱う。現在のHTTP操作・read-only CLIも同じ所有者へ直接接続する。

Vue画面の実装は次T6、TUI/desktopは後続。画像・clipboard・IME/agent file uploadの全機能は対応する親feature workで検証し、本leafだけで画像を含む親AC5全体の合格にはしない。旧xterm profile/serialize quirks/旧wire readerやNodeの引継ぎ導線は作らない。稼働環境/元repo/実state/credentialsは変更しない。

## 機能要件 / 制約
- F1: 現在のnative端末を復元できるsnapshotと継続更新を一つのcurrent契約で提供し、単なるvisible textを完全復元と偽装しない。色/SGR/scrollback/alt/cursor/mode/metadata、分割UTF8/VT/同期更新の途中状態を保持する。旧実装とのbyte一致を受入にしない。
- F2: snapshot取得と購読開始の間に出力を取り落とさず、同じrunの順序/重複/欠落を識別できる。queue/保持出力/並列/コピー/総frame/時間を有限にし、遅いclientは明示切断・resyncとして扱い、PTYや正常なclientを無期限に止めない。累計全output journalは保持しない。
- F3: Native UUID/runを明示し、同じpaneのstop/startとserver再起動、古い購読/sequence/入力を区別する。入力/resize等のcurrent操作も同じgrant/run境界を使い、無条件の自動再送やold-reader/fallbackを足さない。current producer/consumerを同時に更新する。
- F4: HTTP/WS/TLSの同じcurrent認証とHost-Origin、失効/admission fence、Server/PTY/query ownerとaccepted intent/shutdown settlementを維持。端末query応答は唯一のserver ownerからだけ送る。切断したbrowserがprocessを再起動/削除する意味にはしない。
- F5: 正常/異常WS・snapshot/出力・resize/exit/stop/run変更・slowreader/logout/globalstop/再接続をowned fixtureで確認。raw PTYのinvalid bytes/UTF8分割をchunkごとにlossy変換しない。複数clientが同じ実stateを観測できる。
- F6: root実装/一次照合、full autonomous aidev、重要taskcheck/cross/fresh final、task毎localcommit、最後までpush無し。数十file以内のsliceで進め、終わったらVueへ継続。正式OS/性能は親後続で未測定を合格にしない。

## 完了条件
- [ ] AC1: release serverの認証済WS/WSSから実paneを購読し、連続出力/状態/終了・domain変更を受け取る。現在のRust binary/JSON envelopeを直接使用し旧wire別名なし。
- [ ] AC2: 手製native VT/UTF8/色/属性/履歴/alt/cursor/mode/metadata/途中sequence/syncを入力とし、購読snapshotと後続出力に欠落/二重適用がないことを確認。HTTP text取得と完全stream復元を区別する。
- [ ] AC3: 切断/再接続/resize/stop-start/server restartで同じUUIDと別run/sequenceを識別し、古い入力・購読を新runへ適用しない。接続を切っても実PTYは継続する。
- [ ] AC4: 有限queue/frame/memory/期限とslowreader/失効/途中取消/globalstopを正負で確認し、正常client/PTY/query/accepted保存の所有を壊さない。unknown/cancel/completeを区別する。
- [ ] AC5: scoped回帰/必要な負対照/全consumerstatic/release+committed外部smoke/独立review/local着地/docsと親T5の範囲を記録し、Vueへ継続。未検証の画像/OS/正式性能を合格扱いしない。

## 調査へ送る事項
actual native frames（Output/Inputはraw borrowed bytes、SnapshotのみUTF8）、LiveSession/kernel/VTE状態とsnapshot可能性、必要なsemantic mode/attribute、pending UTF8/VT/同期buffer、owner購読境界とslowclient queue、既存clientの入力/描画consumerとauth/stop/run。wireとsnapshotの選択は一次source/実現性を調べてdesignで確定する。research/architecture必須。
