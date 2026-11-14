# 要件: 端末応答の所有役割

## 背景 / 課題
利用者の全移行taskをaidev/autonomousで完了する指示を継続する。親20261114-rust-migration T3の未完了範囲を段階受入する。現finite SessionのReplica11は文字幅だけで、問い合わせを処理すると応答queueが増える（docs/terminal-core.md）。実TUI接続に先立ち、応答所有者の境界が必要。charterなし。

## 目的 / ゴール
同じ端末出力をサーバと表示用複製で解析しても、問い合わせへの応答はサーバ側だけが所有し、表示用複製は応答の滞留で停止しない状態。

## ユーザーストーリー
- US1: 利用者として、複数画面で端末を開いても端末応答が二重送信されないでほしい。入力混入やアプリの誤動作を避けたいから。（AC1, AC2）
- US2: 保守者として、応答の役割と文字幅を個別に指定し、保存復元後も境界を維持したい。画面の状態解析と応答責務を混同せず後続PTY結線を行いたいから。（AC2, AC3, AC4）

## スコープ
### 対象
有限端末state libraryに明示的な応答所有役割を設け、表示用の複製では問い合わせ/明暗通知/native由来の応答を保持しない。文字・属性・モード・metadata解析と既存所有者の意味を維持する。checkpoint/restore/resetでも役割を維持する。
### 対象外
無期限live/資源制御/ANSI serializer/実PTY/TUI UI/画像/各OS結線。今回だけで二重送信の製品統合や親T3の完了を宣言しない。

## 機能要件
- F1: 応答所有役割は幅profileと独立し、既存constructorの既定は応答所有者として互換を保つ。セッション途中の役割切替は対象外。
- F2: 表示用複製はquery replyと明暗の継続通知を返さずqueueを消費しない。問い合わせを含む出力を続けて解析しても応答overflowだけを理由にPoisonedにならない。有限入力/操作/観測の既存予算は維持する。
- F3: 状態・文字・モード・metadata解析は応答抑止で失われず、既存の原典比較fixtureを変更しない。
- F4: checkpoint/restore/resetで応答の役割を維持し、複製から所有者へ意図せず変わらない。

## 非機能要件 / 制約
Node/Python/Vue/既存製品wire/所有kernelの意味を維持。参照元repo/実利用state/稼働プロセスは不変更。原典照合はrootのみ。必要な新API以外は既存constructor/Config/Checkpointの利用を維持する。taskごとlocal commit、途中push無し。

## 完了条件 (受け入れ基準)
- [x] AC1: 既存constructor/所有役割は元133case×2幅と47/92/50pathを変更せず通過し、既存query/notify/予算の意味を維持する。
- [x] AC2: 表示用複製は両幅で全query/通知/native応答経路を抑止し、応答queue上限を超える問い合わせ列でも応答滞留せず解析が継続する。状態とmetadataは所有役割と一致する比較範囲を明記する。
- [x] AC3: checkpoint/restore/resetと入力分割/context変更後も役割が維持され、複製の未取得応答は常に空。既存有限予算は有効なまま。
- [x] AC4: 元fixture不変/負対照/重要taskcheck/cross/適切なworkspace検証/外部smoke/独立最終reviewと修正再reviewを通し、local commit後も親T3未完了で次へ継続する。

## 未確定事項 / 調査
現EventSinkと互換query State/native PtyWriteの全生成経路、checkpointに役割を引継ぐ場所、既存Configのsource互換を保つAPI、原典TUIの非転送責務をresearchで一次照合する。
