# レビューガイド: 拡張入力runtime

既存のbounded process IO ownerにpacerを追加し、新しいqueueやworkerは作らない。`process/limits.rs`が共有epoch/totalとlocal桶、`process/io.rs`がread受領時の課金→現在片の処理→次read前の残り待機を担当する。行枠はpacket送信前、16行/8msでyield。cancel/receiver閉鎖がtimer待ちより優先され、packetのbyte permitは消費者が保持する。

`spawn_limited`は明示policy、既存`spawn`は低levelで無指定。将来hostはstandard policyと共有totalを必ず使う。承認/scopeの代替ではない。stderrは4096byte packetのまま受け、消費者が`logs::LogBuffer`へ渡す。Node固有のUTF8未完保留とUTF16単位truncateを45traceで比較した。raw UTF16の最終JSON/表示は後続。

68testsと隔離8smokes。実fixtureはconsumerを800ms遅らせた後goで計測を開始し、非改行floodの長いrate待機中にもstop/回収を試す。既存200ms drainで読み残しがあればio_drained=falseを必ず区別する。全OS/全host/性能予算の達成は未主張。
