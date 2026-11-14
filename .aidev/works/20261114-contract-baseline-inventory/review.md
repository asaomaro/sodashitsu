# レビュー: 契約台帳

## タスク点検ログ
- [must][conv:-] T1: output親directoryを境界検査前に作り得た。既存ancestorを解決して原典外を確認してから生成するよう修正。実CLIをfake referenceへ向けた回帰テストを追加。
- [should][conv:-] T1: installとrestore両方失敗時に旧backupも消していた。復元失敗時はbackupを保持してエラーへ場所を記録。filesystem rename fault注入で確認。
- [should][conv:-] T1: expectedの形/blockedとrow statusの不整合を通していた。出力の厳格なshape検査と状態整合を追加。
- [should][conv:-] T1: Python最適化時にassertが無効になって成功した。optimized実行を明示拒否する。
- 4修正とも修正部分だけ戻したnegative controlが失敗し、byte一致で復元後8testsが成功。rawはnegative-inventory-tools.txt。固定synthetic入力のvocabularyも検査側で独立定義した。
- [should][conv:-] T2: evidence rowのrequest_fixtureを既知pathと照合していなかった。完全一致を検証しmissing pathを拒否する回帰を追加。
- [should][conv:-] T2: evidence rowsを全削除してもmanifestがあれば通った。既知5証跡とrowの一対一対応を追加。2件とも旧checkerへ戻すnegative controlで失敗→byte一致復元後8tests成功（negative/fixed-inventory-links.txt）。
- [should][conv:-] T3: idleのwarmup/nominal interval/raw時刻が固定条件と異なってもeligibleになった。60秒/1秒を検証し、raw interval/最終時刻へ明示500msのscheduling toleranceを設ける。
- [should][conv:-] T3: targetGroupのrole除外/必要roleが不十分だった。server/TUIとdesktop群、product群のcanonical role集合を検証する。
- [should][conv:-] T3: loadの宣言rateだけで実採取窓を検証していなかった。16秒replayとinput start/end/drain/sample終端を対応付ける。
- [should][conv:-] T3: 非object root等がAttributeError exit1になった。object型を明示検査し不正はexit2へ統一。
- 主担当補足: 1秒sleep+readコストが蓄積しないようabsolute deadlineへ変更。5修正のnegative controlを修正部分だけ戻して失敗→byte一致復元後20tests pass（negative-inventory-perf.txt）。
- [should][conv:-] cross: AGENTSのsmoke案内に新--contractsを追加し、config/実入口と一致させた。

## 全体レビュー
ラウンド1: 実装担当とは別contextで要件/価値/正確性/規約/保守性を点検。must0/should2/nit0。
- [should][conv:-] WS rowのrequest_fixtureが固定NDJSON+method fragmentと一致するか検査していない。
- [should][conv:-] stabilityで30分の一定負荷/corpus/rate/drainの情報を要求していない。
- ラウンド1修正: WS fixture/fragmentの完全一致、stabilityの固定corpus/負荷/時刻/drainとraw sampling phaseを追加。修正部だけ旧版へ戻して回帰失敗→byte一致復元後pass（negative-inventory-final.txt）。

ラウンド2: 前回2件の修正と今回差分を独立reviewerが再点検。CHECK: ok / FINDINGS: 0。通算must0/should2/nit0、未解決0。

## 判定
W0の準備受入を通過。WSのservice契約/Rust実装、formal性能比較、OS実機、全体ACの完了ではない。W1a binary codecは既存独立workと今回smokeで実証済みなので、W0 deliver後に親T1/T2だけ受入更新する。人間reviewは未実施。途中pushせず次workへ継続する。
