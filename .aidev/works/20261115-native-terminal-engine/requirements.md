# 要件: native端末parser/state/queryへ直接切替

## 背景 / 課題
利用者は初回移行・互換処理を不要と指定。幅はd02a0daでnativeへ統一済みだが、owned VTE/kernel/facadeにはxterm専用parser/状態/応答とJS文字列/pathのquirk再現が残る。charterなし、親native-sodashitsu T3の継続。

## 目的 / ゴール
新規Rust端末がnativeのUTF8/VT処理と現行host contextを使い、旧xtermモードやMirror adapter/旧aliasを持たず、通常の端末・metadata・応答所有・有界性とcompact Cellを保つ状態。

## ユーザーストーリー
- US1: 新規利用者として旧Nodeの癖を再現する処理なしで通常の端末を使いたい。不要な分岐と保守対象を減らせるから。（AC1, AC2）
- US2: 利用者としてCLI/TUIの色・作業ディレクトリ・進捗と問い合わせを正しく表示したい。互換整理のために必要機能や応答所有/資源制限を失いたくないから。（AC2, AC3）

## 対象範囲
owned VTE/kernelのxterm opt-in/Params/hook/Mirror events/状態quirk、facade query/metadata/UTF16やJS trim/path再現、take_native_responses alias/旧projection再現を削除。native parser/kernelと通常のtyped通知・実contextによる応答へ全producer/consumerを同時直接切替する。旧oracle試験はcurrent正負へ置換。Cell16byteの所有・通常VT/Unicode/色/link/モード/両buffer/history・checkpoint/有限資源/OwnerReplicaは維持する。

旧tools/compat/台帳/不要fixture/source hash-patchの包括物理整理は動作切替後の独立cleanup leaf。残存を明記、親T3はその後まで閉じない。live PTY/画像/clipboard/IME/製品結線/他OS/正式性能は親後続。converter/旧API alias/旧型bridgeは作らない。

## 機能 / 非機能要件
- F1: native VTE params/UTF8 byte処理を使い、旧32bit Params/JS C1再処理/UTF16/string/path/metadataのquirkを削除する。通常CSI/OSC/DCS処理と有限量・cancel/overflow後の回復を検証する。
- F2: native VT stateを採用し、旧cursor save/restore/SGR/erase/wrap/resetの一致分岐を削除。通常のblink/overline等の属性とハイパーリンクは現行機能として維持、compact16byte Cellを損なわない。
- F3: DA/DSR/CPR/DECRQM/DECRQSS、色/pixel/明暗の通常問い合わせ・通知を現行のtyped contextとstateから扱う。pixelはhostが実値を与えた場合だけ応答し、9x17等の架空固定値を返さない。unknown/不正入力を成功値へ読み替えない。
- F4: title/cwd/progressは有界な現行metadataへ。cwdは通知されたhintで、FS/URLを開く権限にしない。JS trim・BOM救済・無効URLからの旧fallback・不正値の黒化等を持たない。
- F5: Ownerだけが応答し、Replicaはquery queueを使わない。accepted journal/checkpoint/context/resize/resetと入力/応答/観測予算を維持。OS操作やclipboard読み出しをparser callback内で実行しない。
- F6: full/autonomous aidev、root実装/一次資料照合、重要taskcheck/cross/fresh final/committed外部smoke、task別local commit、途中pushなし、元repo/稼働環境/実state不変更。

## 完了条件
- [ ] AC1: 製品sourceに旧xterm opt-in/Params/Mirror adapter/legacy alias/JS quirkへの実行依存がなく、全consumerがcurrent native経路を使う。残るdead artifact cleanup範囲を明記。
- [ ] AC2: native正負入力・Unicode/属性/リンク/モード/両buffer/history/resize/部分入力/取消/overflow回復/checkpoint/Cell16byteが通る。旧oracle一致を現在の受入に使わない。
- [ ] AC3: 現在の色/実pixel/明暗/query/typed metadataとOwnerReplica/有限予算が通り、全consumer static/production端末とprobe/外部smoke/独立review/local着地に成功。親T3と全製品は未完了として継続する。

## 未確定事項 / 調査
rootがupstream pinned native sourceとowned差分、全query/metadata/shape/probe consumer、VT/OSC/progress/appearanceの一次仕様を直読して境界と現行typed model/予算/エラー/resetをdesign/architectureで確定する。責務を跨ぐためarchitectureを実施する。
