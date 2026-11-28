# レビュー: 通常TUIの接続先選択と遠隔端末

## 主担当の直接照合

T1 の初稿で、遠隔 Endpoint の `local=None` に対し、既存の画像uploadなど `send` を経由しない helper が `connect_http` から A の TCP へ落ち得ることを確認した。T1 に遠隔の従来HTTP経路を接続前に拒否する修正と、実TCP listenerへ到達しない回帰fixtureを依頼した。owned scoped GETだけは既存のprivate Unix socketを直接使う。修正後の source を主担当が直読した。これは独立点検の指摘件数には混ぜない。

主担当は固定TypeScriptの機器切替・状態破棄と現行Rustの資格・scope/物理接続・pane/runの経路を直接確認し、PNG/TTY等の既存所有と接続先の所有を区別した。参照SHAと到達確認はresearchのevidenceに保存済み。

## タスク点検ログ

- T1 R1: 独立 Terra medium が T1 の接続契約の差分だけを点検し、`CHECK: ok / FINDINGS: 0`。型付き経路、資格とbinding、HTTP所有、遠隔のAへのfallback拒否、復帰証明を対象とした。その後、主担当が全ソースを凍結して一次照合し、management-client loopback 5件、TUI171件、実private lease失効1件、製品ビルドを検証した。通常起動の実SSH結合はv7の5ケース、v8のpicker中Transport取消復旧が合格。T1を完了としてローカルコミットする。

- [must][conv:-] machine.rs:769 一覧取得失敗を取消として扱い、切断先からLocalを選べない / 対応: T2 R1、修正済み。
- [must][conv:-] tab.rs:457 初回描画・ACK待ちのguardがEscを即時反映しない / 対応: T2 R1、修正済み。
- [must][conv:-] machine.rs:647 一覧と切断画面がresizeだけでは再描画されない / 対応: T2 R1、修正済み。
- [should][conv:-] machine.rs:765 候補の取得・接続失敗と利用者の取消を区別して表示しない / 対応: T2 R1、修正済み。
- [should][conv:-] machine.rs:787 同名の機器を短いIDで区別できない / 対応: T2 R1、修正済み。

T2実装者の凍結後の自己点検でも、同世代の一時offlineをMachineChangedとして自動復旧を打ち切る分類を発見した。独立点検件数には混ぜず、Unavailableとの分類を修正する。同一Target・異realmの遅延ACK/inputのViewer fixtureも未実装のため補完を依頼した。いずれもCargo・製品実行前のソース点検であり、試験合格とは扱わない。

- [must][conv:-] input.rs:466 / machine.rs:589 再接続待ちのOverlay::MachineでCtrl+B mを破棄し、一覧へ移れない / 対応: T2 R2、修正済み。
- [should][conv:-] machine.rs:197,255 切断状態から候補を選び初回描画を取り消すと、元の認証失効・入力結果不明の理由を汎用文言へ置き換える / 対応: T2 R2、修正済み。

R2の上限2回を増やさず、最小修正後の確認はcrossと独立最終レビューへ渡す。R1の5件はソース修正済みでR2は上記2件を指摘した。実装者の追加自己点検で、未準備backlogのmのeligibilityも補強する。追加fixtureは別のTerra mediumに委譲し、製品にはテスト用UUID注入を加えない。

T2の最小修正後、v8の171件と通常GUI・picker中のTransport取消復旧が合格した。v7のfaults/state-dir/empty-a/cancelも合格し、v8同条件の直列確認も全件合格。R1/R2の各指摘に対するソースと全体の不変条件の独立確認は、上限方針どおりcrossとfresh finalへ渡す。v6正常退出の画面上書きは実測対照で原因を確認してD8、picker中の物理切断はv7で再現してD9に記録した。

## 横断点検 cross R1

独立Terra mediumの新しいcontextで、9a782344→40c3df0eをタスク間の不変条件に限って点検した。機器binding・HTTP/WS・run、Viewerの状態・入力/描画ACK、取消と失効、実SSH証跡の境界を確認し、次の形式で指摘0件。CLIにreport済み。T1/T2の個別指摘件数へ加算しない。

```text
CHECK: ok
FINDINGS: 0
```

## 独立最終レビュー R1

実装・crossとは別の新しいTerra mediumのcontextが、9a782344→462c48c5の全差分を要件・価値・正確性・規約・保守性で点検した。接続/入力の所有、取消と復帰、D3/4/5/6/8/9、実SSH・実画面の証明範囲を確認し、次の形式で指摘0件。rootが担当した一次source・依存の直接照合を委譲し直さず、追加の製品実行は行っていない。

```text
CHECK: ok
FINDINGS: 0
```

`aidev coverage` は11/11、gap=0、AC driftなし。最終レビュー後の変更は記録・親台帳・レビューガイドだけで、製品/fixtureは固定v8のまま。全体像と境界を説明するwalkthroughを作成する。

## PRレビュー（人間）

未実施。ユーザー指定に従ってタスク単位のローカル履歴を維持し、移行全体の完了まではpush/PRを行わない。このleafの完了で作業を停止しない。
