# 判断記録

## D1: 凍結Core producerのみを実装する
背景: 親tasksで01-core→02-runtime→03-sdk-browserを凍結済み。
決定: 01はstrict現在値／Linux選択FD／owned IOを提供し、製品認可／HTTP／SDKの受入を主張しない。親design／architectureを継承しscopeを再決定しない。
理由・代替案: file選択と実run認可は異なる境界。rootが実装と一次照合、重要3taskを独立点検する。
影響: 各task local commit、cross／fresh finalまで子reviewを通し、未結合穴を親へ渡す。T4はtest/reviewで消化しcoding/check件数に加えない。

## D2: current pathのportable制約とworkspace依存の接続時期
背景: T1の相対pathはLinuxと他OSでprefix解釈が揺れない形を必要とする。Coreはまだserver consumer未接続。
決定: backslash／colon／NULと空・dot・dotdot成分を拒否し、UTF-8相対pathだけ扱う。workspace dependency aliasはconsumer接続時に追加し、現在はmember登録だけでunused dependency警告を残さない。
理由・代替案: 特殊prefixを一般file名として救済する互換処理を足さない。
影響: T1の13test、負対照3件は指定FAILED／exact復元済み。製品認可とfile IOはまだ未接続。

## D3: path深さに比例する永続FDを持たない
背景: 最大64成分×global128 entryの全directory FD保持は不要に重い。
決定: 選択済みfileとrootの2FDだけを保持し、chainはname／identityを保存する。stat/readではNOFOLLOWでparentを一段ずつ開き直し、identityを再照合する。
理由・代替案: 深いpathでも永続FDを2本に抑え、検査時の一時parent FDも有限にする。全chainのFD常時保持を避ける。
影響: 実深いpath／親差替え／外部へのrename試験を追加。ctime試験は粗いFS時刻で一度前提不成立だったため、fixtureがctime変更を観測してからmtimeを戻す。2ms sleepだけに成功を依存しない。
