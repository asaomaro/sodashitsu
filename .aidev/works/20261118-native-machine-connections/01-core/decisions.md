# 決定記録

## D1: 親scopeを4taskで実装する
- 背景: 親T1は新規pure crateのschema/protocol/finite stateを担当し、OS/auth/SSHの実装とは分離されている。
- 決定: profile/catalog/入力→wire/control→flow/record→恒久検証の順でrootが実装する。public fieldsによる不正値注入を避け、既存bounded standard JSONを使う。
- 理由・代替案: serdeの通常Value readerだけではduplicate fieldを失い、hostのactual認証やIOをcoreで捏造するとproducer契約が壊れる。再分割やscope変更はしない。
- 影響: 重要T1–T3を各taskcheck/local commit、T4はcross。親統合/actual SSHは未受入のまま後続へ渡す。

## D2: T1のstrict現在入力と検証
- 背景: machine catalog/操作要求の入口を先に固定する必要がある。
- 決定: private validated型とbounded duplicate拒否JSON、target/remote absolute directoryを分離した。reserved local名はASCII case-insensitiveに拒否。kindはadd/replace/rename/enable/disable/remove/reconnectだけ。
- 理由・代替案: free args/program/old session fieldやaliasを受けず、directoryをremote shellへ渡すAPIを設けない。workspace dependency宣言は実consumer導入時まで保留しunused warningを残さない。
- 影響: normal9 tests、guard6件のactual compile/named failure/完全復元を記録。最初のtest fixtureで大文字UUID検査対象が数字のみで同一文字列となる誤りを修正した（製品不具合ではない）。Root一次読解追加探索0。

## D3: T2 wireと秘密値の有限入場
- 背景: SSH pipeは任意位置で分割/連結し、control内にresume capabilityを持つ。
- 決定: 36byte header検証後だけ有限payloadを蓄積、seqを方向ごと1から検証しinvalid/partial EOFでpoisonする。各controlはexact parser、公開Control encodeも再検証。Helloの可変capsはclone前に有限/順序を検査する。
- 理由・代替案: 任意bufferへ全stdinを集めたり、raw serde/Debugで秘密を出す案は採らない。ResumeTokenは専用型/明示wire_text/constant-time一致で、host実entropy/realm所有を置換しない。
- 影響: base64/subtleは既存lock版を再利用。18 normal、9 successful guard陰性。再encode canonical guard単体はdecoderとの二重防御で指定testが落ちず、失敗試行として記録し数えない。sourceはすべて復元。追加探索0。

## D4: 有限flowの実完了と履歴上限
- 背景: channel UUIDを再利用せずclosing中もslotを保持するには、物理link寿命内のID履歴も有限にする必要がある。
- 決定: active16とは別に4096個のUUID tombstoneを保持し、寿命上限時はhostがlinkを閉じる。DataWriteを実writerが持ち、actual write/stream settlementを明示してからaccount/slotを返す。control priorityは有限ControlQueueとhost writerで実現する。
- 理由・代替案: bounded ringで古いUUIDを忘れる案は同link上の再利用を許す。guard/future dropをactual完了の代用にしない。
- 影響: pure metadata最大64KiB/linkを追加明示し、wire/同時channel/credit/queueの設計値は維持。receipt dedupはdesignの15分内の契約で、期限切れをclientが再送してはならず、無限履歴のat-most-onceを約束しない。旧runtimeは必ず拒否する。

## D5: Close ACK raceと同時Closeの修正
- 背景: T3 R1でwriter通知より早いClosed拒否、R2で同時Closeのrelease不足を独立点検が検出した。
- 決定: close_started/pending peer_closed/close_writtenを分離し、開始したCloseは実write完了とACKの両方までslotを保持する。
- 理由・代替案: ACK到着を実writer完了へ読み替えず、peer起点ACKだけでlocal未完了writeを消さない。
- 影響: 両修正は旧判定だけへ戻した実build/named FAILED/bytes復元で回帰検出を確認。taskcheck2巡上限なのでR3は行わず、修正再点検はcrossとfresh finalで行う。最初のT3 fixtureのcontrol bytes上限試験は128まで投入して件数とbytes両方を確認するよう訂正（製品不具合ではない）。

## D6: Core恒久smokeの受入範囲
- 背景: T4はpure crateの起動/codecを恒久検証し、actual SSH/authを先取りして受入してはならない。
- 決定: --machine-coreでrelease契約40件とprivate actual codec process（正常1/拒否5）を実行し、明示的にcodec-onlyと報告する。T4のcommitted外部target正式検証/strict verifyはtest工程で消化するため、coding承認時はT4だけ未チェックを許容する。
- 理由・代替案: mock接続や架空onlineをserver完成の証拠にしない。root configには全体smoke入口を追加し、formalは別committed source/targetへ限定する。
- 影響: docsはhost actual認証/送信開始/実settlement/credit/receipt期限契約を明記する。crossはT3 R2修正とT4 code/docs境界を点検し、外部結果後にfresh finalで全差分を独立再点検する。
