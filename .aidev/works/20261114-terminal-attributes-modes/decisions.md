# 判断記録

## D1: 属性とreverse-wrapを次の独立片にする
前workの9残差のうち4caseを対象に、端末stateの互換を先に進める。query/metadata/live/ANSI/PTY等を同時に混ぜない。既存有限Sessionの段階制約を製品制限とせず、製品結線は未完了を維持する。技術的な補完方法はprimary調査後にdesignで選ぶ。ユーザー判断が必要な新方針変更は現時点で無い。

## D2: 小さい任意parser hookとkernel opt-inで補完
公開APIだけではoverline/DECSTRを呼び出せず、nativeはblink/45を保持しない。二重の制御列parserや別付けcell mapを採らず、vte0.15.0を3source+manifest/licenseの所有copyで固定し、既定falseなSGR hookと既定no-opのsoft-reset hookを加える。nativeのdefault dispatchは保持し、kernelの明示opt-in時だけ原典の属性/modeを扱う。原典の色引数の消費を既存parserへ委ね、SGR0/5/21/25/53/55のcolon付きも同じhookで扱う。prototype80/85・既定動作検査・全byte再生成を根拠とする。元core/依存のpinned sourceとpatchを保存して更新時に再比較する。

## D3: 段階consumerとimmutable baseline
T1は新fixture/captureをattributes-modesの別名で追加し、元47caseのoracle/captureをそのまま保持する。T4で新fixtureをactive matrixへ結線する。T3でFlagsがu32になる際、compileに必要なview.native_flagsの型同期だけを同taskへ含め、新属性/enableはT4へ残す。各taskの中間commitをcompile可能に保つための実装順調整で、scope追加や機能削減ではない。
