# 仕様: Rust server認証サービス

## 概要 / 根拠
research A1–A7のAuthService/AuthFileとdummy oracleを基準に、crates/serverのopt-in auth moduleへ移す。HTTP/WS/Origin/OTP/実state IOは後続。APIのRust型は変えてよいが、通常の資格情報・保存shape・Cookie・失効/期限の意味は維持する。

## 公開境界
AuthService::start(storage: Arc<dyn AuthStorage>, options)でTokio workerを起こし、clone可能handleを返す。AuthStorageはload -> Result<Option<AuthData>, StorageError>とsave(AuthData)のSend boxed future。Noneだけを未作成として空データにする。破損/未対応/保存失敗は固定エラーで返し、勝手に新しい資格情報へ置換しない。

CommandはInitialize/EnsureToken/Login/IssueSession/Logout/PersistTouched/ResetToken/Shutdown。submitは即時のtry admissionでOperationを返す。ReplyはUnit/TokenIssue{created,token}/Login{session_id:Option<Secret>}/Session{session_id}。Operation::waitまたはwait_untilで結果を待ち、timeout時は同じOperationで再待機できる。結果取得済みはAlreadyCompleted、timeoutは失敗確定と混同しない。caller/Operationがdropされても受理済commandはworkerが最後まで所有する。

verify_session(Option<&str>)->boolとcredential_version()->Secretは共有memoryを短時間lockして同期に確認する。verifyへstorage/crypto awaitを入れない。Cookie helperは単独利用可。IssueSessionは内部の認可済みcaller専用であり、これ自体を外部未認証RPCへ出さない。

## 所有 / 保存 / 並行性
通常mutationは単一actorでFIFO処理し、snapshotのsave完了を待ってから次mutationへ進む。元のauthWrites列の順序を保つ。verifyは共有memoryのlastSeenだけ更新し、actorはlockを持ったままawaitしない。workerがstorage futureを所有し、caller取消で破棄しない。storageが完了しない場合もworker1と有限queueだけが残り、次の書込みを追い越させない。IO timeout/結果不明の確定は後続persist adapterが責任を持つ。

ResetTokenだけはadmission成功時に即時失効する。channel/全体permitを予約→短いstate lockでpending rotationsを増やす・live列を捕捉・session/memoをclear→commandを送る。workerの保存待ちの後ろへ失効を遅らせない。channel予約失敗時はstate不変更。pending rotation中/失敗ラッチ中はversion空、verify/login/issueを拒否する。crypto前後/保存後でもversionを再確認し、古い版の発行を返さない。resetが複数queuedなら全resetが終わるまで失効状態を維持する。

reset workerは新tokenを生成しtoken fieldを更新→session空のsnapshot保存→捕捉したlive IDをRevocationSinkへ通知→pendingを減らす。失敗も既存sessionを失効のまま通知し、failed latchを残す。成功resetでだけfailed latchを解除する。原典の失敗経路で通知が欠け得る点よりfail-closedに強める。通常成功の通知順は元と同じ。失効通知はqueued/active resetとlive除去前のLogoutがowned leaseとして保持し、通常完了で通知してdisarm、取消/dropでも通知する。sinkは固定1個の同期callbackで、state lock外で呼び、panic時はserviceをfail-closedに終了する。イベントを捨てるbounded broadcastへ置換しない。sinkは待たずに接続失効を適用する責務を持ち、後続serverが結線する。

issue/loginは成功save後だけIDを返す。unknown logoutは保存せず、通知は行う。保存失敗時は原典同様memory更新済みの場合があり、未永続化と固定errorで明示する。updateをrollbackして古い資格情報を再承認しない。Shutdownはadmissionを閉じ、先行intentを完了後touch保存して終了する。全handle drop時も受理済commandをdrainし、内部senderで自分を延命しない。

## データ / 時刻 / 秘密
AuthDataはschema1、nullable token{salt,hash,createdAt}、sessions[{idHash,createdAt,lastSeenAt}]。通常unknown strip、全文字列必須。schema数値1/1.0の意味を維持。parseは4MiB/serde再帰保護/4096sessionsまで、超過はLimit、lone surrogate/非有限JSONは固定errorで拒否。serializeは原典shape/camelCase、明示的to_jsonだけを提供する。Debugはtoken/hash/session/raw Cookieをredactし、Error/ログにもsecretを入れない。Secretは明示exposeだけで文字列を読む、Debugはredacted。定時間性とメモリzeroizeの完全保証を混同しない。

Node自身が保存するcanonical UTC millisecond ISOをchrono0.4.45でparse/formatし、再format一致で検証する。epoch0は原典のDate.parse(...)||nowに従いnowとしてmemoryへ入れる。他の時刻表現/無効文字列はUnsupportedTimestampでloadを止め、空のauthへ作り直さず、黙ってnowへ延命しない。このfail-closed差とJSON/予算差を資料とfixtureへ明示する。clockはSystemTimeのms、test-supportのみ制御時計。now-lastSeenは広い整数で計算しoverflowを避ける。

TTL=1209600000ms、ちょうどTTLは有効、verifyが最終時刻を延長。touchはlastPersistedから300000ms以上で、実lastSeenを保存。pruneはinitializeとissue時、memoがあればそちらの時刻を使う。dataの順と重複を原典通り保持し、touchのMap集約はfirst insertion order/last valueにする。live ID列は登録順に保持し、reset通知順も一致させる。

## crypto / 有界性
getrandom0.4.3でtoken24/session24/salt16bytesを生成、base64url no padding、salt/hashはhex。scrypt0.12.0 low-level Params::new(14,8,1)/output32を明示し、sha2 0.11.1でsession hash。Node Buffer.from(hex)の有効prefix/奇数末尾の扱いを再現し、expected hash長32でなければ拒否。同長比較はsubtle2.6.1のConstantTimeEq。

CryptoPoolは共用Arc semaphore2、try admissionでBusy、spawn_blocking内部へpermitを移し、caller取消後も計算終了まで保持。重い仕事をasync worker thread上で直接計算しない。actorは同時に1仕事だけを待つが、複数serviceでも共用pool上限を守る。入出力最大64KiB/command、全受理intent32（実行中含む）、queueにsnapshotを持たせない。Cookie入力/出力は16KiB、AuthData4MiB/session4096/live ID合計1MiB、sink1個。追跡上限に達した新sessionは認証成功にせず通知対象の欠損を防ぐ。超過は明示的な既知互換差で拒否し、既存の一般的な発行値は32文字で範囲内。

## Cookie
既定soda_session、namedはsoda_session_<name>。cookieNameはHTTP token ASCII/max128、sessionNameは既存のASCII構成/max64の範囲で作る。parseはJS trim集合を明示し最初の同名だけ、decodeURIComponent相当のpercent/UTF8検査、+はそのまま。不正値はNone。buildはencodeURIComponent相当のASCII許容集合と大文字hex、Path=/; HttpOnly; SameSite=Strict; Max-Age=1209600、secureだけ末尾Secure。clearはMax-Age=0。巨大headerはNone/Limitとして拒否する。

## 依存 / feature
crates/serverはdefault空、auth featureでtokio/serde/json/base64/sha2/getrandom/scrypt/subtle/chronoを有効化、test-supportはauthとfixture能力。scrypt0.12.0/subtle2.6.1/chrono0.4.45をpin、scryptはdefault-features=false、chronoはdefault-features=false/stdのみ。既存registry版を不用意に更新しない。依存向きはserver auth→ports/crypto/valueで、extension-hostへの逆依存無し。

## 検証 / AC対応
- AC1: 原典AST captureを拡充し36scenario94step/cookie38/crypto4以上、AuthFile schema境界/epoch0/特殊日時差も捕捉。source/archive/lockをroot照合。
- AC2: 全stepのresult/data/memory/write数/通知/version比較、Node↔Rust salt/hash・再起動・Cookie、ISO/epoch/TTL/touch/prune/重複を検証。
- AC3: barrier storageと制御時計でrotation中/保存遅延・失敗・取消/queue/crypto Busy/timeout再待機・shutdown・secret Debug/errorを検証。受理済仕事のowned completionを点検する。
- AC4: 重要taskcheckとcross、workspace checks1回、committed外部16smoke、fresh finalreview/修正再review、task別local commit、親T6未完了のままserver結線へ継続。

## 次工程
actor/共有fast state/crypto/storage/rotation admissionの所有が複雑なのでarchitecture必須。機能追加を小さく散らさずauth subsystemの一貫した境界として実装する。
