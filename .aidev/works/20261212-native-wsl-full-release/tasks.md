# タスク分解: WSL2 + WSLg 向け全配布要素の配布・新規導入・更新・復旧の正式受入（T11.01.wsl-full / T11.03.wsl-full）

## タスク
- [x] T1: `scripts/package-linux.py` への `--full` および `--prebuilt-dir` 拡張の実装（既定コア動作完全不変）
      AC: AC1
      検証: `scripts/package-linux.py` に `--full`（`bin/{soda,sodactl,soda-desktop-assistant,soda-desktop-webview}`・`libexec/sodashitsu/cursor-summary/`・`share/sodashitsu/voice-core/`・`INSTALL.md`・`manifest.json` `"bundle": "full"`）および `--prebuilt-dir` を追加し、既定コアモードとフルモード双方のアーカイブ生成を確認する。
- [x] T2: `scripts/smoke_wsl_full_release.py` の実装および実機 WSL2 + WSLg での実行確認（コア互換・新規導入・通常更新・障害復旧）
      AC: AC2, AC4
      検証: `GDK_BACKEND=x11 NO_AT_BRIDGE=0 dbus-run-session -- python3 scripts/smoke_wsl_full_release.py` を実機 WSL2 + WSLg で実行し、既定コア生成物の `smoke_linux_release.py::extract()` 形式検証通過、2 版フルアーカイブの `manifest.json` SHA-256・サイズ・tar メンバー権限検証、新規導入全機能（未認証 401・`soda`/`sodactl`/実 PTY・Node.js 拡張承認稼働・同梱 `voice-core` 実 VOICEVOX 再生・WSLg 実機 `soda-desktop-assistant`＆`soda-desktop-webview` 起動＆`"閉じる"` exit `0`/WebKit 子プロセス回収・`desktop.json` 作成）、v1→v2 通常更新（旧 PTY 終了・ワークスペース UUID/承認済み拡張/デスクトップ設定保持・v2 音声/WebView/新 PTY 動作）、および占有ポート起動障害復旧（非 0 終了・状態ディレクトリ全ファイル SHA-256 不変・同一状態での完全復旧）を確認する。
- [x] T3: `docs/linux-release.md` への全配布アーカイブ構成・WSL2 + WSLg 機能別提供水準・更新/復旧手順の追記
      AC: AC3
      検証: `docs/linux-release.md` に `--full`/`--prebuilt-dir` の構成要素、WSL2 + WSLg 機能別提供水準（コア・拡張・音声・GTK デスクトップ・WebView、および非対応境界）、全配布要素を含む通常更新・障害復旧手順を追記する。
- [x] T4: 標準スモーク（17/17 本）による退行確認
      AC: AC4
      検証: `./scripts/aidev smoke` を実行し 17/17 本全通過を確認する。
- [x] T5: 進捗台帳・親台帳同期、証跡記録、独立レビューおよび着地（ローカルコミット・push・`main` マージ＆push）
      AC: AC5
      検証: `docs/migration/progress.json`（`T11.01.wsl-full` と `T11.03.wsl-full` のみ `accepted`、`note`・重み・残余 `T11.01.*`/`T11.02.*`/`T11.03.*` は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させた上で、`decisions.md`・`test-result.md` を記録し、独立 cross レビュー・fresh final レビュー通過後に着地する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/package-linux.py` | 既定 Linux コア配布アーカイブ生成および `--full` 全配布アーカイブ生成 | `scripts/smoke_linux_release.py::extract()`、`scripts/smoke_wsl_full_release.py` |
| `scripts/smoke_wsl_full_release.py` | WSL2 + WSLg 全配布の新規導入・全機能利用・v1→v2 更新・起動障害復旧 | `GDK_BACKEND=x11 NO_AT_BRIDGE=0 dbus-run-session -- python3 scripts/smoke_wsl_full_release.py` |
| `docs/linux-release.md`・`docs/migration/progress.{json,md}`・親台帳 | 全配布仕様・進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`./scripts/aidev smoke` |
