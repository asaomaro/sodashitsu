# 検証記録 — 別マシン起動依頼の専用通信契約

## 実行結果

製品コミット 32d4877 の外部worktree、専用の出力先とHOMEで配布プロファイルを実行した。マシンコア47件、専用契約6件、実ブリッジ1件の計54件が通過した。独立したコーデック実行体の往復1回と拒否5回も通過した。恒久のsmoke設定50件を同一のバイト列に復元し、隔離worktreeに追跡差分がないことを確認した。[全出力](external-machine-operator-protocol-r1.log) [検証情報](external-machine-operator-protocol-r1.json)

## 受け入れ基準ごとの判定

- AC1 pass — 対象のワークスペース、公開項目、最大4件、順とカーソル、不正な一覧を確認した。
- AC2 pass — 引受と照合の対象照合、受理時点のUTF-8の原文、最大長と引受値の厳密な往復を確認した。
- AC3 pass — 既存の3種と専用Openを区別する。初回は実ブリッジで通常HTTPのOpen受理と専用Openの拒否を確認した。能力の定義と公開契約の試験で現在の広告を確認し、本文と値が診断に出ないことも確かめた。
- AC4 pass — 未知欄・重複・位置配列、別操作・別対象、上限と最大エスケープを検証した。
- AC5 pass — 配布プロファイル、負対照、操作元から接続先の物理Actorと依頼の所有を確認する後続設計を記録した。

## 失敗の証跡

隔離worktreeで、引受応答が依頼IDと一致する条件だけを外した。誤った依頼の応答を拒否するテストのassertionが失敗した。差分を元のバイト列に復元し、追跡差分なし。製品コミットでは同じ試験を含む配布用検証が成功した。[負対照の実出力](negative-claim-id.log)

## 起動確認

```text
smoke: 20261119-native-machine-operator-protocol
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-core
smoke: pass (exit 0)
```

## 未検証の範囲

実際の引受の所有と状態変更、A/B認証からの呼出、実OpenSSHでの専用チャネル、Aの担当と画面の接続は後続で検証する。この工程の実ブリッジは既存経路の維持と専用Openの拒否を確認した。有効になる利用者向け入口は増えておらず、配布検証は登録済みの `--machine-core` を拡張した。

## 最終レビュー後の再確認

製品コミット a05c5df の隔離配布用で、Rust54件とコーデック実行6件が再び通過した。実際のHelloを読み、能力名 `operator-requests-v1` がなく、同じ物理リンクで専用Openの拒否後に通常の `GET /api/v1/state` へ200が返ることを確認した。設計に36バイトの外側ヘッダー、Openペイロード4 KiB、Dataペイロード16 KiB、複数フレームのUTF-8と本文のバイト数の扱いを記録した。タスクcrate全体の開発用45件も通過した。[配布用の全出力](external-machine-operator-protocol.log) [検証情報](external-machine-operator-protocol.json)

```text
smoke: 20261119-native-machine-operator-protocol
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-core
smoke: pass (exit 0)
```
