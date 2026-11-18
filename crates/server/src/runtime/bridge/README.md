# Native private B bridge

通常の`Server::start`が毎bootに新しいinstance UUIDを作り、同じStateFiles/Flockの下でprivate `bridge.json`を公開する。Linux abstract Unix socketはUUID由来の固定長の名前。長い/日本語/空白を含むstate directoryをsocket名やremote commandへ結合しない。旧形式の読み込み/変換/引継ぎはない。

- `endpoint`はactual private root/record identityを検証する。CLIとBの両側がkernel UIDを照合し、Bの`VerifiedUnixPeer`はactual accepted socket・checked root・Attach instanceからだけ作る。frame/body/headerのUIDからは作れない。
- `service`はphysical8、bootstrap5秒、actual listener/reader/writer/inner IOとrealm owner timerを所有する。bad peerは当該linkを終える。actual保存rootのidentity/mode/lock破損を検出したときは別扱いとし、actual ClientsをFaultにして既存realm/WS/current authorityも閉じる。namespace検証と失効通知は最大8件のowned monitorでStateFiles leaseとともに保持し、caller取消後もactual IO/通知完了までin_flightに数える。`Owner::drained`はphysical/virtual joinまで。通常runtimeのbroker/Auth/FileIOが実終結した後に`Owner::wait`でfinishを渡し、自分が公開したidentityのrecordだけをcleanupする。futureを取消してもjoin handleは保持する。
- `realm`はglobal64/perlink16、summary/terminal-clientのexact role、固定の256bit resume capability、最大24h/切断後60秒の論理寿命を持つ。detachは旧actorを閉じ、Detachingの間にguard外でactual Clientsを失効させ、通知完了後にだけDetachedを公開する。resumeは同UID/instance/realm/token、actual table取得後の時刻とpeerで判定する。旧actor/WS connection grantは復活しない。受付済みbroker jobのownerだけを同secretで保持し、入力/仕事を再送しない。
- `mux`/`stream`/`io`はCoreのstrict frameとbyte ringへactual AsyncRead/Writeを結線する。16channel、各方向64KiB credit、Data16KiB、control4KiB、有限outbox/one writer/fair scheduling。WINDOWはactual downstream read時だけ。HalfClose/Closeの開始と実write完了を区別し、actual stream/job/IO終了まで枠を返さない。受付前拒否は相関したErrorとUUID tombstoneだけで扱い、架空のClose ACKを作らない。受付応答と取消が交差してもclosingを解除せず、未受付Errorと交差した実Closeには一度だけ実ACKを返す。
- `dispatch`はrole/path/method/URI/headerをouter guardで閉じてからknown internal Hostへ正規化する。actual actor付きShared viewは通常と同じAuth/Clients/Hub/broker/transport64を使う。一般TCP routerはCookieだけ。Cookie/Authorization/Originやcredential/recursive machine/app/extension/display/artifact routeを転送しない。WSのconnection/run/input fenceはBのactual leaseが発行・検証する。permitはupgradeしたIOにも残り、実dropまで戻らない。
- `summary`はSourceのinitial/実publication通知だけでworkspace UUID/短いlabel/tab/pane件数を配信する。64workspace/32KiB、UTF8境界とJSON escape後のbyte上限を守り、truncationを明示する。端末/履歴/モデルの背景pollや端末購読は作らない。idle/書込待ちのどちらでも実channel Closeを待機し、片方向HalfCloseは閉鎖と混同しない。
- `stdio`はfixed引数なし`soda bridge`の内部入口。最初のbounded Connectだけからdirectoryを受け、actual endpoint/UID/instance/nonceを確認したHelloだけをbinary stdoutへ出す。current-thread runtimeとprivate OwnedFd/AsyncFdでpipe/socketを扱い、stdinを読む専用blocking workerは作らない。Tokio1.54のunsafe登録1箇所はOwnedFdの固定所有をこのprivate型で保証する。片側EOFで他方向の入力を待たず終了する。stderrは固定の有限errorだけ。

恒久検証は`./scripts/smoke --machine-bridge`。Core/関連server unit/normal認証/HTTP-PTY-WS回帰と、isolated HOME/cwd/長いUTF8 state directoryでactual server/CLI processを動かす。Bが動作し続ける間のbridge切断はBのPTYを停止しない。B自体の通常shutdown/restartは実資源を回収し、保存したentity UUIDを維持し、新bootで旧realmを拒否する。

A側SSH owner/registry/proxy/管理Vueと二server共同受入は兄弟03〜05と親統合で行う。このB側確認だけでmachine機能全体や他OS、actual第二UID process、正式PSS/CPU測定を受入済みとしない。
