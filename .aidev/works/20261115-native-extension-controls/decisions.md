# 判断記録

## D1: 実行基盤の次に最小の管理・承認導線を接続する
- 背景: 前leaf native-extension-runtimeを669c513でdeliver。親T7は承認/設定/配布/業務サービスを残して未完了。
- 決定: full/autonomousで、既存controllerの有効状態とproject判断を実在する画面接続/最小Vue導線へ接続する。登録編集と配布・業務サービスは後続leafへ残す。
- 理由・代替案: 先に固定trueの画面権限でAPIだけを解放する案は採らない。現在の認証付き接続を調査し、明示確認と結果表示を持つ操作を先に作る。
- 影響: 親T7やT13の未完了scopeを縮小しない。実ユーザーstate/稼働環境を触らず、各task local commitと最後のまとめpushを維持する。leaf完了後も次へ進む。

## D2: 実native画面接続と同sessionのgrantを用いる
- 背景: research F1/F2より、既存native WSのUUID leaseとsession verifierをHTTPのConnectionGrantへ結び付けられる。
- 決定: 永続変更は実grantをdequeue直前にも確認し、coreへ渡すscreen IDはgrantから取得する。PortsはClients registryのlive/未cancel/Runningを調べる。自己申告の定数やis_screen=trueを使わない。
- 理由・代替案: 新しい偽sessionを作らず、既存のnative画面capabilityと同じ境界を使う。これは完全なユーザー資格情報や同一OS userへのhuman認証/OS sandboxではない。拡張のNDJSON権限だけでは画面管理操作を提供しない。
- 影響: 別session/架空/閉じた接続を拒否する。今後のnative TUIも同じ画面capabilityに接続できる。UIでの明示確認を併せて提供する。

## D3: caller既知のoperation UUIDで受理と結果を結ぶ
- 背景: core WriteTicket IDだけを応答すると、応答が失われたcallerはそのIDを知らずに結果を照会できない。core tracker自体は既に取消耐性を持つ（research F4/F5/F7）。
- 決定: 画面が毎回新規UUIDのoperation_idを生成し、key/digest/changeと一緒に送る。Hostがqueue slotと32件journal枠を確保してから受理し、queued/rejected/実ticketをsession verifierと結び付ける。同じIDの二重送信は409、照会は読取のみ。terminal結果は5分、進行中は削除せず、過去terminalを先にevictする。
- 理由・代替案: 通信断を取消成功と推測しない。callerのmutating requestを自動再送しない。server生成ticketだけ/永続的な無制限履歴は採らない。
- 影響: HTTP受理前Busyと、受理後controller Busy等のrejectionを区別する。結果記録はsecretを保存せずverifierを使う。期限/evict後404を失敗や未実行と扱わず、一覧の保存済み状態を確認する。

## D4: metadataの整合と管理読取の明示上限
- 背景: research F6/F8。別snapshotをjoinすると候補の整合を失い、既存64KiB readerは最大片logを読めない。
- 決定: coreの一つのstate lockから得るmetadata/candidateを追加し、全entry本文は選択した1件だけ返す。画面のHTTPは既定64KiBを維持し、管理一覧/logに2MiB、候補に128KiB、操作結果に16KiBの明示上限を設ける。一覧のroot全文は詳細候補で確認し繰返し送らない。
- 理由・代替案: 全通信の上限を一律に引き上げたり、全登録本文を毎回送信しない。current config16件/root32の既存上限と200×4096bytesのlogから、有限の観測上限を選ぶ。
- 影響: malformed/oversize応答は管理画面で診断し、表示した内容とdigestを確認対象として捕捉する。実metadata最大件数/JSON escapingも検証する。

## D5: 追加observerを作らず既存trackerの完了時刻を使う
- 背景: design doccheck R1 should指摘。core write1件の制限では、前observer終了前に次writeが始まる過渡期のobserver1件を保証できない。root点検でも同じ過渡期を確認した。
- 決定: coreの既存trackerが最終結果publish直前に単調Instantのcompleted_atを設定し、WriteTicket cloneから参照する。journalは既存progressと時刻を読み、observer taskを追加しない。
- 理由・代替案: observer用permitを別途設けるより、完了を既に所有するtrackerから確定時刻を得る方がtask/所有が少ない。trackerのcancel/settlement待機は変更しない。
- 影響: core actions.rsのticket metadataも重要taskの点検対象。保持期間は実完了後5分、journalの読取間隔で不正に延びない。

## D6: 重複拒否は有界の結果保持期間内だけと明記
- 背景: design doccheck R1 should指摘。record削除後にも永久に同IDを拒否することは、有界のmemory journalでは保証できない。
- 決定: 重複拒否はrecord保持中だけ。UIは新しい明示intentごとに新規UUIDを作り、期限/evict/再起動後の404を未実行と推測して古い更新を再送しない。結果不明は現在の保存済み状態を確認して、新しい明示確認だけで次の操作を開始する。
- 理由・代替案: 永久tombstoneや移行用保存を本体へ増やさず、通信断からの自動replayを防ぐ。
- 影響: API/UI文書と境界試験にretention内重複、evict/再起動後の不明、ID非再利用を含める。

## D7: 有効切替のdigestもcoreの同じlockで確認する
- 背景: researchでset_enabledの既存入口はkeyだけを検査する。Hostでcandidateを読んでから別lockでset_enabledすると、その間のmaintenance更新を原子的には防げない。
- 決定: current Rust APIのset_enabledへexpected Digestを必須追加し、desired検索とdigest検査を同じstate lock内で行う。旧signature/aliasは残さず、使用箇所5call（controller_smokeとcontroller_runtime tests）を更新する。
- 理由・代替案: Hostの先行検査だけに依存しない。decideは既に同じlockでdigest一致を確認する。revokeはcurrent root/idから権限を減らす操作で、bodyのrootを受け付けない。
- 影響: core actionsの重要taskcheckへ含める。手動user設定の将来変更まで凍結する保証ではなく、現在catalogに対する受理時点の検査である。

## D8: dialog全体のcloseと内部stageの戻り先を分ける
- 背景: architecture doccheck R1 should1。非表示になったdialog内を全体close後のfallback focusにはできない。
- 決定: 内部stageの対象消滅は表示中の管理タイトル等、全体closeはAppの元入口/表示中の代替入口、logoutは新login画面のfocusへ任せる。併せて結果の対象を取り違えないようOperationRecordに受理時digestも表示する。
- 理由・代替案: opener/stageの所有を区別し、非表示要素へfocusしない。keyが同じで登録内容が変わっても結果は受理時digestへ結び付ける。
- 影響: design/architectureのfocus記述を最小修正。現在の14 ACは維持し、実browserのtarget消滅/close/logout/late応答で検証する。
