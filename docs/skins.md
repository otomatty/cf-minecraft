# スキン

アカウントごとに見た目を 1 つ持つ。どのワールドでも同じ。行が無いユーザーはスティーブ（腕は太い classic）です。選べるのはパックのスティーブ、アレックス（腕は細い slim）、または自分の PNG です。自分の PNG のときは腕の型も classic か slim から選びます。取り込みは PNG のバイト列だけで、外部のスキンサービスには問い合わせません。

変更は、次にワールドへ入ったときから他のプレイヤーに見えます。接続中のワールドへは押し出しません。シングルプレイの統合サーバーは、これまでどおりスティーブを渡します。自分の姿は見えないためです。

## 保存

D1 の `skin`（`apps/web/migrations/0003_skin.sql`）はユーザー ID、種類（`steve` / `alex` / `custom`）、腕の型（`classic` / `slim`）、画像のハッシュ、更新時刻を持ちます。スティーブは classic、アレックスは slim に固定し、ハッシュは custom のときだけです。ハッシュは PNG のバイト列の SHA-256 を小文字の 16 進 64 文字にしたものです。ユーザーを消すと行も消えます。

画像は R2 バインディング `SKINS`（バケット `cf-minecraft-skins`）に、キー `skins/<sha256>.png` で置きます。同じバイト列は 1 つのオブジェクトを共有します。

設定を変えたあと、前のハッシュをまだ指している行が 0 件なら、そのオブジェクトを消します。同じ画像を使っている他のユーザーがいる間は残します。同時に同じバイト列を上げている最中に、一方の削除がもう一方の D1 更新より先に走ると、オブジェクトが欠けることがあります。そのときは同じ PNG をもう一度 PUT すれば戻ります。R2 が結び付いていないときは削除を試みません。削除の失敗は記録するだけで、設定の変更自体は成功にします。

開発モード（`DEBUG=1`）でログインせずに PUT した設定は、ユーザー ID `dev` の行に保存します。この行は、ログインなしの WebSocket（`dev:` で始まる接続）や運用接続（`ops:`）には使いません。それらの接続は常にスティーブです。

## API

いずれも既存の `/api` と同じ認証、Origin の確認、レート制限に従います。変更系はユーザーごとの `USER_LIMIT` です。`DEBUG=1` のときはログインなしでも使えます。本番で未ログインは 401、メール未確認は 403 です。`PUT` も他の変更と同じく、Origin がページ自身と一致しないと 403 です。

| メソッド | パス | 内容 |
| --- | --- | --- |
| `GET` | `/api/skin` | `{ kind, model, hash }`。hash は custom 以外 `null` |
| `PUT` | `/api/skin` | JSON `{ kind: "steve" \| "alex" }`。腕の型は種類から決まる |
| `PUT` | `/api/skin?model=classic\|slim` | `Content-Type: image/png` のバイト列を custom として保存 |
| `DELETE` | `/api/skin` | 行を消し、スティーブに戻す |
| `GET` | `/api/skins/<sha256>.png` | 画像。ログイン済みなら誰の画像でも読める |

PNG は Worker で展開しません。満たさない場合は 400 と日本語のメッセージです。

- 全体で 16 KiB 以下
- 先頭の署名が `89 50 4E 47 0D 0A 1A 0A`
- 最初のチャンクが長さ 13 の IHDR
- 幅 64、高さ 64 または 32
- ビット深度 8
- 色の種類が RGBA（6）、RGB（2）、パレット（3）のいずれか

R2 が結び付いていない環境では、custom の PUT と画像の GET は検証のあと 503（`unavailable`）です。スティーブとアレックスの選択は使えます。保存に失敗したときは 500（`skin upload failed`）で、D1 は変えません。画像の GET はハッシュが小文字 64 桁の 16 進でなければ 400 です。無いオブジェクトは 404 です。応答は `Content-Type: image/png`、`Cache-Control: private, max-age=31536000, immutable`、`X-Content-Type-Options: nosniff` です。

## ワールドへの伝え方

ルーターは WebSocket を Durable Object に渡すとき、クライアントが付けた `X-MC-Skin`、`X-MC-Skin-Model`、`X-MC-Skin-Hash` を消してから、そのアカウントの値を付け直します。ハッシュは custom のときだけです。Durable Object はそのヘッダーをコアの接続（`connect_at`）に渡します。不正な組み合わせはスティーブになります。開発用と運用の接続もスティーブです。

コアは接続ごとにスキンを持ち、`PlayerSpawn` に載せます。状態ハッシュには入れません。ワールドの保存にも入れません。接続のたびにルーターから届きます。

## プロトコル 35

`S2C::PlayerSpawn` は姿勢のあとに、種類（u8: 0 = steve、1 = alex、2 = custom）、腕の型（u8: 0 = classic、1 = slim）を書き、custom のときだけハッシュ 32 バイトを書きます。スティーブで slim、アレックスで classic、範囲外の値、custom なのにハッシュが足りないものはデコードで拒否します。`PlayerMove` にはスキンを載せません。

## R2 の手作業

Worker を公開する前に、リポジトリのルートでバケットを作ります。D1 の `0003_skin.sql` は、既存のマイグレーション適用に含まれます。

```sh
cf r2 buckets create --name cf-minecraft-skins
cf d1 migrations apply <ID> --dir apps/web/migrations
```
