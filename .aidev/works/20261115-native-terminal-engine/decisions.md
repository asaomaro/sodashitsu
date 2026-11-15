# 決定記録

## D1: parser/kernel/facadeをnativeへatomic切替するfull/autonomous work
- 背景: xterm専用Params→Mirror query→facadeとstate modeが結合しており、部分的な型bridgeは旧処理を残す。
- 決定: 現行parser/native typed events/query/metadataへ直接切替。compactCellと通常VT機能を保持。旧artifactの包括削除は次leaf。
- 理由 / 代替案: flagを無効化するだけ/名前をnativeへ変えるだけにしない。元Node一致を受入にしない。
- 影響: 複数責務と有限所有を跨ぐためarchitecture必須。rootが実装と一次source確認を行い、独立contextは点検のみ。

## D2: normal機能と有限予算の現在policy
- 背景: root一次資料とpinned native sourceの照合で、旧queryには固定pixelや途中/cancelの早期commitがあった。
- 決定: OSC64KiB/16fields、DCS16ASCIIbytes、title4KiB/stack32、cwdURI16KiB/rawpath4KiB。typed RGB/optional real pixel/appearance、実stateのstatus応答、metadata hintの非権限、normalreflow/WRAPLINEへ。
- 理由 / 代替案: 不正値を旧成功値へ変換せず、通常VT/metadata/queryを残す。Replicaはqueueを使わず、native kernel生成済み一時値は破棄する。
- 影響: design/architectureに具体寿命と全consumer更新を定義。旧artifact包括削除は次leaf。pixelのu16積は実応答導入と一緒に修正・負対照。

## D3: T3は後続工程、幅の完了を全端末完成と扱わない
- 背景: parser/state/query/API変更と未使用tools/fixture/source auditの削除は独立seam。
- 決定: codingはT1/T2を承認し、T3はtest/review/deliver。次cleanup後に親T3を完了し、起動可能server/CLIへ進む。
- 影響: 途中push/全製品完了宣言なし。正式OS/性能と実liveは親後続。

## D4: DECSTRは一次manualのnormal subsetを明示する
- 背景: native VTEのCSI!p処理が不足しており、旧xterm opt-in hookを消すだけではnormal soft resetが失われる。
- 決定: VT510一次manualのcursor enable/insert-origin-autowrap/keypad-cursor/charset/SGR/margins/saved cursorをresetし、current表示と座標/hostcontext/metadata/2031は保持する。DA/DSRはnative/primary syntax、private CPRは2値。
- 理由 / 代替案: oldfake resetやMirror hookを戻さず、現行subsetと試験を定義する。
- 影響: T1の正常VT試験へ追加。完全なVT510機能全体の対応とは主張しない。

## D5: native restore後に未使用となったextra-only helperを撤去
- 背景: kernelのnative cursor restoreへ戻すと、storage.rsのcopy_extra_fromと専用1試験だけが未使用になった。これは旧xtermの「現在extraを保持し他属性だけrestore」用の処理で、native Cell cloneでは使わない。
- 決定: helperと専用試験だけを削除し、union/unsafe/provenance/COW/clone/drop/unwindや残る所有試験は変更しない。
- 理由 / 代替案: cfg/allowで使わない互換部品を隠さない。
- 影響: T1対象を明記、unplanned_lookups=1。旧専用test fileの実数は5へ訂正。compactCellのデータ構造は不変更。

## D6: native画面消去の境界修正
- 背景: T1独立点検R1で、pinned nativeへ戻したclear_screen Aboveが0始まりline=1の前行を消さない不具合を確認。
- 決定: 直前行を含む条件をline>0へ修正し、native手製回帰試験とfix-only負対照/再build正対照を追加する。
- 影響: T1の通常VT正確性として修正。旧Node一致のための分岐は加えない。

## D7: 通常LNMをnative newlineへ直接結線
- 背景: fresh final R1で、旧C0 hook削除後のLF/VT/FFがmode20を読むTerm::newlineではなくlinefeedへ入ると確認。
- 決定: ANSI executeの通常C0をnewlineへ接続。ESC Dはlinefeedのまま。設定/解除・3種類のC0/ESC Dを手製nativeで検証し、fix-only負対照/復元/再build正対照を追加する。
- 根拠: rootがpinned Term::newline/linefeedとXTerm一次ctlseqsのLNM set/reset/LF/FF本文を直読。web timeout後curl --compressedでHTMLを取得。互換opt-in hookは復活させない。
- 影響: current native35試験へ。修正commitを外部worktreeでterminal再smoke、fresh finalは修正差分再review。

## D8: 着地規模を実diffへ訂正
- 初回deliverのinsertions=1183は概算混入。d02a0da→fab2242の非.aidev numstatを再集計し32files/1177insertions/2312deletionsと確認、CLI approve deliverで訂正記録した。
