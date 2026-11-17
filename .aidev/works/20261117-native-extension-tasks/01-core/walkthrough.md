# レビューガイド: task Core

変更は値/FS/IOと背景domainを横断し、caller取消とactual syscall lifetimeを持つためガイドを置く。

1. crates/tasks/src/values.rs/codec.rs/status.rs: strict current値。task IDは権限ではなく、実process未生成でも失敗/不明を表す。保存effectとcleanupは独立。
2. kind.rs/limits.rs:5kindのinteractive direct argv、prefixと64KiB。shell文字列やapproval bypass無し。
3. file.rs: Core SelectedFileのroot dev/inodeをpinned directoryへ照合し、確認済みUTF8を一度だけpromptへ渡す。InitialLaunchをactual blocking spawn closureまで保持する責務はserver consumerにある。borrowed cwd pathだけではFD lifetimeを保持しない。
4. io.rs: active2/queue8、callerのDropはcancel intent。actual workとlate directoryは完了までslot/FDを保持し、shutdown joinは待ち手取消でも失わない。
5. domain/task_operations.rs: typed TaskPaneはDeserializeせず、actual authorizationは別。明示projectへ通常shell paneを背景追加しfocusを変更しない。初回promptは保存しない。

sourceの基点3984f5d、実装完了f0d5592。primaryと外部committed targetのunique104、新規37、既存67。14負対照/修正前失敗のrawを保持。actual Authority/Hub/保存/PTY/両SDK/UIはtest-resultの穴へ明示してあり、Core成功を製品の機能受入と同一視しない。Node手渡し/互換形式/旧alias無し。人間reviewとpushは未実施。
