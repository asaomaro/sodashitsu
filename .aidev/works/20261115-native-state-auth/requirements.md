# 要件: native認証状態への一本化

## 背景 / 課題
利用者は初回移行・互換処理を全廃し、完全新規利用向けとするよう明示した。親native-sodashitsu T1の認証状態を先に独立workで直す。domainの旧SessionFile reader除去は次の独立workへ分ける（合計数十fileを超えるため）。charterなし。

## 目的 / ゴール
Rust版が新規作成した認証状態だけを読み書きし、旧形式/JS挙動の再現を本体に含めない。通常の認証・失効・保存・取消の安全な所有は維持し、不要な重い処理を除く。

## ユーザーストーリー
- US1: 新規利用者としてRust版のtoken/sessionを使いたい。旧Node資格情報の移行処理を必要としないから。（AC1, AC2）
- US2: 利用者として取消や保存失敗でも失効を維持したい。actor/通知の所有を互換処理除去で壊したくないから。（AC2, AC3）

## スコープ
### 対象
server/authのnative schema/時刻/token/verifier/Cookieと全consumer、旧auth oracle/test helper/依存の削除、native試験/release smoke/資料。親T1の部分受入。
### 対象外
domain SessionFile reader（次work）、protocol/extension/terminalの互換処理（親T2/T3）、HTTP/WS listen/実state IO/OTP、設定コンバーター。稼働環境は変更しない。

## 機能要件
- F1: current schema version・数値epoch ms・typed UUID世代・固定verifierを使う。不明なschema/旧shape/旧時刻/不正値を拒否し、自動変換/救済/旧値defaultを持たない。missing native stateの新規作成は通常機能として提供する。
- F2: token/sessionはCSPRNGの256bit bearer secretとし、raw secretを保存せずSHA-256 verifierを定時間比較する。利用者passwordは扱わない。Node scrypt/salt/hex prefix/ISO epoch0/JS URI/Unicode trim再現と不要依存を削除する。
- F3: 初回生成/ログイン/確認/延長/失効/resetと通常再起動をnative仕様で検証する。保存FIFO/accepted intent/通知lease/Receiver fence/queue上限/取消/失敗の区別は維持する。秘密はDebug/errorへ出さない。
- F4: 旧Nodeの一致を要求するoracle/capture/traceを削除し、nativeの正負・所有・結合試験へ直接置換する。旧APIへ合わせる一時alias/shimを作らない。

## 非機能要件 / 制約
root実装/一次照合、full/autonomous aidev、重要taskcheck/cross/fresh final、task別local commit、途中push無し。元repo/稼働process/実state/実資格情報は不変更。過去commit/検証記録は履歴として保持。

## 完了条件 (受け入れ基準)
- [x] AC1: server/auth本体に旧形式reader/Node-specific crypto・時刻・Cookie処理がなく、auth専用oracle/captureも除去。current native recordだけを受理し、旧shapeや不正入力を拒否する。
- [x] AC2: native token/session作成・verifierだけの保存・定時間照合・世代失効・TTL/touch/prune・native再初期化が正負試験で通る。secretはcanonical固定表現、保存にraw secretを含めない。
- [x] AC3: queued/active reset/Logout、取消/store失敗/runtime終了/未poll drop、queue境界・snapshot順を試験し、重要taskcheck/必要な負対照/再reviewを通す。
- [x] AC4: scoped/static/default/release checksとcommitted外部native auth smoke/fresh finalを通しlocal着地、親T1の部分証跡と残るdomain等の削除taskを明記して継続する。

## 未確定事項 / 調査
typed schemaと必須項目、canonical256bit secret/世代UUID、actor内の旧stamp/hash処理の依存、source traceを外したnative試験の網羅、不要registry依存削除範囲をresearchで確定する。
