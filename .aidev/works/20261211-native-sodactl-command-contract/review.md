# レビュー記録: sodactl 対応コマンド全体の契約・利用手順照合（T9.01.command-contract）

## 工程点検ログ（doccheck）
- requirements R1: findings=0（pass）
- design R1: findings=2（AC2 の管理コマンド 8 種網羅、AC3 単一行 JSON 表現統一）→ 修正 → R2: findings=0（pass）
- tasks R1: findings=1（AC4 をスモーク実測後の T2 へ寄せて順序整合）→ 修正 → R2: findings=0（pass）

## タスク点検ログ（taskcheck）
- cross R1:
  - Should `scripts/smoke_sodactl_command_contract.py:130-135` — 非 loopback HTTP URL 拒否試験の `SODA_SESSION` を構文上有効な 43 文字 base64url（`"A" * 43`）へ変更し、エラー本文に URL/HTTPS/loopback 拒否が含まれることを明示検証へ修正。
  - Nit `requirements.md` / `design.md` — `sodactl login` の成功出力記述を実契約（43 文字セッション値 1 行）へ統一。
- cross R2: findings=0（pass — R1 指摘 2 件の修正完了を確認）

## 最終独立レビュー（fresh final）
R1（`T9.01 Fresh Final Reviewer` / `40a90ef8-8f42-496e-8e0b-a2f4c00ad684`）: `VERDICT: request_changes`（`MUST: 1 / SHOULD: 0 / NIT: 2`）
- [must] `test-result.md:6,18` — `crates/sodactl/src/agent_integrations.rs` だけの仮戻しで更新済み `status_table_and_json` が失敗することの生出力・復元証跡を追加する [conv:regression-negative-control!]
- [nit] `docs/sodactl.md:8` — `export SODA_SESSION=...` へ修正 [conv:-]
- [nit] `test-result.md:3-8` — 対象 HEAD と作業ツリー状態を明記 [conv:-]
R2（`T9.01 Fresh Final Reviewer` / `40a90ef8-8f42-496e-8e0b-a2f4c00ad684`）: `VERDICT: approve`（`MUST: 0 / SHOULD: 0 / NIT: 0` — R1 の MUST 1・NIT 2 の解消および負対照復元 SHA/mode 一致を確認）
