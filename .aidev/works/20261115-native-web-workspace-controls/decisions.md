# 判断記録

## D1: 親T6をUI sliceとして継続
fbcc166で構造backendをlocal deliverし、Webの操作導線へ進む。current単一selected描画のままtab/pane整理を実用化し、空間同時描画/ratio/zoomは別leaf。手動tab/native dialog/明示buttonを採用し、dragや新store/依存を追加しない。一次UI規範と既存clientはrootが照合した。

## D2: 上流点検のfocus規則を統一
requirements R1ゼロ。design R1 must1はadd/split成功後focusの条件不一致で、同revision/readyの場合に限ると補正しR2ゼロ。architecture R1 must1は失敗時dialog内部focus/閉鎖後別focus維持の不足で、開閉・selectionRevision・focus移動を条件へ加えR2ゼロ。後者の規則はdesignにも反映。限度を増やさずtask/cross/finalで実装を点検する。

## D3: task分割とlocal着地
3task直列。T1/T2は重要taskcheck、test/docのみT3はcross。ユーザーのautonomous/各task local commit/最後のみpush/leaf後継続を適用。charterなし。formal性能/3OS/全T6受入はまだ行わない。

## D4: T1のcurrent通信
workspace操作の応答parserとClient.editを追加。単発POST/8KiB事前budget/epoch失効/true marker/ID衝突を確認。構造formの400をinvalid_inputとして可読化するため既存http写像へ400を追加。72unit/typecheck、重要taskcheck R1ゼロ。task文書R1 should1はbrowser pathの表記を統一しR2ゼロ。
