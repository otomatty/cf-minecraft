# cf-minecraft

Cloudflareで動くサンドボックスゲームです。Cloudflare Workers と Durable Objects の上で動きます。移動の物理と当たり判定、光源、Java 互換の乱数（jmath）は、本家の仕様に沿った挙動を目指します。地形生成とサバイバルの数値（採掘時間、ダメージ、空腹、レシピ、落とし物など）は自作の仕様で、本家との一致は目標にしません。仕様は docs/ にあります。

今後追加する挙動、数値、地形、バイオーム、レシピ、ドロップも独自に設計します。見た目には、プレイヤーがインストールした公式 Bedrock Samples の素材を使います。効果音には同じパックの `.fsb` を復号して使い、対応する音がない効果音と BGM は合成します。パックの未使用アセットを継続して棚卸しし、ゲームに追加する内容の候補にします。

ブロック、アイテム、採掘のひび、太陽・月・雲、HUD アイコン、炎、爆発には、プレイヤーがインストールした公式の Bedrock Samples の画像を使います。動物・モンスター・他のプレイヤーのモデルとスキンも同じパックから読み込みます。既存ゲームのアセットや、既存ゲームから逆コンパイルしたコードは含みません。コードの一部は、許諾に従って外部のオープンソースのコードを移植・利用しています。詳しくは下の「サードパーティのコード」を参照してください。

遊ぶには Google ログインと、公式の Bedrock Samples のテクスチャのインストールが必要です。テクスチャはブラウザごとに保存し、一時停止メニューの「設定」→「テクスチャ」から入れ替えられます。[対応形式と使い方](docs/texture-packs.md)

モブを追加するときは、パックのエンティティ定義からモデルと画像を解決し、ボーン名に対応する動きと仮パックのデータを追加します。[モブの描画アセット](docs/entities.md#モブの描画アセット)

釣り竿の作り方と使い方は [釣り](docs/fishing.md) を参照してください。

**M2（地形生成）** まで完了し、**M3（サバイバル）** の主な作業も済んでいます。現在は **M4（マルチプレイ基盤）** を進めています。M0 の到達点と計測結果は [docs/m0-report.md](docs/m0-report.md) にあります。進み具合の詳細は GitHub のマイルストーンと追跡 issue にあります。

## 構成

ゲームのロジックは I/O を持たない Rust のコアにあり、同じ WebAssembly を2つの場所で動かします。

- シングルプレイ: ブラウザの Web Worker（統合サーバー）。保存先は OPFS
- マルチプレイ: ワールドごとの Durable Object（専用サーバー）。保存先は SQLite

```
crates/
  jmath/          Java互換の乱数（JDKの実値で検証）
  world/          ブロック、パレット圧縮セクション、チャンク
  worldgen/       地形生成（Terrain・クラシックフラット・仮の丘陵）
  protocol/       パケット定義とコーデック
  sim/            サーバー本体。20TPSのtick、チャンク配信、保存要求
  mesher/         セクション → 頂点（面ごとのクアッド、AO）
  wasm-server/    サーバーのC ABI（ブラウザWorkerとDurable Objectで共用）
  wasm-client/    クライアント側ワールド、メッシュ、レイキャスト
  native-server/  ネイティブ版。決定論の基準値とベンチマーク
apps/web/
  src/client/     WebGPUレンダラー、入力、HUD、統合サーバーのWorker
  src/edge/       入口のWorker（Hono のルーター）と WorldDO
  src/shared/     両ホスト共通のWASMラッパーとtickペーサー
tools/            ビルド、決定論チェック、tick計測、E2E、JDKオラクル
docs/             M0レポート、ADR
```

## 必要なもの

- Rust は rustup で入れます。版、rustfmt、clippy、`wasm32-unknown-unknown` ターゲットは `rust-toolchain.toml` に書いてあり、このリポジトリで最初に `cargo` を実行したときに rustup が入れます（先に入れておくなら `rustup toolchain install`）。
- Node.js 22.18 以降、pnpm 10
- WebGPU 対応ブラウザ

## 動かす

```sh
pnpm install
pnpm dev          # WASMをビルドして http://localhost:5173 で起動
```

開発モードの動作確認では、WASM をビルドしたあとに `node tools/fixture-pack.mjs /tmp/fixture-full.zip` を実行し、タイトル画面で生成した ZIP を選びます。E2E は各ブラウザプロファイルでこのインストール手順を実行します。

| URL | 内容 |
|---|---|
| `/` | タイトル画面（Google ログイン、テクスチャのインストール、シングルプレイ・マルチプレイの選択、ワールド作成、メンバーの招待） |
| `/play.html` | シングルプレイ（統合サーバー） |
| `/play.html?server=ws&world=lobby` | Durable Object のワールド `lobby` に参加 |
| `/play.html?time=18000` | シングルプレイの開始時刻（非負の整数 tick、0=06:00、6000=正午、18000=真夜中）。既存ワールドにも適用、マルチプレイでは無視 |
| `/play.html?autopilot=1` | 入力なしでカメラがスポーン上空を周回 |
| `/play.html?view=10&seed=42` | 描画距離（2〜12）と新規ワールドのシード |

タイトル画面の背景は、テクスチャの未インストール時は昼の空、インストール後はブラウザ内で生成した地形です。保存済みのテクスチャはログイン画面でも使われます。[タイトル背景の描画](docs/title-background.md)

操作: `WASD` 移動、`R` または前進キー（既定 `W`）2回でダッシュ、`Space` ジャンプ（飛行中は上昇）、左 `Shift` スニーク（飛行中は下降）、ジャンプキーを7 tick以内に2回押すと飛行と歩行を切替（開始時は飛行）、`F` で全画面切替（Keyboard Lock 成功時の既定ダッシュは左 `Ctrl`）、左クリック破壊（長押しで250 msごと）、右クリックで設置・使用（設置は長押しで200 msごと）、中クリックでブロック選択、`1`〜`9`/ホイールで切替、`F8` 決定論チェック、`Esc` 一時停止。一時停止中の「設定」で移動・ダッシュ・全画面のキー、マウス感度（0〜200%、既定100%）、縦の視野角（30〜110°、既定70°）を変更でき、設定はブラウザに保存されます。シングルプレイでは同じ設定パネルからワールドを `.mcworld` ファイルに書き出し、新しい名前で読み込めます。Ctrl をダッシュに指定しても Keyboard Lock が使えない間は `R` に切り替わります。

クリエイティブでは E でアイテムを選べます。スポーンエッグを手に持ってブロックの面を右クリックすると、隣のセルにモブが 1 体出現します。[スポーンエッグの一覧](docs/mobs.md#スポーンエッグ)

マルチプレイは切断されても自動で再接続します。別の場所で同じアカウントが接続した場合や、ワールドへの参加が取り消された場合は再接続しません。

オペレーターはチャットで `/weather clear` または `/weather rain` を入力して天候を切り替えられます。[天候の仕様](docs/weather.md)

スキンはタイトル画面の「アカウント・スキン」または一時停止中の「設定」→「スキン」で変更できます。[スキンの設定](docs/skins.md#設定画面)

## テスト

```sh
pnpm test                 # Rust 681件（ignored 2件を除く）+ ホスト側37ファイル
pnpm typecheck
pnpm inventory:assets /path/to/bedrock-samples-v1.26.60.5-full.zip --out docs/asset-inventory.md # WASM のビルド後
pnpm check:determinism:browsers # 準備は docs/browsers.md を参照
pnpm dev                  # 以下は開発サーバーを起動した状態で実行
node tools/determinism.mjs --edge http://localhost:5173
node tools/tick-probe.mjs --players 8 --seconds 60 --view 8
node tools/e2e.mjs        # ディスプレイのない環境では xvfb-run -a を前に付ける
```

E2E でワールドの準備待ちに失敗した場合やタイムアウトした場合は、診断結果を `DIAG` 行と shots ディレクトリ（`--shots`、既定 `/tmp/shots`）の `diag-*.json` に出力し、スクリーンショットを取得できれば `diag-*.png` も保存します。CI では artifact の `e2e` に含まれます。

プルリクエストと `main` へのプッシュで、GitHub Actions（`.github/workflows/ci.yml`）がフォーマットと clippy、Rust のテスト、WASM のビルド、型チェック、ホスト側テスト、ネイティブ・Node・Durable Object の決定論チェック、本番ビルドと公開前の確認（`cf deploy --dry-run`）、ブラウザの E2E を実行します。

手元で同じ lint を走らせるには:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

JDK の乱数実値を取り直す場合は `tools/oracle/JdkVectors.java` の先頭コメントの手順を使います。

## デプロイ

公開先は `https://edgeblocks.saedgewell.workers.dev` です。

最初に D1 データベースを作り、表示された ID にマイグレーションを適用します。コマンドはリポジトリのルートで実行します。

```sh
cf auth login
cf d1 create cf-minecraft
cf d1 migrations apply <ID> --dir apps/web/migrations
```

スキン画像用とワールドのバックアップ用の R2 バケットも、Worker を公開する前に作ります。`0003_skin.sql` は上のマイグレーション適用に含まれます。バケットの作成はデプロイのワークフローでは行いません。

```sh
cf r2 buckets create --name cf-minecraft-skins
cf r2 buckets create --name cf-minecraft-backups
```

Worker 名を変えても、D1 と R2 は設定にあるリソース名で参照するため、既存のデータベースとバケットが使われます。旧 Worker を稼働させたままにすると、旧 URL と新 URL に同じ D1 のワールド一覧が表示されます。ワールドの中身は Worker ごとに別々の Durable Object に保存されます。新しい Worker ではワールドの中身が空から始まり、旧 URL でワールドに加えた変更は新 URL に反映されません。

バックアップは R2 の `worlds/<ワールド名>/<instance>/` に保存されます。`instance` は最初のバックアップで作り、Durable Object の SQLite の `meta` に保存します。新しい Worker の Durable Object には最初は `instance` がないため、API のバックアップ一覧は空です。旧バックアップは R2 に残ります。新しい Worker の API からは取得できないため、必要なバックアップは切り替える前に [旧 Worker の「メンバー」画面または API からダウンロード](docs/storage.md#durable-object-のバックアップ)しておきます。旧 Worker を削除すると、その API からも旧バックアップを参照できなくなります。

新しい Worker の動作を確かめたら、Cloudflare ダッシュボードの「Workers & Pages」で旧 Worker を選び、「Settings」から削除するか、「Settings」→「Domains & Routes」で旧 `workers.dev` URL を無効にします。

Cloudflare アカウントで Workers Analytics Engine を有効にしておきます。[ワールドの計測用データセット](docs/metrics.md)は最初の書き込みで作られます。

Google Cloud で OAuth クライアント（ウェブアプリケーション）を作ります。承認済みリダイレクト URI に `https://<デプロイ先>/api/auth/callback/google` を登録します。

Cloudflare ダッシュボードで Turnstile のウィジェットを作ります。ホスト名にデプロイ先を登録します。

Worker 名を変えると公開先 URL（`https://<Worker 名>.<サブドメイン>.workers.dev`）も変わるため、Google OAuth の承認済みリダイレクト URI と Turnstile のホスト名を新しい公開先に合わせて登録し直します。

次の値を Worker の secret に登録します。値はリポジトリに入れません。

| secret | 意味 |
|---|---|
| `BETTER_AUTH_SECRET` | セッション認証の秘密鍵。`openssl rand -base64 32` で生成します |
| `GOOGLE_CLIENT_ID` | Google OAuth のクライアント ID |
| `GOOGLE_CLIENT_SECRET` | Google OAuth のクライアントシークレット |
| `TURNSTILE_SITE_KEY` | Turnstile のサイトキー。アカウント画面にも渡します |
| `TURNSTILE_SECRET_KEY` | Turnstile のサーバー検証用キー |
| `WORLD_CREATORS` | ワールドを作れるメールアドレス。カンマ区切りで、大小文字と前後の空白は無視します |
| `ACCESS_TOKEN` | tick-probe 用の運用者トークン。`openssl rand -base64 32` で別の値を生成します |

### Worker を初めて公開するとき

Worker 名を変えたときも、この手順で公開します。まず、リポジトリの外に一時ファイルを作ります。

```sh
secrets_file=$(mktemp /tmp/edgeblocks-secrets.XXXXXX)
printf '%s\n' "$secrets_file"
```

表示されたファイルに、上の表の7つの値を `KEY=value` の形式で1行に1つずつ書きます。

```dotenv
BETTER_AUTH_SECRET=<生成した値>
GOOGLE_CLIENT_ID=<クライアント ID>
GOOGLE_CLIENT_SECRET=<クライアントシークレット>
TURNSTILE_SITE_KEY=<サイトキー>
TURNSTILE_SECRET_KEY=<検証用キー>
WORLD_CREATORS=owner@example.com
ACCESS_TOKEN=<運用者トークン>
```

同じシェルで、リポジトリのルートから WASM をビルドし、secret と一緒に Worker を公開します。
`cf deploy --secrets-file` はファイルより同名のプロセス環境変数を優先するため、公開コマンドでは `env -u` で7つの環境変数を外します。

```sh
pnpm build:wasm &&
  env -u BETTER_AUTH_SECRET -u GOOGLE_CLIENT_ID -u GOOGLE_CLIENT_SECRET \
    -u TURNSTILE_SITE_KEY -u TURNSTILE_SECRET_KEY -u WORLD_CREATORS -u ACCESS_TOKEN \
    pnpm --filter web exec cf deploy --mode production --secrets-file "$secrets_file"
```

公開が終わったら、一時ファイルを削除します。

```sh
rm -- "$secrets_file"
```

登録した secret は Worker に残るので、自動公開の設定が済んでいれば、その後の GitHub Actions の Deploy はそのまま通ります。

### 公開済みの Worker の secret を変えるとき

変更する secret に対応するコマンドを実行します。

```sh
cf workers secrets update BETTER_AUTH_SECRET --worker edgeblocks --type secret_text --text '<生成した値>'
cf workers secrets update GOOGLE_CLIENT_ID --worker edgeblocks --type secret_text --text '<クライアント ID>'
cf workers secrets update GOOGLE_CLIENT_SECRET --worker edgeblocks --type secret_text --text '<クライアントシークレット>'
cf workers secrets update TURNSTILE_SITE_KEY --worker edgeblocks --type secret_text --text '<サイトキー>'
cf workers secrets update TURNSTILE_SECRET_KEY --worker edgeblocks --type secret_text --text '<検証用キー>'
cf workers secrets update WORLD_CREATORS --worker edgeblocks --type secret_text --text 'owner@example.com'
cf workers secrets update ACCESS_TOKEN --worker edgeblocks --type secret_text --text '<運用者トークン>'
```

### 公開後の動作確認

```sh
MC_ACCESS_TOKEN='<運用者トークン>' node tools/tick-probe.mjs --edge https://<デプロイ先> --players 8 --seconds 60
# 新しいワールドで周囲の読み込み時間を測る（地形生成の外部化の比較、docs/metrics.md）
MC_ACCESS_TOKEN='<運用者トークン>' node tools/tick-probe.mjs --edge https://<デプロイ先> --mode load --world probe-gen-$(date +%s) --view 6
```

認証に必要な5つの secret が足りないと、認証が要るルートは 503 で閉じます。`WORLD_CREATORS` が空なら誰も作成できません。`ACCESS_TOKEN` が空なら運用者トークンは無効です。運用者トークンは `Authorization: Bearer <値>` だけで有効です。任意のワールドへの接続と metrics の取得に使えます。間違ったトークンにはレート制限がかかります。

タイトル画面(`/`)で Google にログインします。`WORLD_CREATORS` に登録した人は、認証ウィジェットを通してワールドを作れます（1人5個まで）。operator は各ワールドの「メンバー」欄からメールアドレスと役割を指定して招待できます。まだログインしたことがない人も招待できます。メンバーは1ワールド64人までです。オーナーは削除・降格できません。メンバーを削除すると、接続中でも切断されます。502 が出たときは、もう一度削除してください。参加する人は、招待されたメールアドレスの Google アカウントでログインし、一覧のワールド名を開きます。

接続中も WorldDO が60秒ごとに、Better Auth のセッション ID（トークンではありません）を使って D1 のセッションの存在・有効期限と、そのワールドのメンバー資格をまとめて確かめ直します。オーナーもメンバー登録が必要です。資格を失った接続は `ACCESS_REVOKED`（4001）で切断され、自動再接続しません。ログアウト・メンバー削除時の即時 revoke も継続します。ログアウト時はセッション行の削除を D1 で確認し、行が残っている場合や確認に失敗した場合は Cookie を消さずに503を返して、再試行できるようにします。失敗した revoke を記録して後で再実行する案 A ではなく、セッション期限切れやメンバー資格の喪失も検出できる案 B（接続中の再検証）を選びました。D1 が正常なら次の検証で切断します。問い合わせは tick を止めずに非同期で実行し、重複させません。D1 障害時は接続を維持してログに残し、次の60秒間隔で再試行します。認証なしの開発接続と運用者トークンによる接続は対象外です。

ローカルの `pnpm dev` は開発モードで起動します。ログインは省略でき、初回はタイトル画面で仮パックをインストールします。公開済みの Worker を手元から再公開するときは、先にマイグレーションを適用してから `pnpm run deploy` を実行します。

### マルチプレイのゲームモード

ワールドの作成時にクリエイティブまたはサバイバルを選べます。既定はクリエイティブです。現在のモードはワールド一覧と詳細に表示されます。ワールドの operator は「メンバー」画面でモードを変更できます。モードが変わると、接続中のプレイヤーは `SERVICE_RESTART`（1012）で一度切断され、自動再接続後に新しいモードが適用されます。ログイン済みプレイヤーの体力・空腹・持ち物は、稼働中の WorldDO が再接続時に引き継ぎます。

- `POST /api/worlds` は任意の `gameMode`（`creative` または `survival`）を受け付けます。省略時は `creative` です。
- `GET /api/worlds` と `GET /api/worlds/:name` はワールドの `gameMode` を返します。
- `PATCH /api/worlds/:name` は `{ "gameMode": "survival" }` のように変更を指定します。そのワールドの operator のみ実行でき、作成・削除と同じユーザー単位のレート制限がかかります。成功時は新しい `gameMode` を返します。不正な値は 400、権限不足は 403、存在しないワールドは 404 です。
- 変更は先に D1 に保存し、同じ更新で `game_mode_revision` を 1 増やします。モードが同じ値でもリビジョンは増えます。WorldDO への即時反映が失敗すると 502 を返します。次にメンバーが接続するとき、Worker は D1 のモードとリビジョンを `X-MC-Game-Mode` と `X-MC-Game-Mode-Revision` で渡します。クライアントが付けた同名のヘッダーは捨てます。
- WorldDO は `meta.gamemode_revision` を持ち、記録が無いときは 0 です。届いたリビジョンが保存値より大きいときだけ、モードとリビジョンを保存して反映します。モードが変わったときだけ、すでに接続しているプレイヤーを `SERVICE_RESTART` で切断します。参加処理では、今つながろうとしている接続はまだ接続一覧に入っていないので切断されません。同じリビジョン、より古いリビジョン、数値でないリビジョンの参加はモードを変えません。その接続は WorldDO に残っているモードで始まります。変更より前に D1 を読んだ参加が後から届いても、モードは巻き戻りません。
- `DEBUG=1` の開発環境では `POST /api/debug/gamemode?world=<name>&mode=<creative|survival>` で WorldDO のモードを変更できます。D1 は読み書きしません。リビジョンを省略した RPC は、WorldDO の現在のリビジョンに 1 を足して反映します。開発用の接続と運用者トークンによる接続は WorldDO に保存されたモードを使います。

Worker の公開前に D1 マイグレーション `apps/web/migrations/0002_world_game_mode.sql` を適用してください。`world.game_mode` は既存のワールドも `creative` です。`world.game_mode_revision` は既存のワールドが 0 です。新しく作るワールドは 1 から始まり、Durable Object 側の初期値 0 より新しいので、作成時に選んだモードが最初の参加で反映されます。

### 自動公開

公開は、CI（`.github/workflows/ci.yml`）とは別のワークフロー（`.github/workflows/deploy.yml`）が行います。CI は変更を検査するだけで、本番には触れません。

`main` へのプッシュで CI がすべて通ると、`deploy.yml` が起動し、CI が作ったビルド出力をそのまま Cloudflare に公開します。公開の前に作り直しません。D1 のマイグレーションを先に適用してから Worker を公開します。追加のみのスキーマなので、古い Worker が動いている間も安全です。自動で公開するのは、そのときの `main` の先頭のコミットのビルドです。先頭のコミットの CI がまだ通っていなければ、何も公開しません。その CI が通ったときに、あらためて起動します。プルリクエストでは、CI が `cf deploy --dry-run` で確認するところまでです。

自動公開は、次の設定が済むまで動きません。

1. Cloudflare で API トークンを作ります。権限は Worker の公開と D1 の編集に必要なものにし、対象のアカウントを1つに絞ります（[作り方](https://developers.cloudflare.com/fundamentals/api/get-started/create-token/)）。
2. GitHub の Settings → Environments で `production` を作り、その secret に `CLOUDFLARE_API_TOKEN` と `CLOUDFLARE_ACCOUNT_ID` を置きます。公開できるブランチは `main` だけにします。値はリポジトリにも issue にも書きません。
3. 上の手順で D1 と OAuth、Turnstile を用意し、secret と一緒に Worker を初回公開します。
4. Settings → Secrets and variables → Actions → Variables で、`D1_DATABASE_ID` に D1 の ID を設定し、`DEPLOY_ENABLED` を `true` にします。

自動公開を止めるときは、`DEPLOY_ENABLED` を消すか `true` 以外にします。

### 手動での公開と出し直し

Actions の「Deploy」から「Run workflow」を選び、`run_id` に公開したい CI の実行の番号（その実行の URL の末尾の数字）を入れます。`main` へのプッシュで成功した CI の実行だけを受け付けます。前の版に戻すときも、この方法で前の実行を指定します。ビルド出力は30日間残ります。

認証導入前の版に戻すときはマイグレーションを飛ばし、既存のスキーマは消しません。

認証導入前の版は Google ログインとワールドの招待を確かめません。共有の `ACCESS_TOKEN` だけで入場を判定します。その値を知っている人は、招待されていないワールドにも入れます。戻す前に `ACCESS_TOKEN` を誰に渡すかを決めてください。

- `dry_run` にチェックを入れると、ビルド出力を取り出して `cf deploy --dry-run` で確認するだけで、公開もマイグレーションの適用もしません。設定の確認に使えます。
- 手動での公開は、`DEPLOY_ENABLED` に関係なく動きます。
- 前の版に戻すときは、先に `DEPLOY_ENABLED` を止めてください。有効なままだと、次に `main` の CI が通ったときに、最新のコミットで上書きされます。

公開済みの Worker は、手元から `pnpm run deploy` でも再公開できます。

## 設計上のルール

- コアはソケット、時計、ファイル、スレッドに触れません。ホストがパケットを渡し、`tick()` を呼び、出力を取り出します。
- コア内では `HashMap` と `f64::sin` などの libm 関数を使いません。前者は反復順が、後者はホストごとの実装が異なり、決定論が壊れます。
- 保存データと受信データは信用せず、読み込み時にすべて検証します。

## サードパーティのコード

`crates/jmath` の `StrictMath` 相当の関数は、Sun Microsystems の fdlibm 5.3 から移植しています。Rust への書き写しは rust-lang/libm（MIT ライセンス）を土台にしています。許諾表示は `crates/jmath/src/strict_math.rs` と `crates/jmath/src/strict_math/` 内の該当ファイルにあります。詳しくは [docs/jmath.md](docs/jmath.md) を参照してください。

そのほかの依存ライブラリは、それぞれのライセンスに従います。依存ライブラリの一覧は、Rust は `Cargo.lock`、JavaScript は `pnpm-lock.yaml` にあります。

新しいワールドはオリジナル地形の Terrain (id 2) を使います。
ローカルの新規ワールドは `?gen=flat|hills|terrain` で選択できます。
ジェネレーターはワールドと `.mcworld` に保存され、既存ワールドでは URL の選択より保存値を優先します。
ジェネレーター情報のない既存ワールド・旧アーカイブは DebugHills (id 1) を維持します。
F3 に実際のジェネレーター名を表示します。詳細は [地形生成](docs/worldgen.md) を参照してください。
