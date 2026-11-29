# ワールドの計測

WorldDO は Workers Analytics Engine の `cf_minecraft_world` データセットに計測値を書き込みます。プレイヤーが接続して tick が動いている間だけ、ワールドごとに 60 秒に 1 点を書き込みます。
最初の 1 点は、tick ループを始めてから 60 秒後に書き込みます。

| 列 | 計測値 |
| --- | --- |
| `index1` | ワールド名（サンプリングのキー） |
| `blob1` | ワールド名 |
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

外部地形生成が無効な場合は `double11` と `double12` に 0 を書き込みます。本番の Workers では同期処理中に時計が進まないため、1 tick あたりの処理時間（MSPT）は計測できません。そのため MSPT は書き込みません（issue #25）。

## SQL API で問い合わせる

直近 1 時間のワールドごとの平均 TPS と、記録された接続数の最大値を取得します。平均 TPS は `_sample_interval` で重み付けします。[Cloudflare の SQL API リファレンス](https://developers.cloudflare.com/analytics/analytics-engine/sql-api/)

```sh
curl "https://api.cloudflare.com/client/v4/accounts/${CLOUDFLARE_ACCOUNT_ID}/analytics_engine/sql" \
  --header "Authorization: Bearer ${CLOUDFLARE_API_TOKEN}" \
  --data-binary "
    SELECT
      blob1 AS world,
      SUM(_sample_interval * double2) / SUM(_sample_interval) AS avg_tps,
      MAX(double1) AS max_players
    FROM cf_minecraft_world
    WHERE timestamp > NOW() - INTERVAL '1' HOUR
    GROUP BY blob1"
```
