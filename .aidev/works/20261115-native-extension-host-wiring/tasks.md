# タスク: native host直接接続

## 方針 / 分割
root直列、native登録/承認coreは独立leafで完了済み。残るproducer/consumer型が結合する接続だけをT1でatomic変更し、一時alias/旧型bridgeを作らない。未使用旧source/fixture/toolの物理削除は単独検証できる次cleanup leafへ分ける。T2production/資料、T3はtest/review/deliver（D2）。task別local commit、途中pushなし。

## リスク / 検証
新型へ変更してもaccepted write/request/IO/子の所有と失効を早期解放しない。strict非上書き、lease/latest-read/commit/不明、Fileのpermission/有限read/rootと再check、screen/digest/state guard、Blocking準備後の再readとsend前fenceが重要。旧oracleをnative正負へ置換、既存実子/race/停止/32cap/worker/取消試験は保持。Git標準とno-includes/64KiB/root path spacesをnative試験へ。負対照中は他のbuild/testを走らせずraw/exact復元/再buildを記録。

- [x] T1: native Store/controller/launchと全consumerを直接切替
      対象: research A1–A9、host store/{config,approval,mod,root}.rs、controller/{actions,reconcile,model,ports,pump,runtime}.rs、launch.rs/lib/Cargo/lock、registration::Unresponsive getter（必要時）、protocol lib/Cargoと専用raw_json test削除、旧pure config/approval test削除、tests config_files/project_root/approval_store/controller_files/controller_model/controller_runtime/launch_node/store_common、examples config_smoke/controller_smoke/launch_smoke
      依存: なし
      AC: AC1, AC2, AC3
      点検: 公開型/IO/権限/保存/失効/所有の重要taskcheck、native core/IO/controller/実子/producer-consumer compileと必要な局所負対照、local commit
- [ ] T2: production導線とcurrent資料/親進捗を同期
      対象: research A8、scripts/smokeと関連Python helperのnative文言（必要時）/.aidev/config.yml、docs/extensions-registration.md/extensions-trust.md/extensions-state.md/compat.md/migration/progress.md、native親tasksと現work証跡
      依存: T1
      AC: AC1, AC2, AC3, AC4
      点検: root旧実行依存/featureなしaudit、static/release production --config/--controller/--launch、cross、local commit
- [ ] T3: 外部smoke・fresh final・local着地（test/review/deliver）
      対象: 現worktest-result/review/state/metrics、committed外部worktree
      依存: T2
      AC: AC1, AC2, AC3, AC4
      点検: native13入口、独立final/修正再review、次未使用旧artifact物理削除へ継続し親T2を完了する
