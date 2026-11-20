# タスク · コマンド予約のサーバー運転

- [x] T1: 予約文書の永続化と公開
  対象: `crates/server/Cargo.toml`, `crates/server/src/runtime/storage.rs`, `crates/server/src/runtime/mod.rs`, `crates/server/src/runtime/schedules/store.rs`
  依存: なし
  AC: AC1, AC2, AC3
  検証: serverライブラリに文書の永続化を登録する。実際の状態ファイルの読み込みと復元、書き込み後のrevision公開、置換失敗時に以前のrevisionを保つことを `cargo test -p sodashitsu-server schedule` で検証する。
  点検: 要。状態の所有と保存の境界。
- [x] T2: 所有ループ、作業先の固定と子プロセス
  対象: `crates/server/src/runtime/schedules/`, `crates/server/src/runtime/panes/source.rs`, `crates/server/src/runtime/lifecycle.rs`, `crates/persist/src/{file,operation}.rs`, `crates/persist/src/file/directory.rs`, `crates/server/src/runtime/project_exec/`, `crates/server/src/runtime/mod.rs`, `crates/server/src/runtime/transport.rs`
  依存: T1
  AC: AC2, AC3
  検証: T1の保存・公開を使う。所有ループのテスト用の手動要求と試験の時刻から子を起動する。4件を保持し、五件目の手動拒否と自動待機、1件の回収後の自動開始を確認する。実行割当の保存を失敗させ、revisionと子の起動数が進まないことを確認する。受理後に呼出し側を切断し、同じIDで決着することを確認する。割当後に作業先の設定・ディレクトリを置換して子の未起動を確認する。期限、対象削除、サーバー停止を個別に起こし、子グループの実回収と同じIDの中断を確認する。
  点検: 要。実作業先と停止の境界。
- [x] T3: 通常ログインの管理APIと通知
  対象: `crates/server/src/runtime/http.rs`, `crates/server/src/runtime/http/schedules.rs`, `crates/server/src/runtime/ws.rs`
  依存: T2
  AC: AC1, AC2
  検証: T2で起動した所有者へ通常CookieのRESTから接続する。本文、入力上限と資格の拒否、満杯時のHTTP 409、削除後の履歴を検証する。WSのrevisionで一覧を読み直し、保存済みの文書への到達を確認する。
  点検: 要。認証と現行API。
- [ ] T4: 配布ビルドの検証
  対象: `scripts/smoke`, `scripts/smoke_schedule_runtime.py`, `docs/schedules.md`
  依存: T1, T2, T3
  AC: AC1, AC2, AC3
  検証: T1〜T3を隔離したLinux配布コマンドから通す。現行ログイン、管理APIと実時刻を入力にし、cwd・出力・通知と削除後の履歴を照合する。実子を停止し、再起動で以前の実行IDが中断となり再送されないこと、未割当の過ぎた一回と間隔の扱い、次回の別IDを観測する。受入結果を保存する。
  点検: 全体点検で確認する。

## テスト方針

既存の予約コア・プロセス・HTTP/WS試験を実施する。保存前の子起動、作業先の再検証漏れ、認証前の受理、停止の回収漏れは先に故障を観測する負対照を準備する。Linuxの独立したrelease worktreeからAidev smokeを実行し、実ログイン、実シェルのマーカー、PIDと復元後の同じ実行IDを照合する。
