# 性能比較の固定条件と採取

正典は[conditions.json](../../fixtures/perf/conditions.json)。[全体design](../../.aidev/works/20261114-rust-migration/design.md)の予算を弱めず固定する。WSL2での最初の採取ではRustの操作用TUIだけに検査用中継が入った。アイドル、負荷、打鍵は両版を直接接続して採り直す。負荷・遅延・連続運転と製品全体の性能は別の測定で扱う。

```sh
python3 tools/perf/protocol.py generate fixtures/perf --check
python3 tools/perf/test_protocol.py
python3 tools/perf/test_sample_linux.py
```

予備baselineはwarmup5秒/30秒サンプル×3で、PSS中央値141.49MiB。正式条件の代用にはしない。manifestには予備の3raw測定/summary/environmentのhashと、source/dist同値が未検証である制限を保持する。

## 正式な比較手順

1. 比較するsource commitと実行artifact hash、OS/runtime/CPU/電源、プロセス群/有効機能/接続数/拡張設定を記録する。両側で同じ機能と入力を使う。新旧を同時実行せず交互に採取する。
2. 新しい隔離state-dir・port・合成プロジェクトだけを使用する。実利用のstate/paneや認証情報をコピーしない。pane数1/9/32、132列43行、scrollback5000を別ケースにする。
3. idleは60秒warmup、180秒を1秒間隔、3回。Linuxは対象群のPSS合計とCPUを採取する。Windowsのserver/TUIはPrivate Bytes、desktopはPrivate BytesとWorking Setを別指標で記録する。RSS合計を解放RAMとして扱わない。
4. loadはhash固定のANSI corpus 1MiBを64KiB毎秒で送り、未処理queueがなくなるまで待つ。問い合わせ応答/resize/再接続は別ケース。corpusはtext ANSI/Unicodeで、画像機能の合格を意味しない。
5. startup/latencyは操作・cold/warm条件別に30回。p95はnearest-rankで求める。cold/warmはアプリ状態/cacheの条件を記録し、OS page cacheの強制破棄や完全coldを暗黙に仮定しない。
6. 一定負荷30分の安定性は、安定した最初/最後の5分を比べる。外れ値・失敗・noiseを保存し、都合のよい値だけを採用しない。失敗trialの削除や成功分だけのpercentileを許可しない。

## Linuxの読み取り専用collector

隔離して起動した対象PIDを明示する。server+TUIの群にNode拡張/Python/外部agentを混ぜず、製品全体は別に同じ有効機能で測る。collectorはプロセスを起動/停止せず、argv・環境・会話を読まない。

```sh
python3 tools/perf/sample_linux.py --pid SERVER_PID --pid TUI_PID --out /tmp/isolated-trial.json
```

collectorは`smaps_rollup`のPSS/RSSとstatのCPU時間を読み、starttimeを照合してPID再利用を拒否する。CPUは1論理コア100%。読取は同時原子的な全群snapshotではなく、観測コスト・共有ホストのnoiseを別途記録する。仕様の根拠は[Linux kernel proc documentation](https://www.kernel.org/doc/html/latest/filesystems/proc.html)と[proc_pid_stat manual](https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html)。

出力はcollector fragmentであり正式な測定manifestではない。呼出側がcommit/artifact/有効設定/群を付け、3trial（startup/latencyは30trial）を保存する。

```sh
python3 tools/perf/protocol.py validate MEASUREMENT.json --conditions fixtures/perf/conditions.json
```

validatorはschema/条件/単位/全trial/失敗/noise/raw samplesを検査する。syntheticや失敗を含む記録は比較対象にせずexit3、不正はexit2。正常でも結果は`not-compared`で、予算合格を返さない。macOSのPSS collectorは未検証なので現時点で比較適格とはしない。Windows/desktop/PTY load/startupの実際の採取adapterと新旧比較はW1b/W3/W5/W6で接続する。

採取は1秒のabsolute deadlineに合わせ、readコストを次の待機へ積み重ねない。validatorはnominal intervalとraw interval/終端を照合し、scheduling jitterの許容は500msと明示する。warmup600秒のような別条件や、短いburstサンプルを180秒測定として扱わない。load記録には`inputStartMs`/`inputEndMs`/`drainedAtMs`を含め、16秒の入力とdrainを覆う窓を要求する。

roleは実装に依存しない分類で、server-tuiはserver/tuiと必要なpty-helper/terminal-workerだけ、desktopはdesktopまたはdesktop-core+desktop-uiとmedia-helperだけを対象にする。旧Electronの表示用子もdesktopへ分類し、外部agentは混ぜない。product-totalはserverに加え、実際に有効なdesktop/Node・native拡張/Python/WebView/browserの群を記録する。role名だけでプロセス選別を証明できるものではなく、実際のPID群とcollector fragmentを併記する。

stabilityの30分は`workloadId=ansi-loop-v1`、corpus hash、64KiB/s、総入力1800×65536bytesとinput start/end/drainを記録する。無負荷の30分を一定負荷ケースとしない。drainが入力終了後に続く場合もraw採取を継続し、安定性の最初/最後の5分は入力再生中の時刻から選ぶ。raw時刻はabsoluteな1秒slotからのphase driftも照合する。

## 端末エンジンの予備比較

[20261114-terminal-engine-memory](terminal-engine-memory.md)で有限engineだけを測定。履歴5000行・32端末ではRust PSS約525MiB、旧Node約417〜424MiB（幅6/11）であり、保持表現の最適化を先行する。正式server/TUI/製品性能の合否は未判定。

16byte Cell（20261114-terminal-compact-cells）の反復比較で、32履歴端末は旧Rust約525→新約361MiB、PSS比約0.688（両幅）。固定rich条件も約564→405MiB。ReadyまでのCPU診断値も増えていない。[実測と条件](terminal-engine-memory.md)を参照。正式製品予算の合否は未判定。

## Linux Rust版のアイドル校正

LinuxのサーバーとTUIを同じ配布用実行ファイルから起動し、1・9・32ペインを実際に描画して、二つのプロセスの合計PSSとCPUを採取する。各内側PTYは132列43行、履歴上限5000に揃える。合成PTYは入力待ちで、測定前の履歴は空。5秒待機後、1秒間隔の20サンプルを各条件3回記録する。 [実測値と生データ](../../.aidev/works/20261122-native-linux-idle-calibration/test-result.md)

```sh
PYTHONDONTWRITEBYTECODE=1 python3 tools/perf/linux_tab_idle.py \
  --binary /path/to/soda --commit FULL_SOURCE_COMMIT --out /tmp/soda-idle-new.json
```

Linuxのユーザー名前空間を利用できる環境と `unshare`、`ip`、既存の実PTY試験の依存が必要。外側端末の描画確認には `web/` のNode.js依存を使い、CPUとPSSの採取対象はRustの二つのPID。出力先には新規ファイルを指定し、`--quick` で各条件の採取経路を約数秒ずつ観測できる。ここで示す短時間値と正式比較の条件は後で揃えた。最初の長時間採取の生値は「WSL2の初回採取」を参照。

## 固定Node版のアイドル校正

固定TypeScriptソースをクリーンに展開し、既定のビルドで通常のサーバーとTUIを生成する。ソース、依存ロック、Node実体、ビルド出力と実際に使ったnode-ptyを識別してから起動する。Linuxで名前空間と状態を分離し、通常のTUIを実PTYに表示してから採取する。 [ビルド手順](../../.aidev/works/20261122-native-node-reference-calibration/build.md) [実測値と生データ](../../.aidev/works/20261122-native-node-reference-calibration/test-result.md)

```sh
PYTHONDONTWRITEBYTECODE=1 python3 tools/perf/linux_node_idle.py \
  --binary "$node_binary" --archive "$node_dir/reference-source.tar" \
  --source "$node_dir/source" --provenance "$node_dir/provenance.json" \
  --out "$node_dir/idle-calibration.json"
```

Nodeの通常TUIは操作可能で、内側PTYの132×43を保持するため制御WSを1本追加する。その接続の処理はNodeサーバーに含まれる。Rustの短時間校正は読み取り専用タブと一つの接続を使う。以下の初回アイドル採取では、両版で操作用TUIと寸法保持の追加接続を使う。

## WSL2の初回採取と直結への変更

2026-11-23に固定Node版とRust版を交互に測定した。NodeのTUIはサーバーへ直結し、Rustだけにフレーム単位の検査用中継が入った。下表は初回のアイドル実測の記録で、直結の性能予算判定は再採取で行う。1・9・32ペイン、132列43行、履歴5000、両版で2本の管理WSを使った。各条件・各版で60秒待機した後、1秒間隔で180点を3回採取した。[固定条件と全生データ](../../.aidev/works/20261123-native-paired-linux-idle/test-result.md)

| ペイン数 | Node PSS (MiB) | Rust PSS (MiB) | PSS削減率 | Node CPU | Rust CPU |
|---:|---:|---:|---:|---:|---:|
| 1 | 133.38 | 26.17 | 80.4% | 1.031% | 0.043% |
| 9 | 147.83 | 46.03 | 68.9% | 1.618% | 0.046% |
| 32 | 167.84 | 102.69 | 38.8% | 2.157% | 0.046% |

この採取では全条件でPSSはNode版の70%以下、CPUはNode版の80%と0.5%の大きい方以下だった。PSSは計測群の合計の中央値、CPUは1論理コアを100%とした時間加重平均。Rustの実行物は `eed0a514`、Nodeの固定ソースは `176b2025`。この結果の範囲は同じ環境の基盤アイドル時。端末出力負荷、応答、長時間、拡張や音声・デスクトップを含む製品全体はそれぞれ個別に測る。

打鍵の診断では同じ固定Rust版で旧中継時47.9〜49.1ms、直結時1.6〜3.4msのp95を観測した。中継の下流でTCP_NODELAYを有効にした場合も1.9〜2.8msだった。旧試行を保存し、両版とも2本が直結する状態でアイドル・端末負荷・打鍵・連続負荷を再採取する。[診断と変更点](../../.aidev/works/20261123-native-paired-linux-direct/research.md)

## WSL2の直結での打鍵

各版・各ペイン数で3打鍵ずつ暖機し、続く30打鍵を、外側TTYへキーを書いてから同じ画面の対応セルに描画するまで測った。全180打鍵が有効。1・9・32ペインのp95はNode版6.559・6.099・7.089ms、Rust版1.846・1.654・2.931msで、全条件で予算を満たした。両版とも操作用TUIと寸法保持用の2接続をサーバーに直結し、開始と終了にソケット所有を照合した。[固定条件と全測定値](../../.aidev/works/20261123-native-paired-linux-input-latency/test-result.md)

## WSL2の直結での端末出力負荷

1・9・32ペインの第一ペインで同じ1MiBのANSIを64KiB/秒で出し、両版各3試行の実描画完了までを採取した。合計PSSはNode版243.58・256.22・280.40 MiBからRust版46.51・67.77・123.85 MiBになり、80.9%・73.5%・55.8%減った。CPUは論理1コアを100%としてNode版8.486%・9.790%・10.225%、Rust版16.194%・15.841%・15.821%。全条件でPSSは予算内、CPUは予算を超過した。[条件と全18試行](../../.aidev/works/20261123-native-paired-linux-load/test-result.md)

## WSL2の直結での管理RPC

通常の管理WSで現在のワークスペース、タブ、ペイン構成を取得した。両版の1・9・32ペインで各30回、1回ずつ送信し、対応する返信の受信完了までを計測した。p95はNode版0.976・0.969・0.948ms、Rust版0.517・0.629・0.833ms。いずれも予算内。両版とも採取用の第三接続を同じPythonから実サーバーへ直結した。[条件と全180標本](../../.aidev/works/20261123-native-paired-linux-layout-rpc/test-result.md)

## WSL2の直結での冷起動と温起動

実サーバーを起動する直前から、操作用TUIの全ペインを描画し、外側TTYへ送った最初のキーの応答を同じTTYで受けるまでを計測した。冷起動は未初期化状態、温起動は各版自身の通常保存を複製した状態で始める。1・9・32ペインの冷温それぞれを両版で30回ずつ測り、全360試行が有効だった。

| 起動 | ペイン | Node p95 (秒) | Rust p95 (秒) |
|---|---:|---:|---:|
| 冷 | 1 | 1.495 | 0.266 |
| 温 | 1 | 2.216 | 0.318 |
| 冷 | 9 | 4.376 | 1.664 |
| 温 | 9 | 3.867 | 1.827 |
| 冷 | 32 | 11.969 | 5.879 |
| 温 | 32 | 11.027 | 6.358 |

Rust版のp95は同条件のNode版から42.3〜85.7%短縮し、全条件で予算内だった。拡張・音声・デスクトップウィンドウを含む構成と、Windowsネイティブ・macOSの起動は別の測定になる。 [条件と全360試行](../../.aidev/works/20261123-native-paired-linux-startup/test-result.md)

## WSL2の直結での30分連続負荷

固定のANSI出力を第一ペインへ64 KiB/sで30分流し、最後の描画まで実端末で観測した。同じ条件のNode版とRust版を1・9・32ペインで各3回動かし、18試行がすべて成立した。最初と最後の実負荷5分における、サーバーと操作用TUIの合計PSS中央値を比べた。

| ペイン | Nodeの最大増加 | Rustの最大増加 |
|---:|---:|---:|
| 1 | 5.22% | 0.94% |
| 9 | 8.98% | 0.48% |
| 32 | 6.77% | 0.27% |

Rustの全9試行が5%の増加予算を満たした。固定実行物はNode版 `176b2025` とRust版 `eed0a514`。 [固定条件、試行ごとの値と全生データ](../../.aidev/works/20261123-native-paired-linux-stability/test-result.md)

## WSL2の製品全体・デスクトップ待機・WebView閉鎖（2026-12-16 正式測定・受入見送り）

固定Node版 `176b2025`（Electron 45.1.0・常駐 Python `worker.py`・合成 Node 拡張・headless Chromium Vue）と現HEAD Rust版（`686ee0a4`、`soda` / `soda-desktop-assistant` / `soda-desktop-webview`・同一合成 Node 拡張・VOICEVOX CORE 0.17.1 オンデマンド話者一覧・同一 headless Chromium Vue）を WSLg XWayland（`DISPLAY=:0`, `GDK_BACKEND=x11`、Balanced 電源プラン前後照合）で交互に計 72 試行採取し、全マニフェストが `tools/perf/protocol.py validate` を通過した。[全実測・生データSHA-256](../../.aidev/works/20261216-native-wsl-product-total-perf/test-result.md)

- **ネイティブデスクトップ待機（ペイン 0・WebView 閉、6 試行）**: Node Electron 45 PSS 353.13 MiB / CPU 0.043% に対し、Rust GTK は PSS **24.38 MiB**（**0.069×**, -93.1% ≪ 予算 0.60×）/ CPU **0.000%**（≪ 予算 0.500%）。全通過。
- **WebView 閉鎖（30 回、予算 ≤5.0 秒）**: 最大 **537.6 ms**・p95 **402.0 ms**。30/30 で `WM_DELETE_WINDOW` 実閉鎖・WebKit 子回収・同一 `run_id` の PTY 継続・再接続を確認。全通過。
- **製品全体アイドル（1・9・32 ペイン、18 試行）**: PSS は Node 996.35 / 1245.89 / 1384.99 MiB → Rust **578.91 / 820.27 / 1032.81 MiB**（**0.581× / 0.658× / 0.746×**, 全通過）。CPU は 1 ペイン（2.577% → 1.933%, 通過）に対し、9・32 ペインは **31.453% / 55.810%** で予算（≤1.05B）を超過。
- **製品全体負荷（1・9・32 ペイン、18 試行）**: PSS は Node 1201.71 / 1459.75 / 1616.97 MiB → Rust **807.41 / 1011.34 / 1135.86 MiB**（**0.672× / 0.693× / 0.702×**, 全通過）。CPU は 9 ペイン（406.8% → 341.7%, 通過）に対し、1・32 ペインは **512.7% / 453.1%** で予算（≤1.05B）を超過。
- 製品全体 CPU 超過があるため `T11.02.wsl-full` は未受入（`remaining`）を維持し、マルチペイン Web 描画 CPU の最適化を後続 work で扱う。

## WSL2の製品全体 CPU 最適化後の正式再測定（2026-12-16 受入）

上記 3 件の原因（① `Method::AgentDisplayWatch` の WS 受信サイズ上限未登録による 7 ペイン以上の 1008 無限再接続ループ、② `NativeDisplay.paint()` の毎フレーム無条件 `term.options.theme` 代入による WebGL テクスチャアトラス破棄、③ `>16` ペイン時の 250ms 固定観測周期と `agent_display_changed` 同一 `rows` 重複送信による `"absent"`↔`"unknown"` フリップ）を修正した Rust 固定版 `25075a93`（`soda` SHA-256 `0bbef2ff...`）と同一 Node 固定版 `176b2025` で、製品全体アイドル・負荷の計 36 試行（各 1・9・32 ペイン × 3 ラウンド）を Balanced 電源プラン下で再測定した。全 36 試行 failure=0、全 12 マニフェストが `validRecord=True, eligibleRecord=True` を通過し、全条件で PSS・CPU とも Node 基準を下回り **`T11.02.wsl-full` を受入した**。[全実測・生データSHA-256](../../.aidev/works/20261115-native-sodashitsu/20261216-native-wsl-product-total-cpu-opt/test-result.md)

- **製品全体アイドル（1・9・32 ペイン、18 試行）**: PSS は Node 1000.99 / 1232.57 / 1374.26 MiB → Rust **572.06 / 701.60 / 780.77 MiB**（**0.571× / 0.569× / 0.568×**, 全通過）。CPU は Node 3.101% / 3.901% / 6.656% → Rust **2.140% / 2.376% / 3.283%**（**0.690× / 0.609× / 0.493×**, 全通過。32 ペインは修正前 55.810% から 1/17 に削減）。
- **製品全体負荷（1・9・32 ペイン、18 試行）**: PSS は Node 1198.89 / 1444.62 / 1597.58 MiB → Rust **836.96 / 1021.74 / 1107.63 MiB**（**0.698× / 0.707× / 0.693×**, 全通過）。CPU は Node 542.040% / 521.649% / 509.816% → Rust **469.054% / 415.158% / 374.998%**（**0.865× / 0.796× / 0.736×**, 全通過）。
- **ネイティブデスクトップ待機（AC4）・WebView 閉鎖（AC5）**: `soda-desktop-assistant` / `soda-desktop-webview` は不変更（SHA-256 一致確認）のため上記正式結果（0.069× PSS / 0.000% CPU、30/30 最大 537.6 ms）を継承。

## Windows 11 正式比較・受入（2026-12-17 `T11.02.windows` 受入）

- **根拠**: `.aidev/works/20261216-20261217-native-windows-perf/test-result.md`、`evidence/formal-windows-desktop-standby.json.gz`（SHA-256 `34699d29...`）、`evidence/formal-windows-tui-client.json.gz`（SHA-256 `478c9330...`）
- **条件**: Windows 11 (`Windows-11-10.0.26300-SP0`), AMD 24 論理コア, 電源プラン `Balanced`（測定前後で `powercfg /getactivescheme` 確認）。Node 参照版 `176b2025`（Windows 隔離 Node `v26.13.1` + Electron 45 Windows）vs Rust 最新版（`soda-desktop-assistant-win.exe` SHA `dce68e8d...` / `soda-tui.exe` SHA `b96c7a0c...`）。Win32 読み取り専用コレクタ `tools/perf/sample_windows.py` により 60s warmup + 180s @ 1s × 3 往復交互、全 24 試行 `failure=0`・`scheduleErrors=0`。
- **Desktop Standby（`native-desktop`, ペイン 0, WebView 閉, 6 試行, 全 4 マニフェスト `protocol.py validate` 通過）**:
  - Private Bytes: Rust **1.40 MiB** vs Node **144.75 MiB**（**0.0097×**, -99.0%, 予算 ≤ 0.50× **PASS**）
  - Working Set: Rust **9.92 MiB** vs Node **380.10 MiB**（**0.0261×**, -97.4%, 予算 ≤ 0.60× **PASS**）
  - 平均 CPU%: Rust **0.000%** vs Node **0.107%**（予算 ≤ 0.500% **PASS**）
- **TUI Client（1・9・32 ペイン構成待機, 132×43, scrollback 5000, 18 試行, WSL2 サーバー接続）**:
  - 1p（完全同条件）: Private Bytes **1.37 vs 84.93 MiB**（**0.0161×**, 予算 ≤ 0.70× **PASS**）、Working Set **7.22 vs 78.61 MiB**（0.0919×）、CPU **0.000% vs 0.017%**（**PASS**）
  - 9p（Rust 単一ペイン attach vs Node タブ全体描画）: Private Bytes **1.35 vs 87.95 MiB**（**0.0154×**, **PASS**）、Working Set **7.23 vs 81.43 MiB**（0.0888×）、CPU **0.003% vs 0.020%**（**PASS**）
  - 32p（Rust 単一ペイン attach vs Node タブ全体描画）: Private Bytes **1.50 vs 94.98 MiB**（**0.0158×**, **PASS**）、Working Set **7.34 vs 88.11 MiB**（0.0833×）、CPU **0.006% vs 0.014%**（**PASS**）
- **Windows `server-tui`**: **比較不成立**（Rust `soda serve` は Linux/WSL2 専用のため Windows ネイティブサーバーが存在しない。2026-12-16 利用者判断に基づき明示記録）。

## 非 WSL ネイティブ Linux（GitHub Actions `ubuntu-latest`）正式比較・受入（2026-12-17 `T11.02.linux-native` 受入）

- **根拠**: `.aidev/works/20261217-20261217-native-linux-ci-acceptance/test-result.md`、GitHub Actions 実行 `50071629178`（`load` / `input-latency` / `layout-rpc` / `terminal-snapshot`）・`50060126030`（`idle` 18 試行）
- **条件**: 非 WSL Ubuntu 24.04 x86_64 GNU（`ubuntu-latest` VM、`WSL_DISTRO_NAME`/`WSL_INTEROP` 非存在、`/proc/version` 非 Microsoft カーネル）。Node 基準版 `asaomaro/sodashitsu-ts@adb7e3f5470ec0f88c6f45e4823666ac8002e34e`（`176b2025~1`、差分は拡張テスト 2 ファイルのみでランタイム同一）vs Rust 固定版 `soda`（SHA-256 `67807327...`）。`fixtures/perf/conditions.json` 準拠（1/9/32 ペイン・132×43・scrollback 5000）、全 5 シナリオ **30/30 マニフェストが `validRecord=True, eligibleRecord=True, failures=0`** を通過し全予算達成。
  - **`idle`（18 試行、60s warmup + 180s @ 1s × 3 往復交互）**:
    - PSS 比: 1p **0.2873×** / 9p **0.3988×** / 32p **0.5939×**（予算 ≤ 0.70× **全 PASS**）
    - アイドル CPU: 1p **0.0259% vs 0.5481%** / 9p **0.0278% vs 1.2240%** / 32p **0.0315% vs 6.5369%**（32p で **207× 低 CPU**、予算 **全 PASS**）
  - **`load`（18 試行、1 MiB `ansi-load.bin` @ 64 KiB/s × 3 往復交互）**:
    - PSS 比: 1p **0.2835×** / 9p **0.3554×** / 32p **0.5570×**（予算 ≤ 0.70× **全 PASS**）
    - 負荷 CPU: 1p **4.20% vs 7.06%** / 9p **4.78% vs 9.66%** / 32p **5.14% vs 16.30%**（32p で **3.17× 低 CPU**、予算 **全 PASS**）
  - **`input-latency`（p95、30 回 × 1/9/32p）**: **0.829 vs 4.618 ms** / **0.789 vs 4.937 ms** / **0.826 vs 8.009 ms**（最大 9.7× 高速、**全 PASS**）
  - **`layout-rpc`（p95、30 回 × 1/9/32p）**: **0.243 vs 0.326 ms** / **0.287 vs 0.309 ms** / **0.191 vs 0.483 ms**（**全 PASS**）
  - **`terminal-snapshot`（p95、30 回 × 1/9/32p）**: **0.965 vs 2.559 ms** / **1.057 vs 1.825 ms** / **1.111 vs 1.965 ms**（**全 PASS**）

## macOS 15.8.3（GitHub Actions `macos-15-intel`）正式比較・受入（2026-12-18 `T11.02.macos` 受入）

- **根拠**: GitHub Actions 実行 `50168771396`（`macos-acceptance-evidence/smoke_macos_perf.json`）、`scripts/smoke_macos_perf.py`
- **条件**: macOS 15.8.3 (`Darwin 24.6.0`, `x86_64`, Intel Core i7-8700B @ 3.20GHz, 4 コア, 14 GiB RAM)。Rust `soda-tui`（Mach-O SHA-256 `56c495b3...`）vs Node.js `v22.23.2` 基準プロセス。macOS `/bin/ps -axo pid=,ppid=,rss=,pcpu=` により 5s warmup + 15s @ 1s × 3 往復交互（AB/BA/AB、全 6 試行 failure=0）。メモリ単位は RSS MiB。
- **TUI Client（132×43 接続待機、3 往復交互）**:
  - RSS 中央値: Rust **2.164 MiB**（試行 2.137 / 2.164 / 2.207）vs Node **27.059 MiB**（試行 27.234 / 27.012 / 27.059）→ 比 **0.0800×**（-92.0%、予算 ≤ 0.70× **PASS**）
  - 平均 CPU%: Rust **0.0000%** vs Node **0.0556%**（予算 ≤ 0.500% **PASS**）
- **macOS `server-tui`**: **比較不成立**（Windows 11 と同様、Rust `soda serve` は Linux 専用のため macOS ネイティブサーバーが存在しない。明示記録）。

