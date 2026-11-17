# 実装方針

## D1: 工程配分 / actual結線
- scopeは親T2のまま。T1はactual caller/Source/有限resources、T2はHub/owner/physical IO、T3で初めてactual HTTPを公開する。T4の外部smokeはtest、fresh final/checkはreviewへ配分しcoding承認時は未checkを許す。child scopeの合格でDOMや親全ACを受入しない。
- global2のadmission leaseは受理Jobとactual blocking closureへ強参照で渡し、observer/ownerが消えても実IO終結前に資源を返さない。OperationPoolはIOの実数/settlementを担い、HubはIO awaitを持たない。current Source/actual authとrun/画面/foregroundはownerの最終採用で再検査する。
- 既存CallerGrantへはreadonly native-runtime一致照合だけを追加し、汎用FS/入力/拡張権限基盤を再構築しない。Sourceのapp instance epochをpaneへ流用せず、membership/PJ epochとHub/owner actual runを組み合わせる。

## D2: 頻度境界
- 親D4に従いglobal8開始/秒はT1 resourcesで既存Windowを使い、run間隔250msはT2 ownerで検査する。拒否はBusy、追加queue/IO無し。自動再試行や全pane pollを導入せず、前回の確認が古くなればunknown/staleとして利用者へ示す。
