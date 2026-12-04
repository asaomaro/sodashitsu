# 判断

- 利用者の継続指示でfull/autonomous。送信とその任意待機は一つの利用操作、start/renameは独立するので別途継続。過剰分割せず2〜3task内で実装/実証する。
- rootがTSとRust一次照合、Sol mediumが設計補助、Terra mediumが実装・試験準備・独立点検。state/metrics/チェックと実行/Gitはroot。
- 新Local権限を既存protected promptへ結線する小さい追加を優先し、既存ordinary keysやmachine/scheduled/desktop権限を緩めない。必要な状態/権限/IOのtaskcheckと既存関連回帰だけを実施する。
- 外部技術/未知依存なし。既存内部結線の調査はprimary-notesに留め、research/architecture追加が必要かはdesignの具体化で再評価する。

- ordinary本文入口は既存protected prompt共有経路へ影響するため、protocol4.5の横断影響としてresearchを実施。既にrootが一次照合した結果を索引付きで記録し、同じ調査/実行の繰返しはしない。

- timeoutは--waitの全体予算として接続/送信を含める。送信上限10秒とのminを使い、ACK後から新しく全体予算を増やさない。CLI出力にもexpected_bytesを含め、部分/未知を利用者が確認できるようにする。

- architectureは実施しない。権限の新Local variantを既存enum/ownerの既存責務に追加し、PTY/owner等の境界を移動せず新パターンや共有基盤を導入しない。wireは4UUID+本文と既存Outcomeの固定形、CLI待機は既存観測に活動フラグを追加する有限処理としてdesignに具体化済み。tasksへ直接落とせる。
