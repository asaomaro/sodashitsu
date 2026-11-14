# ローカル実測のファクトチェック

対象: report.txt。深さ: ざっと（重要な数字10件）。2026-11-14。独立エージェントが保存済み一次証拠を再計算した。製品コード・本文は変更していない。

修正必須の数値誤りは見つからなかった。Windowsの約480 MiB/225 MiBは最初のスナップショットの値であり、最終30秒サンプルは486.5 MiB/230.5 MiB。両者の時点を混ぜないこと。全499件メタデータベンチは実画面の再現ではない点が本文に明記されている。searchProjectsは25件ページングのため、実画面が毎2秒に全499件のメタデータを読む、と書いてはいけない。

### C1 計測は2分、5秒間隔、CPUは1コア100%
- 場所: 1行目
- 種類: 数字・測定法
- 判定: 確認できた
- 根拠: 計算 samples.jsonは25点、最終elapsed=120.3399078秒。sample.pyはticks差/SC_CLK_TCK/経過秒*100、sleep(5)。
- 出典: /tmp/soda-resource-audit/samples.json および sample.py
- 直し方: —

### C2 4 workspace・6 tab・9 pane、Codex4・Muse1、拡張4プロセス
- 場所: 1行目
- 種類: 数字
- 判定: 確認できた
- 根拠: 計算 snapshot.json各配列len=4,6,9、agent非null kindの集計codex=4,muse=1。extensions.json extensionsのlen=4で全件running。sample.pyの拡張PIDは4件。
- 出典: /tmp/soda-resource-audit/snapshot.json、extensions.json、sample.py
- 直し方: —

### C3 サーバCPU8.8%、最大11.8%、RSS207・PSS169 MiB
- 場所: 2行目
- 種類: 数字
- 判定: 確認できた
- 根拠: 計算 PID8841のcpu_pct24区間の平均8.8244600712、最大11.7770973026、最終rss_kib/1024=206.6640625、pss_kib/1024=169.142578125。
- 出典: /tmp/soda-resource-audit/samples.json
- 直し方: —

### C4 TUI CPU0.6%、RSS125・PSS88 MiB
- 場所: 3行目
- 種類: 数字
- 判定: 確認できた
- 根拠: 計算 PID8095のCPU平均0.5733296599、最終RSS125.2265625、PSS88.06640625 MiB。
- 出典: /tmp/soda-resource-audit/samples.json
- 直し方: —

### C5 Yukkuri CPU16.1%、最大36.5%、RSS199・PSS163 MiB
- 場所: 4行目
- 種類: 数字
- 判定: 確認できた
- 根拠: 計算 PID12733のCPU平均16.1458798980、最大36.5289628201、最終RSS198.91796875、PSS163.3564453125 MiB。
- 出典: /tmp/soda-resource-audit/samples.json
- 直し方: —

### C6 その他3拡張と6プロセス合計
- 場所: 5〜6行目
- 種類: 数字・合計
- 判定: 確認できた
- 根拠: 計算 その他3PIDのCPU平均合計0.06649645%、RSS155.50390625、PSS90.73046875 MiB。6PIDの合計CPU25.6101660792%、RSS686.3125、PSS511.2958984375 MiB。
- 出典: /tmp/soda-resource-audit/samples.json
- 直し方: —

### C7 Windows Electronと音声Pythonメモリ
- 場所: 7行目
- 種類: 数字・単位
- 判定: 確認できた
- 根拠: 計算 windows-processes.jsonのElectron6件WS合計480.0、Private224.5 MiB、Python2件WS274.0、Private1025.7 MiB。windows-sample.jsonではElectronがWS486.5、Private230.5、CPU合計2.805%。Pythonは同じメモリ、CPU0%。
- 出典: /tmp/soda-resource-audit/windows-processes.json、windows-sample.json
- 直し方: 初回スナップショットか最終計測か明記するとより明確。

### C8 Codex/Muse選定7プロセスRSS1502・PSS1187 MiB
- 場所: 8行目
- 種類: 数字・合計
- 判定: 確認できた
- 根拠: 計算 agents.jsonの7件のrss_mib合計1502.03515625、pss_mib合計1186.6123046875。
- 出典: /tmp/soda-resource-audit/agents.json
- 直し方: —

### C9 台帳499件、1046737 bytes、rchar6.65 MiB/秒、物理読み取り0
- 場所: 9行目
- 種類: 数字
- 判定: 確認できた
- 根拠: 計算 現物library.jsonのlen(projects)=499、statサイズ1046737。samples.jsonのPID12733 rchar_sec平均/1048576=6.6459307932、read_bytes_secは全区間0。rcharの値だけからファイル由来と断定しない本文の限定は適切。
- 出典: /workspaces/yukkuri-work/.yukkuri-studio/library.json、/tmp/soda-resource-audit/samples.json
- 直し方: —

### C10 単発ベンチと周期の数値
- 場所: 10〜11行目
- 種類: 数字・実装
- 判定: 確認できた
- 根拠: 計算 bench-results.jsonのcompletion cold=1987.511072 ms、CPU1893.592ms、52510744/1048576=50.0781 MiB。metadata=468.980476 ms、CPU728.699 ms、30375716/1048576=28.9685 MiB。warm=1.00171ms。completion.mjsにはキャッシュ年齢<10000、extension.mjsにはsetIntervalの2000、AgentMonitor.tsにはACTIVE_INTERVAL_MS=500/IDLE_INTERVAL_MS=1000がある。LinuxProcessInspector.tsは完了時にprocessScanをundefinedへ戻す。
- 出典: /tmp/soda-resource-audit/bench-results.json、readonly-bench.mjs、/workspaces/yukkuri-work/.soda/plugins/yukkuri-studio-0.22.4-290ca031ccf2b8cd/completion.mjs、extension.mjs、/workspaces/sodashitsu-main-live-assistant-agents/packages/server/src/agent/AgentMonitor.ts、platform/LinuxProcessInspector.ts
- 直し方: 25件ページングを飛ばした全件metadataベンチなので、実稼働周期の内訳には使用しない。本文にはすでに限定あり。

判定数: 確認できた10、食い違う0、言いすぎ0、確かめられない0、対象外0（ざっとの対象10件）。Rust化の判断は提案であり性能向上率の事実主張ではない。

検証上の限界: bench-results.jsonは保存された実行出力値であり、単発実行ログ以外に独立した再実行はしていない。本文が明記するようにdistとsourceの同一性、長期リーク、瞬間CPU最大、ブラウザ/GPU全体、真の無操作状態、実処理のCPU内訳は確認対象外。

claims.py extractを実行。claims.py verify/lintはHTTPページの引用向けでローカル証拠のURLを扱わないため、その部分はローカルJSON再計算とソース文字列照合で代替し、架空のURLは作っていない。
