# タスク: 拡張行codec

## 実装方針

小さな独立workとしてlibrary→CLI→smoke/docsで進める。subtask分割は不要。

## 作業順序と依存関係

下の `依存:` に従う。既存frame診断とoracleを維持して回帰を確認する。

## リスク / 留意点

heldBytesは実割当量ではない。tail上限だけでhost全体の逆圧とは扱わない。
CR/BOM/超過tailの復帰を原典fixtureに照合する（主担当）。

## テスト方針

148ケース/2199stepのgolden、実CLI file/hex、既存frame tests、fmt/clippy/release/隔離smoke。
T1/T2はprotocolと外部CLIなので独立taskcheck。T3の文書/scriptはcrossと最終reviewへまとめる（AGENTS.md）。
最終独立reviewは計画停止方針の全体文書への反映も確認し、修正には再reviewを行う。

## タスク

- [x] T1: stdのみの行codecとstepごとのoracle比較を追加する。
      対象: `crates/extension-host`（新規）、`Cargo.toml`, `Cargo.lock` / research A1/A3、fixtures/extension-lines.json
      依存: なし
      AC: AC1, AC2
      点検: 独立taskcheck。
- [x] T2: line-inspectを共有file/hex parserへ追加し実CLIを検証する。
      対象: `crates/sodactl/src/main.rs`, `crates/sodactl/tests/lines.rs`（新規） / research A2
      依存: T1
      AC: AC3
      点検: 独立taskcheck。
- [x] T3: 新入口のsmokeと文書を追加し、全体の計画停止方針を整合させる。
      対象: `scripts/smoke_lines.py`（新規）、`.aidev/config.yml`, `docs/compat.md`, `README.md`, `AGENTS.md`, 全体workのrequirements/design/architecture/tasks/decisions、`docs/migration/policy.md`
      依存: T1, T2
      AC: AC4
      点検: crossと最終独立review。実検証はtest工程で消化する。
