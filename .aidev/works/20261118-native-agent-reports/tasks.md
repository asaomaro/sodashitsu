# 作業計画 — ペイン内のエージェント報告

共通の通信と状態、サーバーのrun所有と読取、実フックCLI、独立検証の順に進める。それぞれをローカルコミットする。仕様の入口と合格条件は設計に定める。

- [x] T1: 共通の型付き報告、応答、単一runの状態を実装する。
  対象: `crates/protocol/src/{lib,pane_invocation,agent_report}.rs` と共通試験。共通型への呼び替えは `crates/{server/src/runtime/{pane_invocation,panes/mod,panes/hub,panes/topology},sodactl/src/pane_invocation}.rs`。既存経路の型を合わせ、新操作の入場はT2まで拒否する。
  依存: なし
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 既存statusのwire維持、厳密なイベント形、認証材と会話IDの扱い、状態遷移。
  検証: 現行statusによる往復、start/endと返信の不正形、重複、上限、未知版、ID、遅い別会話の終了、同一ID再開あとに受理した終了、初期化と終了状態の射影を確認する。
- [x] T2: Linuxの認証済み報告と通常セッションの読取を現行runへ結線する。
  対象: `crates/server/src/runtime/{pane_invocation,panes/mod,panes/hub,http/agents}.rs` 、`runtime/panes/{topology,tests/agent_reports}.rs` 、`runtime/{agents/binding,bridge/service_tests,storage}.rs` と既存Unix・HTTP fixture。
  依存: T1
  AC: AC2, AC3, AC4, AC5
  点検: 現行Slotと期限、ローカル認証、停止・再起動、通常認証からの参照、既存観測との独立。
  検証: 実Unix・Hub・PTYでAの現行報告をAとして保持し、Aの有効な資格をBへ使う報告を拒否する。通常ログインからのみ相関したrunの情報を読み、旧run、停止、認証解除、別エンジンやIDの終了、Hub待機中の切断と期限で副作用を発生させない。通常HTTPの読み取りを独立4枠で保持し、先に応答先を失うか期限後にHubで回収されることを確認する。報告済みペインを削除して旧報告の参照と旧資格での更新を試み、いずれも拒否する。状態照会と別ペインの稼働も確認する。
- [x] T3: 公式JSONの標準入力を受け取るRustフックCLIを実装する。
  対象: `crates/sodactl/src/{main,pane_invocation,agent_hook}.rs`、LinuxのNix機能、CLI試験。
  依存: T2
  AC: AC1, AC2, AC4, AC5
  点検: 標準入力と相手の接続を通す単一の期限、厳密な操作、正規な出力なし、HTTPへの切替防止。
  検証: 同一の呼出しで標準入力のEOFとソケットの応答を両方遅らせて期限を開き直さないことを実測する。期限で空出力・終了0。別々に入力上限、前後に余剰データ、重複、不正エンジン、欠落、異なるkernel UID・応答相関、既存statusの回帰も確認する。
- [x] T4: 公式設定例、利用方法と独立した配布用の検証を加える。
  対象: `docs/{agent-reports,server-runtime}.md`、`scripts/smoke` とペイン・ブリッジfixture、`.aidev/config.yml`、受入記録。
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5, AC6
  点検: 方式を足す変更は全差分の横断点検で観測する。独立最終レビューで全体を確認し、修正は再レビューする。
  検証: Claude CodeとCodexをそれぞれ別の実PTYで扱い、各エンジンでSessionStart startup→resume→別IDでclear→旧IDのSessionEnd→現在IDのSessionEndを送り、通常ログインで未報告→報告済み→切替後のID維持→終了済みを観測する。Aで成功する資格でBのIDへ報告を試み、Bの情報が変わらない。別のrunで報告済みの状態を作って同じstate dirで通常再起動し、以前のrunのHTTP参照と旧ソケット資格の失効、新runの未報告を確認する。通常HTTPの書込みと実ブリッジからの読取・書込みを拒否する。負対照、既存機能の回帰、制限の文書化、独立worktreeの起動確認を行う。
