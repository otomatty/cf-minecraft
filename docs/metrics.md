# ワールドの計測

WorldDO は Workers Analytics Engine の `cf_minecraft_world` データセットに計測値を書き込みます。点は 2 種類あり、`blob3` で区別します。

- 定期の点（`periodic`）: プレイヤーが接続して tick が動いている間だけ、ワールドごとに 60 秒に 1 点。最初の 1 点は、tick ループを始めてから 60 秒後
- 生成バーストの点（`burst`）: チャンクの読み込みが 1 回落ち着くたびに 1 点（下記）

どちらの点も `blob1` から `blob4` は共通です。この形式より前の点は `blob1` と `double1` から `double12` だけを持ち、`blob2` 以降は空です。

| 列 | 計測値 |
| --- | --- |
| `index1` | ワールド名（サンプリングのキー） |
| `blob1` | ワールド名 |
| `blob2` | 地形生成のモード。`external`（ChunkGen へ外部生成）、`sync`（`GEN_OFFLOAD=0` で同期生成）、`failed`（外部生成を要求したが、入口が無いか失敗して同期生成に戻った） |
| `blob3` | 点の種類。`periodic` または `burst` |
| `blob4` | デプロイの版 ID（Version Metadata の `VERSION.id`）。取得できない場合は空文字 |

## 定期の点

| 列 | 計測値 |
| --- | --- |
| `double1` | 接続数（`players`） |
| `double2` | 計測窓の実測 TPS（`tps`） |
| `double3` | tick ループを開始してから実行した tick 数（`ticksRun`） |
| `double4` | tick ループを開始してからスキップした tick 数（`ticksSkipped`） |
| `double5` | タイマーの呼び出し間隔の p50（`timerGap.p50Ms`、ミリ秒） |
| `double6` | タイマーの呼び出し間隔の p99（`timerGap.p99Ms`、ミリ秒） |
| `double7` | タイマーの呼び出し間隔の最大値（`timerGap.maxMs`、ミリ秒） |
| `double8` | 読み込み済みチャンク数（`loadedChunks`） |
| `double9` | 保存済みチャンク数（`storedChunks`） |
| `double10` | WASM メモリのバイト数（`wasmMemoryBytes`） |
| `double11` | 外部地形生成の実行中の数（`generation.inFlight`） |
| `double12` | 外部地形生成の待ちの数（`generation.queued`） |
| `double13` | 外部地形生成を依頼した数（`generation.requested`、累計） |
| `double14` | 外部地形生成の結果を受理した数（`generation.delivered`、累計） |
| `double15` | 同期生成に戻した数（`generation.fallback`、累計） |
| `double16` | 外部地形生成の往復時間の平均（`generation.latencyMean`、直近 100 件、ミリ秒） |
| `double17` | 外部地形生成の往復時間の最大値（`generation.latencyMax`、直近 100 件、ミリ秒） |
| `double18` | ChunkGen が WorldDO と同じ isolate で生成した数（`generationIsolates.same`、累計） |
| `double19` | ChunkGen が別の isolate で生成した数（`generationIsolates.other`、累計） |
| `double20` | 時計の状態（`clock.state`）。`advancing` = 1、`frozen` = 0、`unknown` = -1 |

外部地形生成が無効な場合は `double11` から `double19` に 0 を書き込みます。累計はワールドのコアを作り直すと 0 に戻ります。
`double18` と `double19` は、WorldDO と ChunkGen が同じモジュールを共有することを利用し、isolate ごとの乱数 ID を ChunkGen の戻り値と比べて数えます（issue #76）。同じ isolate なら同じスレッドで動いており、生成は並列になりません。本番の Workers では同期処理中に時計が進まないため、1 tick あたりの処理時間（MSPT）は計測できません。そのため MSPT は書き込みません（issue #25）。時計が `frozen`（`double20` が 0）のとき、`double4` から `double7`（`ticksSkipped` と `timerGap`）は遅れを表しません。

## 生成バーストの点

読み込み済みチャンク数が増え始めてから、1 秒間増えなくなるまでを 1 回のバーストとし、終わったときに 1 点を書き込みます。60 秒を超えたバーストはそこで区切ります。
外部生成でも同期生成でも同じ物差しで測るため、生成の待ち行列ではなく読み込み済みチャンク数を見ます。保存済みチャンクの読み戻しも数に入るので、比較は新しいワールドで行います。

| 列 | 計測値 |
| --- | --- |
| `double1` | 接続数 |
| `double2` | バーストの長さ（最初に増えた直前のタイマー呼び出しから、最後に増えたときまで、ミリ秒） |
| `double3` | バースト中に増えたチャンク数 |
| `double4` | バースト中のタイマー呼び出し間隔の p50（ミリ秒） |
| `double5` | バースト中のタイマー呼び出し間隔の p99（ミリ秒） |
| `double6` | バースト中のタイマー呼び出し間隔の最大値（ミリ秒） |
| `double7` | バースト中にスキップした tick 数 |
| `double8` | ChunkGen が WorldDO と同じ isolate で生成した数（定期の点の `double18` と同じ累計） |
| `double9` | ChunkGen が別の isolate で生成した数（定期の点の `double19` と同じ累計） |
| `double10` | バースト終了時の外部地形生成の往復時間の平均（直近 100 件、ミリ秒） |

タイマー間隔とスキップ数には、最後に増えた直後のタイマー呼び出しまでを含めます。同期生成ではその tick の処理の遅れが次の呼び出しの間隔に出るためです。60 秒で区切る場合も、その直後の呼び出しまで含めてから書き込みます。tick ループが止まるときに読み込み中だったバーストは、その時点で書き込みます。
`double8` から `double10` は、`tick-probe --mode load` のように定期の点（60 秒後）より前に切断する計測でも isolate の件数を残すためのものです。

## SQL API で問い合わせる

直近 1 時間のワールドごとの平均 TPS と、記録された接続数の最大値を取得します。生成バーストの点は `double2` の意味が違うため、`blob3` で定期の点（この形式より前の点は空文字）だけに絞ります。平均 TPS は `_sample_interval` で重み付けします。[Cloudflare の SQL API リファレンス](https://developers.cloudflare.com/analytics/analytics-engine/sql-api/)

```sh
curl "https://api.cloudflare.com/client/v4/accounts/${CLOUDFLARE_ACCOUNT_ID}/analytics_engine/sql" \
  --header "Authorization: Bearer ${CLOUDFLARE_API_TOKEN}" \
  --data-binary "
    SELECT
      blob1 AS world,
      SUM(_sample_interval * double2) / SUM(_sample_interval) AS avg_tps,
      MAX(double1) AS max_players
    FROM cf_minecraft_world
    WHERE blob3 IN ('periodic', '')
      AND timestamp > NOW() - INTERVAL '1' HOUR
    GROUP BY blob1"
```

外部生成の有無で読み込み中の指標を比べます（issue #76）。実験用のワールドは名前を `probe-gen-` で始めます。

```sql
SELECT
  blob4 AS version,
  blob2 AS mode,
  SUM(_sample_interval) AS bursts,
  SUM(_sample_interval * double5) / SUM(_sample_interval) AS avg_gap_p99_ms,
  MAX(double6) AS worst_gap_ms,
  SUM(_sample_interval * double7) AS skipped_ticks,
  SUM(_sample_interval * double3) / SUM(_sample_interval * double2) * 1000 AS chunks_per_sec
FROM cf_minecraft_world
WHERE blob3 = 'burst'
  AND blob1 LIKE 'probe-gen-%'
  AND timestamp > NOW() - INTERVAL '1' DAY
GROUP BY version, mode
ORDER BY version
```

ChunkGen が WorldDO と同じ isolate で動いた数を、ワールドごとに取得します。生成バーストの点を使うので、読み込み後すぐに切断する `tick-probe --mode load` の計測でも残ります。件数は累計なので最大値を、往復時間はバーストごとの値の平均を使います。

```sql
SELECT
  blob1 AS world,
  MAX(double8) AS same_isolate,
  MAX(double9) AS other_isolate,
  SUM(_sample_interval * double10) / SUM(_sample_interval) AS avg_rpc_latency_ms
FROM cf_minecraft_world
WHERE blob3 = 'burst' AND blob2 = 'external'
  AND blob1 LIKE 'probe-gen-%'
  AND timestamp > NOW() - INTERVAL '1' DAY
GROUP BY blob1
```
