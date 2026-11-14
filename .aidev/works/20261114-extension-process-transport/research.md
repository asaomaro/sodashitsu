# 調査: 拡張プロセスの監督とstdio

## 調査の問い

Q1: 現行の起動/停止/stdioの契約は何か。Q2: async実装で子孫回収とPID再利用をどう分けるか。

## 判明した事実

- F1: 現行ExtensionProcess.startはPOSIXでdetachedなchild、stdin/stdout/stderrのpipeを起動する。
  sendは512行/8MiBのqueue、droppable/coalesce、30秒stall。停止はstdinを閉じ、groupへSIGTERM→2秒後SIGKILL、全体3秒でsettle。
  自然終了でもgroupを掃き、stdio読残しは200msまで。根拠: source-manifest.jsonのroot/packages/server/src/extensions/ExtensionProcess.ts start/send/flush/sweepGroup/closeStdio/doStop、protocol/src/extension.tsの定数。
- F2: legacy commandとenv加工はextensionLaunch.tsの別責務。POSIXは/bin/sh -c、Windowsは絶対ComSpec/taskkill。
  pane認証情報除去とproject PATH加工がある。transportだけでこの承認/環境境界を完成扱いにできない。
  根拠: 同root/packages/server/src/extensions/extensionLaunch.ts extensionArgv/buildExtensionEnv/killTreeCommand。
- F3: Tokio Commandはasync childとpipe、env_clear、process_group/pre_execを提供。kill_on_dropだけではgroupの全子孫回収にならない。
  根拠: https://docs.rs/tokio/latest/tokio/process/struct.Command.html （閲覧表示1.54.1）、Childの終了待ち/Dropの注意。
- F4: nix0.31.3のwaitidはLinux等の限定OSでWEXITED/WNOHANG/WNOWAITを使える。
  原典: https://docs.rs/nix/latest/nix/sys/wait/fn.waitid.html 、download済みnix-0.31.3/src/sys/wait.rsのwaitid/Id/WaitPidFlag。
  killpgとsetsidも同crateのsys/signal.rs、unistd.rsにある。主担当が直接読んだ。
- F5: このWSL2カーネルでwaitid(WNOWAIT)によりexit7を観測し、/procのleaderとpgidを保持したままgroupへ合図し、最後のwaitでexit7を回収できた。
  根拠: waitid-probe.json。これはOS primitiveの観測で、Rust transport完成の証拠ではない。
- F6: Tokio unix signalは同じsignalの複数listenerへ通知し、通知が合流し得る。受信ごとに自分のchildを再確認する必要がある。
  根拠: https://docs.rs/tokio/latest/tokio/signal/unix/fn.signal.html 。signal handlerはlistener drop後もprocess内に残ると記載。

## 影響範囲

extension-hostのfeature=process、Linux supervisor、bounded IO、fixture/smoke。既存frame/line CLIはそのまま。

## 実現性 / リスク

leaderを未回収に保ち、groupへの最後の合図を終えてからChild.waitすることで、後から同じ番号の別groupへ合図する経路を避ける。
外部コードがこのchildをwaitpid(-1)等で勝手にreapすることは許容しない。ECHILD等で所有を失えばgroup合図を止めて明示失敗にする。
setsidで新session/groupを作る。意図的なsetsid等で逃げた子孫はこの方式で封じ込められず、OS sandboxとはしない。
Linux以外では起動を拒否し、未実装の終了保証を代替実装で隠さない。

## 実装アンカー

- A1: 現行ExtensionProcess.ts start/send/sweepGroup/closeStdio/doStop（source-manifest.jsonでhash固定）。
- A2: crates/extension-host/src/lines.rs — 完成したLineReader。EOF tailを勝手にflushしない。
- A3: 新規crates/extension-host/src/process/{mod,io,linux}.rs。
- A4: nix source waitid/Id/killpg/setsid、Tokio Command/Child/Signal API。

## 実装時の注意

既存のdrop/coalesce/rate/restartは後続controllerが担当する。本transportはqueue full等を呼出側へ返し、勝手に承認済み拡張を探して起動しない。
子processのstdout/stderrを一緒にログへ流さず、token/command/envを自動記録しない。

## design への申し送り

送受信budgetにinflight/消費者が保持するpacketも含める。停止報告は受信queueのdrainと分離し、出力を読まない利用者でもstopできるようにする。
停止時間は2秒grace、最大3秒の期限を共通管理。IO taskのabort/pipe closeとdirect childのreap結果を分けて報告する。
EOF後の孤立子孫zombieの最終回収はinitの責任で、groupが消滅したと断定しない。
