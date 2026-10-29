// Отладочные слои визуализатора: кандидаты решения, рывки без мяча и командное намерение.
import type { Camera } from "./camera";
import type { Snapshot } from "./frames";
import type { MatchInfo } from "./generated/MatchInfo";
import {
  ATTACK_NAMES,
  DEFENCE_NAMES,
  RUN_KIND_COLORS,
  RUN_KIND_NAMES,
} from "./debugLabels";

/** Сколько секунд матча кандидаты остаются видимыми после решения. */
export const DEBUG_DECISION_FADE_S = 1.0;

const CHOSEN = "#ffd23f";
const OTHER = "rgba(255,255,255,0.85)";
const LABEL = "rgba(16,20,24,0.75)";

function arrow(
  ctx: CanvasRenderingContext2D,
  from: [number, number],
  to: [number, number],
  color: string,
  width: number,
  alpha: number,
  dashed: boolean,
): void {
  const angle = Math.atan2(to[1] - from[1], to[0] - from[0]);
  ctx.strokeStyle = color;
  ctx.fillStyle = color;
  ctx.lineWidth = width;
  ctx.globalAlpha = alpha;
  ctx.setLineDash(dashed ? [7, 5] : []);
  ctx.beginPath();
  ctx.moveTo(from[0], from[1]);
  ctx.lineTo(to[0], to[1]);
  ctx.stroke();
  ctx.setLineDash([]);
  const head = Math.max(5, width * 2.6);
  ctx.beginPath();
  ctx.moveTo(to[0], to[1]);
  ctx.lineTo(to[0] - Math.cos(angle - 0.45) * head, to[1] - Math.sin(angle - 0.45) * head);
  ctx.lineTo(to[0] - Math.cos(angle + 0.45) * head, to[1] - Math.sin(angle + 0.45) * head);
  ctx.closePath();
  ctx.fill();
  ctx.globalAlpha = 1;
}

/** Топ-4 кандидата решения: стрелки от мяча, полезность у наконечника, выбор подсвечен. */
export function drawCandidates(
  ctx: CanvasRenderingContext2D,
  snap: Snapshot,
  cam: Camera,
  info: MatchInfo,
  nowTick: number,
  w: number,
  h: number,
): void {
  const d = snap.debug;
  const age = (nowTick - d.decTick) / info.tick_hz;
  if (d.decTick < 0 || age < 0 || age > DEBUG_DECISION_FADE_S) return;
  const alpha = 1 - age / DEBUG_DECISION_FADE_S;
  const from = cam.toScreen(snap.ball.x, snap.ball.y, w, h);
  ctx.textAlign = "left";
  ctx.textBaseline = "bottom";
  ctx.font = `600 ${Math.max(9, cam.scale * 0.55)}px system-ui, sans-serif`;
  d.candidates.forEach((c, rank) => {
    if (c.kind < 0) return;
    const to = cam.toScreen(c.x, c.y, w, h);
    const chosen = rank === d.decChosen;
    const color = chosen ? CHOSEN : OTHER;
    arrow(ctx, from, to, color, Math.max(1.2, (4 - rank) * 0.7), alpha, false);
    ctx.globalAlpha = alpha;
    ctx.fillStyle = color;
    ctx.fillText(c.u.toFixed(3), to[0] + 4, to[1] - 3);
    ctx.globalAlpha = 1;
  });
}

/** Активные рывки: штриховая стрелка от бегунка к цели, цвет по виду, легенда внизу. */
export function drawRuns(
  ctx: CanvasRenderingContext2D,
  snap: Snapshot,
  cam: Camera,
  info: MatchInfo,
  w: number,
  h: number,
): void {
  for (let team = 0; team < 2; team++) {
    for (const run of snap.debug.runs[team]!) {
      if (run.slot === 255 || run.kind < 0) continue;
      const runner = snap.players[run.slot];
      if (!runner) continue;
      const from = cam.toScreen(runner.x, runner.y, w, h);
      const to = cam.toScreen(run.x, run.y, w, h);
      const color = RUN_KIND_COLORS[run.kind] ?? OTHER;
      arrow(ctx, from, to, color, Math.max(1.2, 0.18 * cam.scale), 0.9, true);
    }
  }
  const [x, y] = cam.toScreen(-info.pitch.length_m / 2 + 2, info.pitch.width_m / 2 - 2, w, h);
  ctx.textAlign = "left";
  ctx.textBaseline = "bottom";
  ctx.font = `600 ${Math.max(9, cam.scale * 0.5)}px system-ui, sans-serif`;
  let dx = x;
  RUN_KIND_NAMES.forEach((name, i) => {
    ctx.fillStyle = RUN_KIND_COLORS[i]!;
    ctx.fillText(name, dx, y);
    dx += ctx.measureText(name).width + Math.max(8, cam.scale * 0.6);
  });
}

/** Намерение каждой команды текстом у её боковой бровки. */
export function drawIntent(
  ctx: CanvasRenderingContext2D,
  snap: Snapshot,
  cam: Camera,
  info: MatchInfo,
  w: number,
  h: number,
): void {
  const half = info.pitch.length_m / 2;
  const edge = -info.pitch.width_m / 2 + 2;
  ctx.textBaseline = "top";
  ctx.font = `600 ${Math.max(10, cam.scale * 0.55)}px system-ui, sans-serif`;
  for (let team = 0; team < 2; team++) {
    const it = snap.debug.intents[team]!;
    if (it.attack < 0 || it.defence < 0) continue;
    const attack = ATTACK_NAMES[it.attack] ?? "—";
    const defence = DEFENCE_NAMES[it.defence] ?? "—";
    const [x, y] = cam.toScreen(team === 0 ? -half + 1 : half - 1, edge, w, h);
    ctx.textAlign = team === 0 ? "left" : "right";
    ctx.fillStyle = LABEL;
    ctx.fillText(`${"AB"[team]}: атака — ${attack} / оборона — ${defence}`, x + (team === 0 ? 1 : -1), y + 1);
    ctx.fillStyle = "#ffffff";
    ctx.fillText(`${"AB"[team]}: атака — ${attack} / оборона — ${defence}`, x, y);
  }
}
