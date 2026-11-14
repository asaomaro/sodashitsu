# 判断の記録

- D1: 全体W2aを起動準備の独立workへ分け、controllerの承認/scope/再起動は後続へ残す。
- D2: 基点5ce38b3、feature/extension-launch-preparation。remoteなし、既存branchを自動mergeしない。
- D3: 最初はLinux/WSL2。Windowsのcase-insensitive env/ComSpec/Node探索は別backendで実装し、現在APIは未対応OSで拒否する。対象機能を廃止する判断ではない。
- D4: Node解決はfilesystem候補のみ。候補を--versionで実行する処理は、未承認コード実行の別入口になり得るため含めない。自己実行ファイルのdevice/inode比較でJSにRust本体を渡す事故を防ぐ。

## D5: 小規模adapterを単一workで直列実装
- architectureは既存境界を変更しないため省略。T1/T2を独立点検、test/docs主体T3はcrossへ統合。T4の消化はtest/review工程。

## D6: Node overrideの検証は別名runtimeも含める
- 最終review should1件に対応。smokeのPATH探索先へ指定runtimeへのnode symlinkを用意する。実行marker付きcustom-runtime wrapperを恒久回帰チェックに追加。製品準備APIの挙動は変更しない。
- remote無し/未着地（基点5ce38b3から自身のcommit無し）、backlog無し。autonomous指示に従い、最後は自分の変更と工程記録を明示stageしlocal feature branchへcommitする。人間reviewは未実施。
