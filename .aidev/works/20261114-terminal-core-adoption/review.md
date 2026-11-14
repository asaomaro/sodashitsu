# レビュー記録: terminal core adoption

## 上流文書点検
requirements R1 0、design R1 should2（checkpoint Resultと応答再生）修正後R2 0、architecture R1 should1（effective寸法検査順）修正後R2 0、tasks R1 0。全件CLI記録後修正、rootが原典照合。

## タスク点検ログ
T1 fixtureはcross/finalへ集約。移設captureでoracle/widthsの全byte再生成一致を確認。

T2 R1 CHECK ok/FINDINGS0（codec_taskcheck）。rootがproduction owned copyと監査済みprototypeの全file一致を確認。

T3 R1 CHECK ok/FINDINGS0（cli_taskcheck）。5tests通過。Operation payloadは次T4のcheckpointで消費するためこの段階だけdead_code warningあり、抑制なし。

T4 R1 0、root自己点検D3（owned projection増幅）追加後R2 0（request_raw_taskcheck）。8tests/clippy通過。fix-only負対照はprojectionの予算とrestore応答排出を各々除去して実test失敗、exact bytes/hash復旧後8tests再通過。negative-*.txt/evidence/t4-negative-controls.json参照。

T5 fixture/比較tests/docs/smokeはcross/finalへ集約。11 Rust tests（全scalar幅/47case×2profile/split/checkpoint/異常系）、clippy、release terminal_smoke通過。原典license/bundle source map headerをrootが確認してMIT notice保持。親T3未完了を明記。

cross R1 CHECK ok/FINDINGS0（config_final_review）。実装taskを跨ぐ予算/width/観測/checkpoint/比較と制約の整合を点検済み。

## 独立最終レビュー
R1 controller_final_review（本workの実装を行っていない別コンテキスト）: CHECK ok / FINDINGS0。requirements/design/architecture/実装/比較/資源/manifest/smoke/制約の整合を点検。rootは原典との照合、第三者は内部実装レビューを担当。人間レビューは未実施。

## 残作業
有限Sessionは製品paneへ未接続。親T3は未完了。次に端末属性/mode/metadata/query・継続session・ANSI再接続互換、PTYとOS実機を別full/autonomous workで実装する。
