# 検証記録 — ペイン内のエージェント報告

## T1 共通の型

JSON機能付き共通プロトコル20件、既定機能無し5件、サーバーとCLIの通常ビルド検査が通過。既存statusの一行、報告の上限と厳密JSON、応答の対象相関、終了報告の種別と会話ID、同じエンジンと会話IDで再開後の終了を観測した。未実装の報告はサーバー側でまだ受け付けない。

テスト専用の外部作業ツリーと独立ビルド先で、終了の会話ID照合と、報告の未知トップレベル項目の拒否を個別に外した。対応する試験で失敗したことと、ソースを元のSHA-256へ復元したことを確認した。[記録](t1-negative-proof.json) [終了照合](t1-negative-end-scope.log) [未知項目](t1-negative-unknown-request-field.log)

## T2 Rustサーバー

実PTY・Unixソケット・通常HTTPの報告試験3件と、実ブリッジ資格でHubへの参照を拒否する試験1件が通過。認証済みの同一run、BへのA資格の転用、別会話と別エンジンの終了、既存の担当観測に報告IDが混入しないこと、停止・新run・削除による失効を観測した。実ファイル保存時にHubを止め、切断または期限切れ済みの報告が採用されず、独立したHTTPの4枠は仕事の回収まで戻らないことを確認した。ライブのHTTP読取が入場した後で通常セッションをログアウトすると、待機を再開した直後に401を返し、報告は開示されなかった。既存ペイン関連36件とserver・CLIのビルド検査も成功。

## T3 実sodactl

CLIの60件が通過。Claude/Codexの公式JSON、過大・未知イベント・重複・余分なJSON・無効な会話ID、読み手が競合する実パイプ、送信前のkernel UID、応答種類とrunの照合、正規フックの無出力を検証した。標準入力のEOFとソケットの終端を両方遅らせ、期限を取り直さず実プロセスが空出力・終了0となることも確認した。

独立ビルド先で、ソケット開始時に期限を取り直した場合と、パイプを非ブロッキングで開く条件を外した場合を別々に検証すると、該当試験はそれぞれ失敗した。変更前のSHA-256へ復元済み。[記録](t3-negative-proof.json) [共有期限](t3-negative-shared-deadline.log) [非ブロッキング](t3-negative-nonblocking.log)

## T4 実起動と設定例

debugの実ソーダ・実CLI、二つのPTYでClaude CodeとCodexを別々に動かす試験入力を使った。公式形式の開始、同じ会話の再開、新しい会話への切替、古い終了で現行を維持、現行の終了、別ペインを対象にした報告の不採用を通常HTTPで確認した。報告済みrunを持つ同じ状態ディレクトリの通常再開後、旧ソケットと旧runのHTTP参照を拒否し、新runは未報告だった。従来のstatus、通常HTTP、枠の回収、実terminal-clientブリッジの通常利用と報告用ルート2種の拒否も通過した。公式設定例と手順を `docs/agent-reports.md` へ記録した。

## 受け入れ照合

| 基準 | 検証内容 |
| --- | --- |
| AC1 | 2つの実PTY、両エンジンの公式イベント列、UTF-8の標準入力、両方の実CLI、無出力・終了0、通常HTTPの結果を照合。 |
| AC2 | Unixの実run、Aの正規資格で対象だけをBへ替える拒否、資料やイベントの余分な項目、実ブリッジ資格・未認証・入場後の認証解除を観測。 |
| AC3 | 未報告・報告済み・終了済み、明示した現在run、別会話の遅い終了、同じ会話の再開、通常HTTPのみによる参照を照合。 |
| AC4 | HTTP読取りの専用枠、ローカル入力枠、切断・期限切れの要求回収、停止と削除、実runの更新と通常再起動を確認。 |
| AC5 | HTTPの書込み拒否、実ブリッジの2ルートの拒否、既存状態確認と通常HTTP、両公式設定例のJSON構文を確認。 |
| AC6 | 専用環境の配布バイナリ、6件の負対照、検証情報、利用手順および独立最終レビューを照合する。 |

## 負対照の追加

Hubの通常ログインの区別だけを外すと、検証済みブリッジ資格の拒否試験が失敗した。Hubの読取処理での再認証を外すと、待機中にログアウトしたHTTP読取が200を返し、拒否試験が失敗した。隔離worktreeと独立ビルド先で個別に起こし、ソースの元のSHA-256への復元を確認した。[記録](t2-negative-proof.json) [ブリッジ資格](t2-negative-bridge-principal.log) [採用前の認証](t2-negative-queued-reauth.log)

## 未検証の穴

Claude CodeとCodexの実アカウントや利用者の現行設定ではフックを実行していない。専用の実PTY・Rust CLIに公式形式の試験入力を送った。別OS、正式PSS/CPU比較、会話本文・サブエージェントなどの後続機能は上位の移行で扱う。

## 起動確認

コミット `d181d0f` を独立worktreeと独立ビルド先、専用HOMEで `aidev smoke 20261118-native-agent-reports` に通した。Rust718件（protocol20、CLI60、server638）と二つの実起動が成功し、失敗0。configの恒久36入口をバイト単位で復元し、外部ツリーの追跡対象が変更されていないことを確認した。[生出力](external-agent-reports.log) [検証情報](external-agent-reports.json)

```text
native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup
native agent report smoke passed: two real panes, official Claude and Codex input, local HTTP, cross-pane denial and normal restart
smoke: pass (exit 0)
```
