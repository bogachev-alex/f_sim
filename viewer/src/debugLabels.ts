// Подписи отладочных enum'ов. Порядок совпадает с порядком объявления в fsim-core
// (`info::DEBUG_FIELDS` документирует раскладку).

/** `intent::Attack`: ProgressLeft, ProgressCentre, ProgressRight, SwitchPlay, Recycle,
 *  FastBreak, Overload. */
export const ATTACK_NAMES = [
  "прогрессия слева",
  "прогрессия в центре",
  "прогрессия справа",
  "смена фланга",
  "раскат",
  "быстрый прорыв",
  "перегруз",
] as const;

/** `intent::Defence`: Press, HoldBlock, ShiftToFlank, TouchlineTrap, Retreat. */
export const DEFENCE_NAMES = [
  "прессинг",
  "держать блок",
  "смещение на фланг",
  "ловушка на бровке",
  "отход",
] as const;

/** `decision::Kind`: PassFeet, PassSpace, Through, Long, Dribble, Shield, Clearance, Shot. */
export const CANDIDATE_KIND_NAMES = [
  "в ноги",
  "в зону",
  "в разрез",
  "длинный",
  "ведение",
  "укрывание",
  "вынос",
  "удар",
] as const;

/** `runs::RunKind`: Behind, Overlap, Check. */
export const RUN_KIND_NAMES = ["за спину", "наложение", "открывание"] as const;

/** Цвета рывков по `RUN_KIND_NAMES`. */
export const RUN_KIND_COLORS = ["#ff6b8b", "#7be0ff", "#ffd23f"] as const;
