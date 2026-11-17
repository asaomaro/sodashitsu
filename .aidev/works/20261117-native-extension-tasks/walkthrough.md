# レビューガイド: タスク依頼の全結合

利用者が許可した実拡張から、確認した指示snapshotを同projectの新しい背景paneだけへ渡す。既存PTYへ任意入力せず、開始受付とOS spawnとLLM完了を区別する。5methodsと値の正典はdesign、結合判定はtest-resultの12AC表。

```mermaid
flowchart LR
 A[両SDK / static作者確認] --> B[実run許可 / current instance epoch]
 B --> C[有限record / owned snapshot IO]
 C --> D[typed Hub queue]
 D --> E[背景plan / 未起動save / publish]
 E --> F[resources待ち / current commit]
 F --> G[owned native PTY / directory lease]
 G --> H[既知ID / 手動status / unknown非再送]
```

重点はCore/02/03の割れ目。01は値とFSだけ、02はactualAuthority/Source/Hub/save/spawnだけ、03は両SDK/current GUI/servedbrowserだけを単独受入し、親でactual authorからnativePTY/通常restartまで確認する。71負対照の内訳と804unique unionはtest-result参照。子approved件数を足して重複させない。

SDK結果のstartedはOS acknowledgementだけ。取消はintentで保存paneを削除せず、commit後は取り消せない。保存effectとcleanupは独立、未知spawnはleaseを保持し、lookup消失から再起動しない。通常再起動時は/bin/shでsnapshotを再送しない。プロセス実行はOS sandboxではない。

T7 operator/task.prompt/desktopと上位全機能、他OS/正式性能/実機は未完了として継続する。
