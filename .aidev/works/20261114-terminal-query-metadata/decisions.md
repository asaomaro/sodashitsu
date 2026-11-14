# 決定記録

## D1: 既存parserのopt-in control拡張でquery/metadataを接続する
rootの133case/path50/整数・OSC・中断・C1の差を根拠とする。外側VT filterを増やすと二重の状態機械になるため採らず、元constructorとHandler既定dispatchを保持する。u32/区切り/成功理由は情報落ち前に取得する。ユーザー方針変更は不要。

## D2: context変更と通知をjournalに残しmetadataをcheap immutable snapshotにする
問い合わせ時点の配色/明暗とcheckpointの応答非重複を両立するため。大きいPaletteをOperation enumへinlineで置かず、metadataにArc<str>を使う。入力RISと新しいbatchのSession.resetを区別する。

## D3: 調査中にcursor option lifecycleを追加測定
research承認直後のdesignでquery cursorBlink optionのresetが不明だったため133番目の原典caseを採取。DECSTR/RIS後もoptionは保持されると確認しresearchとsources/baselineを更新。scope/ユーザー方針に変更はなく、設計の根拠を強めた。最終byte再採取をT1で行う。

## D4: mouseとcursor optionのresetを別stateとして設計する
query-mouse-transitionsの原典実測でDECSTR保持/RIS解除、query-option-lifecycleでcursorBlink optionは両reset後保持。構造設計に明記し、native描画フラグのresetでquery optionも消してしまわないようにする。
