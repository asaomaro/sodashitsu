# 担当観測のcore（開発者向け・結線中）

現在の実装範囲はRustの`agent-observation`/PTYの観測基盤です。サーバの認証/HTTPとVueの担当情報画面は後続工程で接続します。このcoreの合格は、利用者向けAPI/画面や移行全体の完了を意味しません。

所有するPTYの前面groupと、そのowned session/tty/祖先に結び付いたプロセスだけを読みます。任意のPID/pathを要求するAPIは提供しません。PIDだけで担当IDを決めず、pinしたproc directory、birth、実行ファイルとcurrent runを照合します。同じ実体を連続観測した場合はUUIDを維持し、前面の交代/exec/失効/不明/停止後は再利用しません。観測間に証拠を残さず起きた交代まで検出できるとは主張しません。通常再起動で旧PIDへ接続しません。

種類が識別できてもモデルの準備完了を示しません。Claude/Codexの限定された画面について、空composer/working/permissionの形を確認できた場合だけ推定状態を出します。画面の字やプロセス名は偽装できるため、認証/実report/指示の送信許可には使えません。無一致、認証・過去ログ・途中描画、未知の表示/言語/幅/設定はunknownです。Muse/agy/Copilotのnative名は識別対象ですが状態はunknown、一般Node等の引数全文から種類を推測しません。

開く/更新等のconsumer demandから読む設計で、未使用paneを常時pollしません。画面はactive下部24行/256列/8192cell/32KiB、procは32 process/64 thread/深さ8/合計128KiB、単一材料4KiB、cooperative deadline1秒で有界です。proc childrenは走行中に欠落し得るため、「見えなかった」ことを不存在の証明にしません。失効5秒は結果を古くするだけで新たなIOを発生させません。

raw画面/会話/argv/絶対host path/OSの自由なエラー文を公開DTOへ出しません。coreはactual sessionや入力grantを生成せず、サーバ側が現在caller/workspace/pane/run/画面revision/foreground/停止を最終確認する責任を持ちます。accepted IOのworker/lease/停止の結線はruntime工程の受入対象です。

Linuxの専用PTYとprivate ELF/VT fixtureで検証しています。他OSと正式PSS/CPU/性能比較、実モデル/実アカウントは未検証です。JS拡張のNode、音声のPython、Vue維持とnative desktop方針を変更しません。Node版との引継ぎ/互換reader/初回移行処理はありません。

恒久検証は`./scripts/smoke --agent-observation-core`。releaseのcore/PTY/unsupported契約テストと、private HOME/cwd/PATHで動く実exampleを使います。実exampleの`codex`は専用のcatコピーであり、本物のCLIやモデルを起動しません。現行API/Vueの結合検証はこのコマンドだけでは受入できません。
