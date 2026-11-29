# テスト結果: 進捗算定

## 実行と範囲

主担当が台帳67行/223段階/198参照の実在、各weight和1、ID/title/参照行、既存受入根拠を直接確認し、固定したPythonスクリプトで19の正常・異常・比較シナリオを実行。初回19件は成功。T2点検修正後、同19件を再実行して全成功（重複加算しない）。現在JSONは親参照行番号だけ更新し、定義・weight・status・evidenceが不変であることを確認した。最終コードの追加差分はrendererの表示だけで、正式報告checkと最終JSON比較も成功。 [全ログ](evidence/verification.json)

- 重み: 500999/9240行相当を67で割り80.9263746204%、表示80.9%。
- 完全45/67=67.1641791045%、表示67.2%。部分20、未受入2、受入済128/223段階（生の段階件数を率の分母にしない）。
- 正常集計、前回同版、前回参照行移動、仮受入1/2加点、13種類の不正入力拒否、同scope細分化同点、誤った細分化の比較不能/手動監査を確認。
- 仮受入はrepo内一時証跡だけで、製品受入には使っていない。基準版改訂の意味的な承認は担当と独立レビューが旧新scopeと対応表を直接照合する。

## 失敗の証跡と回帰

T2独立点検で、親台帳に新規行を追加したとき過去入力の比較が失敗する条件を発見。現行の厳密照合と過去の元67ID照合を分離した。新68行と旧67行の正例成功後、直した条件だけ旧条件へ戻して同じfixtureを実行。意図した失敗を保存した。

```text
$ python3 scripts/migration-progress.py --data <一時68行JSON> --previous docs/migration/progress.json --json
error: parent IDs mismatch: missing=['T14.01'], extra=[]
exit 1
```

実argvと全出力はverification.jsonに保存。scriptを実cmp0で復元し、同じ修正済み正例でexit0。親台帳も実cmp0で復元し、両SHAを保存した。この負対照を追加成功件数には数えない。新領域の回帰は1件。

## 受け入れ基準

- AC1: 67ID/固定重み、旧45/19/3と最新45/20/2の公開訂正根拠を照合。
- AC2: 正式値と試験用1/2加点を正確な分数で確認。
- AC3: 無根拠・重複・weight・同版定義変更を拒否。等価splitは同点、誤splitは基準改訂として承認しない手動監査対象と明記。
- AC4: 報告生成と--check、OS/入口・未知/未棚卸し境界、初版再算定と版跨比較不能の表示を照合。
- AC5: 親/AGENTS/policyから台帳・報告・前回取得と比較の手順へ結線。

## 起動確認（smoke）

初回はコミット61c62121の別worktree `/workspaces/sodashiitsu-rust-progress-smoke-61c62121` で、Markdown/JSON/旧JSON比較と正式aidev smokeを実行。参照するscript/data/report/親台帳のコミット内容とSHAを照合した。古い報告の数値をずらすと--checkが意図した失敗を返し、実cmp復元後の同じ--checkは成功。設定も実cmp0で元SHAへ復元。 [記録](evidence/outside-smoke.json)

```text
smoke: 20261129-native-migration-progress
$ cd /workspaces/sodashiitsu-rust-progress-smoke-61c62121 && python3 scripts/migration-progress.py --check
OK: 受入重み 54.22/67 (80.9%）、完全受入 45/67 (67.2%)。行内訳: 完全 45、部分 20、未受入 2。段階: 受入済み 128/223 件（件数は参考値。重み率の分母は行数）
smoke: pass (exit 0)
```

不正な生成報告の生出力（exit1）:

```text
error: progress.md: generated section differs from ledger
```

19入力・比較シナリオ＋新領域回帰1＋外部起動の一連確認1＝重複除外21検証が成功。意図した負例と同正例の再実行を成功件数へ追加しない。

## 未検証の穴

製品コード/稼働サービスへ変更なし。製品の再ビルド・全量試験は対象外。残工数・納期の推定や未検証機能の新規受入は行っていない。台帳のscopeと受入証拠の意味は機械的なファイル存在検査だけでは判定できず独立レビューも必要。分類の等重みと分類間の一部重複を引き継ぐため工数比ではない。

## 最終レビュー後の行weight回帰

最終R1should1に対応し、各行のweightが必須1/1であることを検査。2/1を拒否する一条件テストは修正済みで成功、追加2行だけ除去した負対照で実assert失敗した。

```text
$ python3 .git/aidev-notification-fixtures/migration-progress-primary/check-row-weight.py
{
  "baseline": "2026-11-29-v1",
  "as_of": "2026-11-29",
  "accepted_weight": "500999/9240",
  "rows": 67,
  "complete_rows": 45,
  "partial_rows": 20,
  "unaccepted_rows": 2,
  "accepted_milestones": 128,
  "total_milestones": 223,
  "accepted_percent": 80.92637462040447,
  "complete_percent": 67.16417910447761
}
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/migration-progress-primary/check-row-weight.py", line 15, in <module>
    assert result.returncode != 0 and b'row weight must be 1/1' in result.stderr, 'regression: changed row weight was accepted'
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: regression: changed row weight was accepted
exit 1
```

実cmp0で復元後、同じ正例が成功。正式台帳・現在値は不変。旧19ケースも修正後に再実行して全成功。新しい回帰は1件で、負対照や再実行を成功数に重複加算しない。合計は22検証（外部起動は修正候補b11f0823で再確認済み）。

修正コミットb11f0823の別worktreeでもMarkdown/JSON/前回比較・不正生成報告の検出と復元・正式smokeが全成功。 [再起動記録](evidence/outside-smoke-r2.json)

```text
smoke: 20261129-native-migration-progress
$ cd /workspaces/sodashiitsu-rust-progress-smoke-b11f0823 && python3 scripts/migration-progress.py --check
OK: 受入重み 54.22/67 (80.9%）、完全受入 45/67 (67.2%)。行内訳: 完全 45、部分 20、未受入 2。段階: 受入済み 128/223 件（件数は参考値。重み率の分母は行数）
smoke: pass (exit 0)
```

最終の重複除外22検証が成功、失敗0/skip0。意図した不正入力と負対照は成功の受入件数へ加算しない。
