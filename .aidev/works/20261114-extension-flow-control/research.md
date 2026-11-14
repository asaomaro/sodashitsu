# 調査: 拡張の流量制御

## 調査の問い / 判明した事実
- F1: TokenBucketは最初burst、rateでrefill、take不足時は非消費、refundはburstまで、時計逆行でlastを戻さない。根拠: packages/server/src/display/rateLimit.ts TokenBucket（原本hashはfixture）。
- F2: DebtBucketは受信済み量を負のtokensへ借り入れ、ceil(-tokens/perSec*1000)を待機msとして返す。根拠: packages/server/src/extensions/ExtensionProcess.ts:59 DebtBucket。
- F3: onStdoutは拡張個別/全体の借入待機の最大を使い、chunkに最低1024bytes相当を課金。pumpは50/s burst100、16行/8msでyield。根拠: 同:140,:291,:309。
- F4: sendはLF込みbytes、512行/8MiB、古いdroppableから除去し、捨てられない行が入らなければnot_reading停止。ext.panesの未送信分は同じ位置で置換する。置換経路では再上限検査が無いためbyte上限を超える可能性がある。根拠: 同:380–421。
- F5: flushは空きがあればext.droppedを末尾へ入れ、marker自身の再破棄はそのcountを回収する。書込中はqueueから外れ、Node streamのbackpressure責任となる。根拠: 同:425–462。
- F6: Rust process::try_send_lineはLF無し、8MiB未満を受付、LFを足しinflightを含め512行/8MiBを管理する。根拠: crates/extension-host/src/process/mod.rs:223。

## 実装アンカー / 影響範囲
- A1: 旧rateLimit.ts全文、ExtensionProcess.ts DebtBucket / send / fits / flush（F1–F5）。
- A2: 旧protocol/src/extension.ts EXTENSION_REQUEST_RATEほか定数。原本3ファイルのhash/HEADはfixtures/extensions/flow-control.jsonに記録。
- A3: crates/extension-host/src/process/mod.rs INPUT_LINES/INPUT_BYTES。公開名を維持しflow定数を参照して重複を防ぐ。
- A4: crates/extension-host/src/lib.rsから新flow moduleを公開。queue/rateはstdのみ、process連結は後続。

## 実現性 / リスク / 実装時の注意
- rootが原典を直読し、capture-flow.mjsで元class/methodをbyte無変更で切出しTypeScript5.9.3で型消去して実行した。rate8trace（各220操作）、queue4trace。queue wrapperはblocked stdinとno-op log/timerだけを供給。サーバconstructor/liveコードは実行しない。
- 原典oracleは通常領域。coalesce oversizedの旧欠陥は再現せず、新上限検証をRust専用テストで実証する。
- 新flow queueと既存transport queueは別の有界所有域。足せば最大16MiBの予約payloadがあり得る。8MiB全体制限/実RAM削減とは表示しない。
- nowは呼出側の非負ms、amount/rateはu32。NaN/負の量等のJS任意入力は対象外。実稼働時刻/定数の領域を比較する。

## designへの申し送り
- queueはserialized UTF8行を保持しJSON parseをしない。LF混入は拒否。handlerはtransport受付成功時だけackし、Fullならfrontを保持する。
- 大きすぎるcoalesce置換は新通知をDroppedとして旧値を維持し、pending dropを1増やす。これ以外は原典の順序/破棄規則を採る。
- GUIなし。正式性能/他OS/backend/host controller完了を主張しない。
