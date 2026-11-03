// Бюджет скорости WASM-движка: кадры визуализатора при `browser_speedup`.
// node wasm-budget.mjs <pkg-dir> [config-dir]   (или --self-test)
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";

/** Значение по умолчанию ползунка качества в визуализаторе. */
const DEFAULT_QUALITY = 0.62;
/** Сколько минут матча прогонять: достаточно для репрезентативности, скрипт короче 30 с. */
const MATCH_MINUTES = 5;

/** Перцентиль по ближайшему рангу; `sorted` — по возрастанию, `p` в [0, 100]. */
export function percentile(sorted, p) {
  if (sorted.length === 0) return NaN;
  const rank = Math.ceil((p / 100) * sorted.length);
  const i = Math.min(sorted.length - 1, Math.max(0, rank - 1));
  return sorted[i];
}

const sortedNums = (values) => [...values].sort((a, b) => a - b);
const mean = (values) => values.reduce((s, v) => s + v, 0) / values.length;

function selfTest() {
  const data = sortedNums(Array.from({ length: 100 }, (_, i) => i + 1));
  const checks = [
    ["p0", percentile(data, 0), 1],
    ["p50", percentile(data, 50), 50],
    ["p99", percentile(data, 99), 99],
    ["p100", percentile(data, 100), 100],
    ["mean", mean([1, 2, 3]), 2],
  ];
  let ok = true;
  for (const [name, got, want] of checks) {
    console.log(`${name}: ${got}, ожидалось ${want}`);
    if (got !== want) ok = false;
  }
  if (!ok) {
    console.error("self-test провален");
    process.exit(1);
  }
  console.log("self-test в порядке");
}

function main() {
  const args = process.argv.slice(2);
  if (args.includes("--self-test")) return selfTest();

  const [pkg, configDir = "config"] = args;
  if (!pkg) {
    console.error("использование: node scripts/wasm-budget.mjs <pkg-dir> [config-dir]");
    process.exit(1);
  }
  const perf = JSON.parse(fs.readFileSync(path.join(configDir, "perf.json"), "utf8"));
  const physics = JSON.parse(fs.readFileSync(path.join(configDir, "physics.json"), "utf8"));
  const speedup = perf.browser_speedup;
  const tickHz = physics.time.tick_hz;
  const ticksPerFrame = Math.ceil((speedup * tickHz) / 60);
  const frames = Math.ceil((MATCH_MINUTES * 60 * 60) / speedup);

  const require = createRequire(import.meta.url);
  const wasm = require(path.resolve(pkg, "fsim_wasm.js"));
  const engine = wasm.Engine.live(1n, DEFAULT_QUALITY, "", "", "", "");

  const times = [];
  for (let i = 1; i <= frames; i++) {
    const start = process.hrtime.bigint();
    engine.run_to(i * ticksPerFrame);
    times.push(Number(process.hrtime.bigint() - start) / 1e6);
  }

  const sorted = sortedNums(times);
  const p50 = percentile(sorted, 50);
  const p99 = percentile(sorted, 99);
  const max = sorted[sorted.length - 1];
  const avg = mean(times);
  const frameBudget = 1000 / 60;
  console.log(
    `кадры ${frames}, тиков на кадр ${ticksPerFrame}, скорость ${speedup}x, ` +
      `тиков ${engine.tick()}`,
  );
  console.log(
    `время кадра, мс: p50 ${p50.toFixed(3)}, p99 ${p99.toFixed(3)}, ` +
      `max ${max.toFixed(3)}, среднее ${avg.toFixed(3)}`,
  );
  console.log(
    `бюджет: p99 < ${frameBudget.toFixed(2)} мс, среднее < ${(frameBudget / 2).toFixed(2)} мс`,
  );
  if (p99 >= frameBudget || avg >= frameBudget / 2) {
    console.error("бюджет кадра в браузере превышен");
    process.exit(1);
  }
  console.log("бюджет кадра в порядке");
}

main();
