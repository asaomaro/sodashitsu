# 要件: 拡張の起動準備とNode実行パス

## 背景 / 課題

Rust process transportは明示したenv/argvで起動できるが、旧pane認証情報の除去やNode実行パス解決はまだ呼出側任せ。
利用者のRust移行/autonomous継続指示と全体W2aに従い、既存Node拡張とnative拡張の安全な起動準備を追加する。
入力は旧extensionLaunch.ts/paneEnv.ts/ExtensionHost.startOne、全体design、完了済みprocess transport。

## 目的 / ゴール

古いSodashitsu認証/識別情報を引き継がず、明示された実行先と現在の拡張情報だけを渡せる状態。
Rust本体を誤ってNodeとして選ばず、既存legacy shell commandも原形のまま実行準備できる状態。

## ユーザーストーリー

- US1: 拡張利用者として、別pane/sessionの認証情報を拡張へ漏らさず動かしたい。なぜなら誤ったサーバ操作を防ぎたいから。（AC1,AC2）
- US2: Node/Rust拡張開発者として、言語を変えずに起動できる状態にしたい。なぜならRust基盤移行と拡張書換を同時に要求しないため。（AC3,AC4）
- US3: 保守担当者として、準備処理と承認/controllerの責任を区別したい。なぜなら未承認プログラムを自動実行する入口を作らないため。（AC5）

## スコープ

対象: Linux/WSL2の環境変数組立、project PATH、Node候補パスのfilesystem解決、native/JS/legacy起動spec準備、実process確認。
対象外: 登録設定の読込/承認/scope controller、Nodeの自動導入/変更/実行によるversion probe、rate/coalesce/restart、配布、他OS backend、実環境切替。
Windows等の最終対応要件は維持する。この準備APIは未対応OSで明示拒否し、POSIX規則で代替しない。

## 機能要件

- 旧実装の除去一覧と管理変数の上書き、user/project別PATH処理を維持する。
- 旧server URLは除去し、現在のlisten URLを呼出側が明示した場合だけ追加する。
- Node設定は明示絶対パスを優先し、設定不正時は黙ってPATHへfallbackしない。
- Node未指定時はscopeに応じたPATHから実行可能候補を探す。実Rust本体のsymlink/hardlinkをNodeと誤認しない。
- 準備APIはchildを起動せず、引数とenvをprocess transportへ渡せる。legacy commandは/bin/sh -cへ未改変で渡す。

## 非機能要件 / 制約

- 準備/候補探索はstdのみ。Nodeの存在/バージョン確認のため候補を勝手に実行しない。
- Node候補のversion/真正性はこの処理では未検証。呼出側の承認/導入境界を代替しない。
- OSの非UTF8環境値/PATHは黙って置換せず維持する。グローバルprocess環境を書き換えない。
- 参照repo/live state/既存paneは変更しない。formal性能予算は全体designを維持し、この部分で達成済みとしない。

## 完了条件 (受け入れ基準)

- [x] AC1: 出所/hash付き旧POSIX環境builderのoracleと一致し、除去対象/管理情報/userとproject/無PATH/空PATH/大文字小文字を検証する。
- [x] AC2: baseを変更せず、旧server URLを除去して明示した現在URLのみ追加する。非UTF8値/PATHも保存し、credential値を自動ログへ出さない。
- [x] AC3: Nodeの明示指定/探索順/実行権限/不存在/相対PATHとproject保護、symlink/hardlinkの自己除外をfilesystemテストで確認する。探索で候補を実行しない。
- [x] AC4: 実native/Node fixtureとlegacy shellを、準備したspecで起動してenv/argv/通信を検証し、既存のframe/line/process機能も維持する。
- [x] AC5: fmt/clippy/all-feature tests/defaultとprocess build、外部worktree smoke、独立点検/reviewを通し、OS/Node version未検証/controller未実装を文書に残す。

## 調査不足の自己評価

旧builderを直接実行して比較するためresearchを実施する。GUI部品は追加しない。
既存transportの直前に純粋準備adapterを置く構造で、全体architectureの境界は変えない。
