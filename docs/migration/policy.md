# Rust版の開発方針

## 最新の利用者指示（2026-11-15）

完全に新規で利用を始めるユーザーを対象とする。Node.js版との初回引き継ぎ、旧保存形式の受理、後方互換分岐、JS実装特有の挙動の再現を本体へ含めない。既存設定の変換が必要になった場合だけ、独立したコンバーターとして別に実行する。現在の本体には変換処理を組み込まない。

以前の「Node→Rust計画停止切替・保存/資格情報の互換受入」は取り消された。旧workは判断と検証の履歴として保持し、現在の実装基準には使わない。全製品のRust化は新しいnative-sodashitsu workで継続する。

## 製品構成

- バックエンド、CLI/TUI、デスクトップ処理はRust。
- Vueフロントエンドと、操舵室/エージェント窓のWebView機能を利用する。Rust版の現行APIへ直接接続し、必要なVueの更新を行う。
- 立ち絵・会話・通知・設定はRustのnative UI。
- JavaScript拡張の実行にはNode.js、Rust拡張にはnative実行ファイルを使う。これは通常の拡張実行機能であり、旧登録形式や旧protocolを受理するadapterは作らない。
- 拡張は別プロセス、標準入出力は現行のNDJSON、stderrはログ。保存・manifest・APIはRust版の現行形式を1つ定義し、違う形式は拒否する。
- 音声合成Pythonは維持する。
- Rust版の日常の保存/復元・再接続・更新・障害復旧を製品機能として実装する。Node版のprocess/PTY/session/cookie/approvalを引き継がない。

## 進め方

`/workspaces/sodashitsu-rust`でfull/autonomous aidevを使い、必要な利用者判断以外で停止しない。各taskを検証・必要な独立点検後にlocal commitし、その都度GitHubの作業ブランチへpushする。Rust移行ではPRを作成せず、workの結合検証・独立最終review・strict検査を通した作業ブランチをmainへ自律的にmergeし、mainもpushする。コミット履歴を保持し、squash/rebase/force pushはしない。main更新を取り込んだ修正や競合解消には、影響する検証と独立点検を行う。この運用は2026-11-29の利用者指示による。

元repo `/workspaces/sodashitsu`、固定参照 `/workspaces/sodashitsu-main-live-assistant-agents`、稼働server・実state・資格情報には触れない。参照元は必要な機能の調査/性能比較だけに用い、旧実装とのbyte/quirk一致を受入条件にしない。

最新の要件/設計/計画は`.aidev/works/20261115-native-sodashitsu/`。性能は同条件で測定し、未測定を合格としない。権限/認証/入力所有と有界性を維持し、通常の機能を旧実装との差異だけを理由に削らない。

## 進捗の報告

主指標は[利用経路ベースの受入進捗](progress.md)。旧67分類を各1点とし、分類内の固定した経路のうち証跡付きで受け入れた重みを合計する。完全受入率は補助に残す。実装・試験・commit件数では加点せず、未検証/未実装/実装状況未棚卸しは受入未完了とする。初版の基準変更と後続の同基準内の実績差を区別する。更新手順は進捗文書を参照。

## 現時点の対応環境での完成判断（2026-12-17 利用者指示）

2026-12-17、本環境（Linux WSL2/X11/Wayland + Windows 11）で実施可能な全経路の受入完了時点で、利用者より「現時点の対応環境で完成させます。TypeScript版も実機確認は同様にできていません。」との決定を得た。これに基づき、対応環境における AC1〜AC17 の統合受入・独立最終レビュー・GitHub 最終同期（`T12.01` / `T12.02`）を完了した。未実測の macOS 実機（14 段階）および非 WSL Linux ネイティブ実機（4 段階）は、未検証を合格としない原則に従い `docs/migration/progress.json` 上で `remaining`（未実測境界）のまま保持する。
