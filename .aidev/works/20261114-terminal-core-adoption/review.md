# レビュー記録: terminal core adoption

## 上流文書点検
requirements R1 0、design R1 should2（checkpoint Resultと応答再生）修正後R2 0、architecture R1 should1（effective寸法検査順）修正後R2 0、tasks R1 0。全件CLI記録後修正、rootが原典照合。

## タスク点検ログ
T1 fixtureはcross/finalへ集約。移設captureでoracle/widthsの全byte再生成一致を確認。

T2 R1 CHECK ok/FINDINGS0（codec_taskcheck）。rootがproduction owned copyと監査済みprototypeの全file一致を確認。

T3 R1 CHECK ok/FINDINGS0（cli_taskcheck）。5tests通過。Operation payloadは次T4のcheckpointで消費するためこの段階だけdead_code warningあり、抑制なし。

T4 R1 0、root自己点検D3（owned projection増幅）追加後R2 0（request_raw_taskcheck）。8tests/clippy通過。fix-only負対照はprojectionの予算とrestore応答排出を各々除去して実test失敗、exact bytes/hash復旧後8tests再通過。negative-*.txt/evidence/t4-negative-controls.json参照。
