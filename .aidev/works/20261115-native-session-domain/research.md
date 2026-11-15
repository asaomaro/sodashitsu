# 調査: native session domain

## root確認 / アンカー
- A1: crates/domain/src/lib.rs SessionDocument::parse/normalize_numbers、schema.rs session/object/tab、scalars.rs 全体を直読。旧Zod schema/未知key除去/JS binary64/last-wins/任意文字列ID/旧shape救済がある。通常必要な部分は入力量上限とレイアウト/フォーカス/ID参照の検証で、旧Value readerの維持は不要。
- A2: rgの全consumerは同crate tests/session.rs、examples/session_smoke.rs、scripts/smoke --session、docs/session-domain.mdだけ。他crateはdomainをimportしていない。typed current snapshotへの直接置換が可能。
- A3: tools/compat/session/capture.mjsとoracle.jsonは旧SessionFile/Zodの比較専用。既存testとexampleはこれに依存するため同時にnative試験へ置換する。履歴は旧work/Gitに保持する。
- A4: root workspaceのuuid1.29.2はserde有効、serverはgetrandom0.4.3を使う。registry uuid Builder::from_random_bytes（先行auth work root直読済み）で16random bytesからv4を生成できる。domainもgetrandomを直接使い、生成失敗を返す。
- A5: scripts/smokeは--authをproduction featureで実行する専用早期経路、.aidev/config.ymlの現行入口はそれ1件。native --sessionもfixtureなしのproduction exampleへ置換して追加可能。

## 設計へ
公開Snapshotは構築用データ、検証済みSessionDocumentはprivate所有＋不変参照にする。parseはValue normalizerを通さずtyped serdeへ直接通す。optional参照のmissingを勝手にNoneにしないため、Option fieldにもrequired deserializerを適用する（wire上のnullはcurrent値として許可、欠落は拒否）。unknown field/重複keyは拒否する。

core型はsaved_ms、UUID workspace/tab/pane/split/groupとfocus。UUID全実体の重複・nil、各tabのlayout葉とpanesの一致、選択とzoomの所属、workspace active tab、group/focus整合を検査する。比率は有限(0,1)、layout深さと個数を有界にする。保存時の再採番はしない。サービス固有情報を旧形のまま保持する逃げ道Value/extra mapを作らない。

## 残る領域
実IOと復元/起動はnative親T4/T5。拡張view/assistant/sidebar高度設定は担当serviceでcurrent fieldを追加する。既存製品機能全体の受入・性能は親に残る。
