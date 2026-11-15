# 決定記録

## D1: 親T6の最初のbrowser利用導線を独立sliceへ
親T5完了を受け、ログイン/workspace/実端末の日常操作を先に成立させる。全Vueを一度に複製すると旧API依存/大量file/機能stubが混ざるため、現行Rust APIへ直接接続する独立surfaceとして進める。画像/フォーム/設定全体/レイアウト等は明示的に親後続へ残す。ユーザーのVue維持/Rust backend/互換移行code不在に沿う。full/autonomous、UI research必須、各task local commit、最後までpushなし。charterは存在しない。既承認の親T6からの継続で新しい方針確認は不要。

## D2: Vue + public xtermをcurrent描画/input widgetに使う
F3の実測を根拠に、native cellから生成した表示制御だけをxtermへ書き、serverだけがapp VTを解析する。独自DOM/canvas端末を最初から作る案は選択/IME/マウス/コピーの再実装範囲が広いため不採用。差分paintとpublic Unicode providerでnative幅を守り、backendへ旧quirk/profile/旧wire adapterを足さない。keyboardのnative flagsは固定xterm6任せにせず標準kitty encoderも用意する。default通常キーはwidgetの既存処理を使う。

## D3: current UIのための情報/入力契約と配信
host base paletteとnative cell/寸法limitsをcurrent snapshotへ直接追加し、UIが別の色や資源上限を推測しない。キーごとの新HTTP/TLS接続を避けるため、current WSのpane_inputへ有界base64url raw bytesとrunを渡し同じHub/owner fenceへ結線する。WS入力最大16KiB（input以外は1KiBのまま）、raw8KiB、input240/s/通常query20/s、ACKは送信済の数だけ。caller切断でもaccepted intentを捨てず、待機期限で結果不明はoutcome_unknownとして自動再送しない。backendはRust、Vue bundleは固定asset名でRustへ埋込み、compiled distとlicenseを追跡する。Nodeはbuild/testだけ。native dialogと通常button listを使い、端末からCtrl+Shift+MでUIへfocusを戻す。full/autonomousのroutine設計判断でuser gate不要。

## D4: 実装単位とfile規模
構造設計でfrontend package/typed client/public widget/固定compiled assets/license/browser試験/Rust配信を数え、product40〜45file程度を上限目安として4taskの通常commitへ分ける。最初の35という概算からgenerated/license/testを明示した分だけ更新する。UIは選択1paneの基本導線のみで、画像/複雑layout/他serviceは追加しない。共同browser検証が必要な中規模workなのでsubtask層は増やさない。

## D5: host palette試験のterminator前提を訂正
初回新render試験はRGB値自体は一致したが、BEL終端で送ったOSC queryに対してST終端を期待し1件失敗。現在native queryは受信terminatorを使うため、期待もBELへ直しqueryの画面色一致を検証する。productionの標準VT処理は変更しない。input_testsだけをfilterしたcargo実行ではintegration側が0件だったため、terminal_streamは別のunfiltered/scoped実行で実際の件数を確認する。

## D6: T2入力所有と回帰検証
T2独立点検1件を修正。選択変更でunsent queueだけ破棄し、同epochのactive入力予算はreplyまで維持する。初回回帰testは旧reply→再選択の順になり、再選択で負値も0へ戻してしまいfix-only negativeが成功したため無効と判断した。実際の競合順序（再選択完了→旧reply）へ訂正し、修正だけ外すと73728 bytesが通ってテスト失敗、exact bytes/SHA復元後には成功。生出力（無効試験も含む）とrestoration JSONはresearchに保管する。pnpm testへの余分な`--`で全48件が走った確認はscopedとは数えず、exec vitest run -tで1件の実行を確認した。
