# 検証 — 担当MCPの固定プロジェクト読み取り

配布用コミット `1f203748f795737ad6966c2ba8f07b004f8ce60b` を外部の独立worktreeで、私用HOMEとTMPDIRを使ってreleaseビルドした。CLIのRust85件、サーバーのRust16件、Node.js SDK14件と、実OpenSSHの3シナリオが通過した。検証後、外部worktreeの追跡対象が未変更であることと、52件あるsmoke設定の復元をSHA-256で確認した。 [生ログ](external-machine-operator-project-file-mcp-r1.log) [実行証跡](external-machine-operator-project-file-mcp-r1.json)

| 条件 | 結果 |
| --- | --- |
| AC1 | 読む・一覧・検索の引数、応答ID、CLIと同じ応答型を検証した。64 KiBのUTF-8本文と検索上限付近のフレーム、部分結果も確認した。 |
| AC2 | Aの作業ルートと呼び出しディレクトリの同名データ、Bの隣接プロジェクトを除外した。親移動、絶対パス、別マシン・claimの指定、通常ペイン、切断済みの元担当を拒否した。held loginの失効後は成功・B由来の拒否とも返さず、部分送信済みではEOFにした。 |
| AC3 | RustとNode.jsの両SDKで起動した4実PTYのうち、稼働中の両SDKの担当で、読み取り・一覧・検索と既存CLIを照合した。通常ペインと切断済みの旧担当では要求のIDを維持して拒否した。従来のMCP実行の回収、CLI実行、編集・Gitの実SSHシナリオも通過した。 |

認可失効後の正の応答、B由来の拒否、部分送信の3つの回帰テストは、各保護を除いた負の対照で失敗し、復元後にいずれも通過した。 [負の対照の生ログ](review.md#t1の負の対照)

## 起動確認

```text
smoke: pass (exit 0)
```

## 最終レビュー後の再検証

配布用コミット 7de6b9ec2b752aca366353d775ba576de1f11834 で、実ペインソケットの公開競合3件と、同梱の実stdio MCPを使う新しい1件が通過した。MCPを使う試験はBの正常応答とB由来の拒否を別々の実行で再現し、ログアウト後に元のJSON-RPC IDに対応する ProjectReadError / stale_pane だけを返すことを確認した。CLI全体・Node.js SDK・実OpenSSHの回帰判定にはR1の実行結果を参照した。R2は公開競合に関する試験4件を実行した。 [生ログ](external-machine-operator-project-file-mcp-r2.log) [実行証跡](external-machine-operator-project-file-mcp-r2.json) [負の対照](review.md#最終独立レビュー-r1)
