# 作業計画 — 操作元へのエージェント起動依頼

- [x] T1: 依頼の厳密な入出力と状態遷移を作る。
  対象: `crates/tasks/src/{operator,lib}.rs`。
  依存: なし
  AC: AC1, AC2, AC4
  点検: 完全ID、各actionの欄、対応エンジン、状態機械、秘密の応答と公開情報。
  検証: 5操作、余分・重複、不正な秘密、引受後の再引受・拒否、同じIDの結果、一覧と単独のサイズ。
- [ ] T2: 通常ログイン・実run・物理PJに結び付けた台帳と処理所有者を実装する。
  対象: `runtime/operator_requests.rs` とその子、`runtime/panes/work_binding.rs`。
  依存: T1
  AC: AC1, AC2, AC3, AC4
  点検: 発行元、元の資格とrun、物理PJとSourceの世代、WebSocket接続とclaim、期限と直列採用、I/Oの取り消し。
  検証: 複数の標準接続、同じ要求、競合、期限と件数、取り消し、設定・物理PJ切替、台帳の状態。
- [ ] T3: HTTPと通常停止を接続し、実ペインと複数の接続で検証する。
  対象: `runtime/{mod,transport,http/work,http/work/operator,http/work/operator/tests}.rs`。
  依存: T1、T2
  AC: AC1, AC2, AC3, AC4
  点検: 通常Cookieと実接続、本文とエラー、ブリッジ、shutdown、実WSの同時引受。
  検証: 実ペイン、通常HTTPとWebSocket、失効、外部のscope、拒否、再起動、起動や設定書込みが起きないこと。
- [ ] T4: 配布用の実起動、負対照、利用手順と最終独立レビューを記録する。
  対象: `docs/operator-requests.md`、`scripts/{smoke,smoke_operator_requests.py,smoke_machine_bridge.py}`、`.aidev/config.yml`、検証記録。
  依存: T1、T2、T3
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 実バイナリと権限、同時引受と実証、上限、停止後の状態、負対照。
  検証: 専用状態、配置と起動報告、別資格や接続、再起動での消失、配布検証、根拠とstrict検査。
