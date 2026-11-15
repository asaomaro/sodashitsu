# 要件: 新規利用向けセッションdomain

## 背景 / 課題
利用者はNode版からの移行と互換性処理をすべて不要と指定した。native親work T1の残る旧SessionFile readerを撤去する。認証の整理は20261115-native-state-authで完了。charterなし。

## 目的 / ゴール
新規利用者のworkspace/tab/pane/分割/グループ/フォーカスが、Rust版自身の保存形式で一意に識別・復元でき、壊れた参照を含む状態が起動処理に渡らない状態。

## ユーザーストーリー
- US1: 新規利用者として作業場所と端末の構成を保存・再読み込みしたい。次回起動でも同じ対象を操作できるから。（AC1, AC2）
- US2: 開発者として不正な保存状態を明示的に拒否したい。推測による修復や旧形式の救済を本体から取り除けるから。（AC2, AC3）

## スコープ
### 対象
旧domain reader/normalizer/scalars/schema/比較oracle/captureを削除。新規UUID、workspace/tab/pane/分割/グループ/フォーカスのnative保存モデル、検証・生成・読み書き、通常の初期状態と正負試験、native release smoke、資料・親T1進捗。
### 対象外
実ファイルI/O・プロセス復元・HTTP/WS/API・UI、拡張view/assistant所有/履歴/高度sidebar設定等の各サービス固有保存（親T7/T8/T10でtyped current fieldとして追加）、旧設定コンバーター、protocol/extension/terminal cleanup。機能全体の受入は親workが継続。

## 機能要件
- F1: Node旧保存形式・任意文字列ID・JS binary64/last-wins/未知key除去/旧optional救済/旧aliasを読まない。単一のcurrent schemaを明示する。
- F2: 新規実体IDはUUID。保存済みnative IDを再採番せず保持し、重複・nil・別対象参照・不正layout/focus/groupを拒否する。
- F3: 新規empty状態とworkspace作成を通常機能として提供。splitの方向/比率・pane配置、選択中tab/pane/zoom、group所属と全体focusを保存する。
- F4: 入力・depth・entity/text数の上限、固定的で秘密を含まないエラー。検証済みdocumentへの可変公開を避ける。通常のUTF8/JSONと整数時刻を使用する。
- F5: 旧比較テスト/入口をnative試験とrelease smokeへ直接置換し、auth smokeと合わせて実行する。

## 非機能要件 / 制約
root実装/一次確認、full/autonomous aidev、重要taskcheck/cross/fresh final、task別local commit、最後までpushしない。元repo・固定参照・稼働環境・実stateに手を触れない。約十数fileで独立検証し、製品全体の機能削減とは扱わない。

## 完了条件 (受け入れ基準)
- [ ] AC1: core native snapshotの新規生成・UUID発行・roundtripでID/配置/選択/group/focusが保持される。
- [ ] AC2: unknown schema/項目/重複項目/不正型/重複ID/nil/切れた参照/不正split/上限超過を拒否する。通常UTF8/整数時刻と純粋な検証境界を持つ。
- [ ] AC3: 旧SessionFile reader/normalizer/scalars/schema/専用oracle/capture/consumerが除去され、互換shim・自動変換を含まない。
- [ ] AC4: scoped/static/default/release・auth+domainのcommitted外部smoke・cross/fresh finalが通りlocal着地。親T1を閉じ、次のprotocol/extension cleanupへ継続する。

## 未確定事項 / 調査
core構造と各サービス固有状態の境界、UUID/ID全体一意性/参照整合、layout/JSON上限、旧API consumerと依存除去を調査で確定する。
