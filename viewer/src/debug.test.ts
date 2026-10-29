import { describe, expect, it } from "vitest";
import { emptySnapshot, FrameStore } from "./frames";
import type { FrameLayout } from "./generated/FrameLayout";

// Раскладка как у движка (55 чисел отладки), но без игроков: тест только про отладку.
const DEBUG_FIELDS = 4 + 3 + 4 * 6 + 2 * 3 * 4;
const layout: FrameLayout = {
  stride: 17 + DEBUG_FIELDS,
  players: 0,
  player_fields: 12,
  team_fields: 4,
  ball_fields: 8,
  players_offset: 1,
  teams_offset: 1,
  ball_offset: 9,
  debug_offset: 17,
  debug_fields: DEBUG_FIELDS,
};

function debugBlock(): number[] {
  const d = new Array<number>(DEBUG_FIELDS).fill(-1);
  // Намерения: A атака 2 / оборона 1, B атака 4 / оборона 0.
  d.splice(0, 4, 2, 1, 4, 0);
  // Решение на тике 40, команда B, выбран кандидат 2.
  d.splice(4, 3, 40, 1, 2);
  // Кандидаты: два настоящих, два пустых.
  d.splice(7, 6, 0, 11, 1.5, -2.5, 0.5, 0.75);
  d.splice(13, 6, 7, 255, -4, 3, 0.25, 0.125);
  d[20] = 255;
  d[26] = 255;
  // Рывки B: рывок 0 настоящий, остальные пустые.
  d.splice(31, 4, 12, 0, 6.5, 7.5);
  d.splice(35, 4, 13, 2, -6, -7);
  d[39] = 255;
  d[43] = 255;
  d[47] = 255;
  d[51] = 255;
  return d;
}

function frame(tick: number): Float32Array {
  const f = new Float32Array(layout.stride);
  f[0] = tick;
  f.set([0, 0, 0, 0, 0, 0, 0, 0], layout.teams_offset);
  f.set([0, 0, 0, 0, 0, 0, 0, 255], layout.ball_offset);
  f.set(debugBlock(), layout.debug_offset!);
  return f;
}

function store(): FrameStore {
  const s = new FrameStore(layout, 20);
  s.push(frame(0));
  s.push(frame(10));
  return s;
}

describe("отладочный блок кадра", () => {
  it("читает намерения, решение и кандидатов из последнего кадра", () => {
    const out = emptySnapshot(0);
    expect(store().sample(5, out)).toBe(true);
    expect(out.debug.intents[0]).toEqual({ attack: 2, defence: 1 });
    expect(out.debug.intents[1]).toEqual({ attack: 4, defence: 0 });
    expect(out.debug.decTick).toBe(40);
    expect(out.debug.decTeam).toBe(1);
    expect(out.debug.decChosen).toBe(2);
    expect(out.debug.candidates[0]).toEqual({ kind: 0, slot: 11, x: 1.5, y: -2.5, u: 0.5, p: 0.75 });
    expect(out.debug.candidates[1]).toEqual({ kind: 7, slot: 255, x: -4, y: 3, u: 0.25, p: 0.125 });
  });

  it("сохраняет заглушки и рывки", () => {
    const out = emptySnapshot(0);
    store().sample(10, out);
    expect(out.debug.candidates[2]!.kind).toBe(-1);
    expect(out.debug.candidates[3]!.slot).toBe(255);
    expect(out.debug.runs[0]![0]).toEqual({ slot: 12, kind: 0, x: 6.5, y: 7.5 });
    expect(out.debug.runs[0]![1]).toEqual({ slot: 13, kind: 2, x: -6, y: -7 });
    expect(out.debug.runs[0]![2]!.slot).toBe(255);
    expect(out.debug.runs[1]!.every((r) => r.slot === 255)).toBe(true);
  });

  it("пустой снимок без решения", () => {
    const out = emptySnapshot(0);
    expect(out.debug.decTick).toBe(-1);
    expect(out.debug.intents[0]).toEqual({ attack: -1, defence: -1 });
    expect(out.debug.candidates.every((c) => c.kind === -1)).toBe(true);
  });

  it("раскладка без отладочного блока не падает и не меняет снимок", () => {
    const bare: FrameLayout = { ...layout };
    delete bare.debug_offset;
    const s = new FrameStore(bare, 20);
    s.push(frame(0));
    const out = emptySnapshot(0);
    expect(s.sample(0, out)).toBe(true);
    expect(out.debug.decTick).toBe(-1);
  });
});
