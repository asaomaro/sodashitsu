# 仕様: 基盤から機能単位の実装へ進む

## 設計方針
T6をN3aのVue/typed client/端末・構造・mobile基盤として完了扱いにする。未完了のVue機能と全体UI受入を新規T13(N3b)へ明示的に残し、T8サービスの後に仕上げる。T8は機能別backendと必要な最小導線を提供し、全Vue完成はT13で判定する。T9/T10もCLI/desktop/mediaのproviderとして先行させ、T13はT8/T9/T10の後に全Vueの仕上げを行う。T11/T12はT13完了も前提にする。単なる名称変更で元の未完了scopeを受入済みにしない。

## 対象範囲
3文書のみ: `.aidev/works/20261115-native-sodashitsu/tasks.md`、同`architecture.md`、`docs/migration/progress.md`。runtimeコード/API/schema/外部依存は不変更。

## 依拠する既存の事実
親tasks.md T6/T7/T8の対象/依存欄、architecture.md段階N3/N4/N5、native-web-multipaneの9a3b93eとtest-result.md（182unique/外部17smoke/fresh final R2ゼロ）。親requirements.mdのAC1〜AC17は削除/再定義しない。

## 受け入れ基準との対応
- AC1: 親T6の既存対象/進捗とmultipane受入記録を入力に、基盤と未完了T13へ分離する。
- AC2: 親tasksの依存/AC行を入力にT13と後工程の依存を補正し、aidev coverage --strictで検査する。
- AC3: 指定3文書のdiffと実装tree不変を検査し、全表記を同期する。
