# レビュー: 拡張流量制御

## タスク点検ログ
- T1: 独立点検0件。bucket原典8trace×220操作と境界/不正rateの3tests pass、fmt/clippy pass。
- [should][conv:-] T2: Stringのlenだけを計数し余剰capacityを保持し得た。保持EntryをBox<str>へ変更し余剰予約を持ち越さないようにした。16MiB capacityで1byte行の回帰テストを、修正部分だけ旧版へ戻して失敗→byte一致復元後成功（negative/fixed-outbox-capacity.txt）。
- [should][conv:-] cross: docs/compat.mdの既定featureを行codecのみとする旧記述を、launch/flowの同期API公開へ修正。未実装pump/controllerの説明は維持。
