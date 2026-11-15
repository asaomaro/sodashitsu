# native拡張承認model

`trust` featureは[native登録model](extensions-registration.md)の全内容とroot/scopeに対する判断を表します。旧approval/Store/controllerはまだ切り替えておらず、続くconsumer結線で旧UTF16/hash/日付reader/Legacy起動を削除します。このcoreだけで実際の起動許可を与えるものではありません。

fingerprintはSHA256です。正確なdomainのASCII bytes `sodashitsu/native-registration/v1`＋NUL、scope tag(user0/project1)の1byte、rootのUTF8 byte長u64 little-endian、root UTF8 bytes、Entry::to_jsonのcanonical bytesを順に入力します。userはrootなし、projectは絶対root必須。実行先/引数/許可/表示/cwd/説明/有効化等の全登録fieldを含みます。登録済みpathが指すファイルの内容のhashではありません。

Digestは32bytes、小文字hex64桁だけを読み書きします。instance keyはuser:<id>またはproject:<SHA256(root UTF8)>:<id>で[native無効化状態](extensions-state.md)と同じ文法です。rootは現在OSの標準Pathで絶対、最大4096bytes、制御文字を拒否します。実rootのcanonical化とファイルの信頼は後続IO側が担います。

```json
{
  "schema_version": 1,
  "records": [
    {
      "root": "/absolute/project",
      "id": "demo",
      "decision": {"state": "denied", "digest": "0000000000000000000000000000000000000000000000000000000000000000", "at_ms": 0, "previous": null}
    }
  ]
}
```

保存fieldはすべて必須で、schema_versionは整数1、identity(root,id)は一意です。decisionはapprovedかdeniedの単一状態です。approvedはdigest/at_ms/entry、deniedはdigest/at_ms/previousを持ちます。previousはnullを認めますが省略は拒否します。approvedのentryはProject scopeのnative登録として全検証し、idとfingerprintの一致を確認します。deniedのpreviousも同idのProject entryで、比較表示だけに使います。

at_msはu64整数のepoch msです。時刻文字列、負数、1.0等のfloatを読みません。日時の大小は承認/拒否の優先順位に使わないため、時計が逆行しても最後の明示操作が反映されます。重複JSON field・旧保存形・未知項目/版・不正UTF8/Unicode・BOM・非有限数・不正digest/snapshotを固定enumエラーで拒否します。

Approveはexpected fingerprintが現在Entry/rootと一致する場合にだけapprovedへ置き換えます。Denyは同digestの以前の承認もdeniedへ置き換え、以前のentryはpreviousという表示資料に分けます。Revokeはidentityを除去し、RevokeApprovedはapprovedだけを除きdeniedを保持します。既存identityの位置は変えず、新identityを末尾へ追加します。

lookupは現在decisionと現在digestが一致する場合だけApproved/Deniedです。それ以外はPendingと比較情報です。Denyや別EntryのApproveでdecisionを置換した後は、previousの内容へ戻してもそこから承認は復活しません。Aを承認したままBをlookupしただけなら状態は変わらず、Aへ戻すと既存のA承認が有効です。

recordsは最大256、input/output512KiB、depth12/node65536です。入力生成前に制限し、typed検証後のcanonical膨張も検査します。上限時は他の承認を自動削除せず変更を拒否します。変更計画はpureで、失敗時は元状態が残ります。Document/Recordはprivate値と読み取りgetterで、Deserializeを公開しません。Debugにroot/id/entry/digestの自由入力を出しません。

```sh
./scripts/smoke --trust
```

production featureだけのメモリ内検証です。parse成功はscreen権限・ファイル信頼・実際の起動許可ではなく、IO/取消/所有/失効はStore/controllerの直接切替時に結合して検証します。現時点の旧consumer残存と、製品統合/他OS/正式性能の未完了を変更しません。
