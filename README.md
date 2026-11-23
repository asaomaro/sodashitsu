# Sodashitsu — Rust

エージェント実行基盤SodashitsuのRust版を開発する独立リポジトリです。作業フォルダ名`/workspaces/sodashiitsu-rust`は利用者指定です。

## 最新方針

完全新規利用向けです。Node版からの初回引継ぎ、旧保存/認証形式、後方互換分岐、JavaScript実装のquirks再現は本体へ含めません。該当する互換専用処理は撤去済みです。設定変換が必要になった場合だけ、独立コンバーターとして実行します。

backend/CLI/TUI/desktop処理はRust。Vueと必要時WebView、JS拡張のNode、音声合成Pythonを利用します。立ち絵/会話/通知/設定はnative UIです。

## 現在の状態

Linuxで、`soda serve`を新規stateから起動し、HTTP/WebSocketと`sodactl`でログイン・状態読取り・通常再起動できます。使い方は[サーバー起動とCLI](docs/server-runtime.md)。互換専用部分は撤去済みです。明示証明書によるHTTPS/WSSと検証済みCLIも利用できます。認証済みHTTPS APIからworkspace作成/保存と実PTYの入力・状態読取り・resize・停止・再起動・削除を使えます。現在の継続WS配信とVueで、端末・タブ/ペイン整理・拡張の登録/承認/管理を操作できます。[ブラウザの手順](docs/web.md)と[拡張の表示面](docs/display.md)を参照してください。表示面全体の結合検証は進行中です。製品全体、OS実機、正式性能比較は未完了です。

- [Linux x86_64の基盤配布と更新](docs/linux-release.md)
- [PJファイルの読込・検索・保存](docs/workspace-files.md)
- [現在のPJの規約・スキル参照](docs/work-inspection.md)
- [現行方針](docs/migration/policy.md)
- [native要件](.aidev/works/20261115-native-sodashitsu/requirements.md)
- [設計](.aidev/works/20261115-native-sodashitsu/design.md)
- [実装計画](.aidev/works/20261115-native-sodashitsu/tasks.md)
- [進捗](docs/migration/progress.md)
- [性能条件](docs/migration/performance.md)

## 開発

```sh
cd /workspaces/sodashiitsu-rust
./scripts/aidev status
cargo build --workspace
```

full/autonomous aidevで進めます。各taskを検証・独立点検後にlocal commitし、全task完了までpushしません。最後に履歴をそのままpushします。旧互換移行workとcommitは履歴として保持し、現在の受入条件には使いません。

参照repo、稼働server、実state/資格情報は変更しません。試験は明示的なfixtureと隔離state/portを使います。
