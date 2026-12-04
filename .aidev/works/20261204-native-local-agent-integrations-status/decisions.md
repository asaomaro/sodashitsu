# 判断

- `T9.04.agent-schedule-extensions` に残る一利用操作として、Linuxの通常CLIから連携状況を確認する範囲を切り出す。固定TSの `runAgentIntegrations` → `registerAgentIntegrationMethods` → `DefaultAgentIntegrationService::status` → `AgentIntegrationInstaller::status` で、表とJSON、CLI検出と設定判定、状態確認とインストールの別操作を確認した。旧設定探索や自動再開・ステータスラインの情報は、この利用操作の契約に含めない。
- Rustの判断材料は `docs/agent-reports.md` の手動設定と `crates/sodactl/src/agent_hook.rs` の現行入力経路。現時点の手順にはClaude Code、Codex、GitHub Copilot CLIがある。設定契約と公開対象はrootの一次調査で確定する。担当の種類を観測できること、フックを報告できること、起動操作をサポートすることは個別の能力として扱う。
- full/autonomousを継続する。設定源・検出の根拠と通常管理接続の公開境界を横断するため、rootの一次調査を設計へ渡す。利用者が選ぶ追加方針はない。
- CLIから結果を取得するまでを同一workに置く。実装と限定試験、手順書と正式確認を中心に2〜3 taskへ収める。関連範囲の試験とコミット済み候補の別worktreeでの正式smokeを使う。実環境の設定・資格情報や稼働中の操舵室を検証に使わない。

- rootが現在のReportedEngine/agent_hookと手順を直読し、公開対象を現行報告対応3種へ確定。23起動providerや観測8kindとは混同せず、今回の状態確認はNativeに実在する接続能力を説明する。旧Node設定探索/autoResume/statusline管理は含めない。

- 事前調査を実施。固定TSの状態判定と現在Native手順の対応、確認不能の区別、安全なbounded readerと通常WS公開境界が設計前に必要。rootの一次照合P1〜P8で解消し、調査文書へアンカー化した。

- 構造は既存WS/ConnectionGrant・2枠OperationPool・BoundedFileを使う一方向readonlyで、新しい保存・長期所有・依存方向を持たないため別architecture工程を設けずdesign内にまとめる。matcherと空envの通常defaultはP9に沿って扱い、未解釈の有効性を断定しない。
