// Copyright (c) 2026 Harllan He. Licensed under MIT.

/**
 * CST（UTC+8）日历日工具。
 *
 * 后端所有用量聚合（日汇总、月度额度、区间查询）都按 CST 归属日切分，
 * 前端的日期窗口必须同口径：按 UTC 推算会让 CST 00:00–08:00 的数据落在窗口外，
 * 月度额度也会在月初多算/少算一天。
 */
const DAY_MS = 86_400_000
const CST_OFFSET_MS = 8 * 3_600_000

/** 今天的 CST 日历日（YYYY-MM-DD） */
export function cstToday(): string {
  const cstMidnightMs = Math.floor((Date.now() + CST_OFFSET_MS) / DAY_MS) * DAY_MS
  return new Date(cstMidnightMs).toISOString().slice(0, 10)
}

/** 本月 1 号的 CST 日历日（YYYY-MM-DD） */
export function cstMonthStart(): string {
  const today = cstToday()
  return `${today.slice(0, 7)}-01`
}

/** 当月剩余天数（含今天），用于「本月配额度」类文案 */
export function cstDaysLeftInMonth(): number {
  const today = cstToday()
  const [y, m, d] = today.split('-').map(Number)
  // Date.UTC 的第 0 天 = 上个月最后一天，第 1 天 = 下个月 1 号，故 next month day 0
  const monthEnd = new Date(Date.UTC(y, m, 0)).getUTCDate()
  return monthEnd - d + 1
}