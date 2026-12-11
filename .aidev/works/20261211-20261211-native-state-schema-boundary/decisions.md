# 判断ログ（autonomous）: 通常更新時の状態スキーマ境界の正式受入（T11.03.future-schema）

## D1: 既存 fail-closed 実装の正式検証と非互換救済の排除
- 判断: `sodashitsu-domain`・`sodashitsu-persist`・`sodashitsu-server` はすでに `schema_version != 1`・未知フィールド・破損 JSON を fail-closed 拒否し元ファイルを保護する設計のため、製品コードへ旧形式推測・自動変換を追加せず、単体試験と固定 release バイナリー実起動スモーク（`scripts/smoke_state_schema_boundary.py`）で `T11.03.future-schema` を正式受入する。
- 根拠: `AGENTS.md`（unknown version/不正 shape は拒否し旧 format を推測救済しない、既存の型・API・試験を再利用する）。

## D2: 所有者検査テストの実 UID 実行
- 判断: `sodashitsu-persist` の `final_directory_open_observes_symlink_retarget_before_open` は sandbox user namespace 上で UID 変化により失敗するため、`AGENTS.md` の所有者検査テスト規定に従い実 UID 環境で `sodashitsu-persist --all-features` を実行し 77/77 PASS を確認した。
- 根拠: `AGENTS.md`（所有者を検査するテストは user namespace による UID の変化を避ける）。

## D3: 進捗台帳のベースライン定義維持
- 判断: `docs/migration/progress.json` は `T11.03.future-schema` の `status`・`evidence`・`progressNote` のみ更新し、ベースライン定義（`note`・`legacyStatus`・`weight`）を変更せず `migration-progress.py --check --previous` で検証する。
- 根拠: `AGENTS.md`（基準変更による再算定を実績増分としない）。
