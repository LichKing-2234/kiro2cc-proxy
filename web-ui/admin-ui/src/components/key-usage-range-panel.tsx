// Copyright (c) 2026 Harllan He. Licensed under MIT.
import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { CalendarDays, Loader2, SearchX } from 'lucide-react'
import { DailyCreditsTrendChart, type TrendPoint } from '@/components/daily-credits-trend-chart'
import { FootSep } from '@/components/metrics'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { CELL, PANEL, PANEL_FOOT, PANEL_TITLE, TH_BASE } from '@/components/table-kit'
import { useKeyUsageRange } from '@/hooks/use-credentials'
import { cstMonthStart, cstToday } from '@/lib/cst'
import { formatCompactToken, localeTag } from '@/lib/locale'
import { formatCost } from '@/components/usage-log-table'

/** 预设档：days 走后端 preset，month/custom 走显式 CST 闭区间 */
type RangeKey = '7' | '14' | '30' | 'month' | 'custom'

const PRESET_DAYS: Record<'7' | '14' | '30', number> = { '7': 7, '14': 14, '30': 30 }

/** 序列跨度上限（与后端 days 夹取一致），超出时折线图不再适合逐日展示 */
const MAX_SPAN_DAYS = 366

/** 闭区间天数；非法/倒置返回 NaN */
function spanDays(from: string, to: string): number {
  const a = Date.parse(`${from}T00:00:00Z`)
  const b = Date.parse(`${to}T00:00:00Z`)
  if (Number.isNaN(a) || Number.isNaN(b) || a > b) return Number.NaN
  return Math.floor((b - a) / 86_400_000) + 1
}

const DATE_RE = /^\d{4}-\d{2}-\d{2}$/

/**
 * 单个 API Key 的「按时间看用量」面板。
 *
 * 数据源是 `/api-keys/:id/usage/range`（日汇总），不是请求明细分页：明细受
 * `MAX_RECORDS_PER_KEY` 裁剪，高流量 Key 一个月前的日期会被逐条挤掉，数字越看越少；
 * 日汇总不裁剪，因此这里的历史是稳的。月度额度 Key 默认落在「本月」档，
 * 面板同时把当月已用 / 额度直接摆出来，免得再去列表页比对。
 */
export function KeyUsageRangePanel({
  keyId,
  monthlyQuota,
  limitUnit,
}: {
  keyId: number
  /** 月度额度上限（credits 或 USD，取决于 limitUnit）；非月度 Key 为 null */
  monthlyQuota: number | null
  limitUnit: 'usd' | 'credits'
}) {
  const { t } = useTranslation()
  const [range, setRange] = useState<RangeKey>(monthlyQuota != null ? 'month' : '30')
  const [from, setFrom] = useState(cstMonthStart())
  const [to, setTo] = useState(cstToday())

  const params =
    range === 'month'
      ? { start: cstMonthStart(), end: cstToday() }
      : range === 'custom'
        ? { start: from, end: to }
        : { days: PRESET_DAYS[range] }

  const customInvalid = range === 'custom' && (!DATE_RE.test(from) || !DATE_RE.test(to) || spanDays(from, to) <= 0)
  const span = range === 'custom' ? spanDays(from, to) : params.days ?? 0
  const tooLong = Number.isFinite(span) && span > MAX_SPAN_DAYS

  const { data, isLoading, isError } = useKeyUsageRange(keyId, params, !customInvalid && !tooLong)

  const points: TrendPoint[] = (data?.byDay ?? []).map((d) => ({ date: d.date, credits: d.credits }))
  const used = limitUnit === 'credits' ? (data?.totalCredits ?? 0) : (data?.totalCost ?? 0)
  const percent = monthlyQuota && monthlyQuota > 0 ? Math.min(100, (used / monthlyQuota) * 100) : null

  const presets: { key: RangeKey; label: string }[] = [
    { key: '7', label: t('apiKeys.usageRange7') },
    { key: '14', label: t('apiKeys.usageRange14') },
    { key: '30', label: t('apiKeys.usageRange30') },
    { key: 'month', label: t('apiKeys.usageRangeMonth') },
    { key: 'custom', label: t('apiKeys.usageRangeCustom') },
  ]

  return (
    <div className="mt-[15px]">
      <h3 className={`${PANEL_TITLE} flex items-center gap-2`}>
        <CalendarDays className="size-[13px]" strokeWidth={1.8} aria-hidden="true" />
        {t('apiKeys.usageRangeTitle')}
      </h3>
      <section className={PANEL}>
        {/* 档位切换 + 自定义区间 */}
        <div className="flex flex-wrap items-center gap-1.5 border-b border-hairline px-3 py-2">
          {presets.map((p) => (
            <Button
              key={p.key}
              size="sm"
              variant={range === p.key ? 'default' : 'outline'}
              onClick={() => setRange(p.key)}
            >
              {p.label}
            </Button>
          ))}
          {range === 'custom' && (
            <div className="flex flex-wrap items-center gap-1.5">
              <Input
                type="date"
                aria-label={t('apiKeys.usageRangeFrom')}
                value={from}
                onChange={(e) => setFrom(e.target.value)}
                className="h-7 w-[132px] text-[12px]"
              />
              <span className="text-ink-3">–</span>
              <Input
                type="date"
                aria-label={t('apiKeys.usageRangeTo')}
                value={to}
                onChange={(e) => setTo(e.target.value)}
                className="h-7 w-[132px] text-[12px]"
              />
            </div>
          )}
          <span className="ml-auto text-[11px] text-ink-3">{t('apiKeys.usageRangeHint')}</span>
        </div>

        {/* 区间指标：请求 / credits / 费用 / 峰值日 */}
        <div className="flex flex-wrap items-baseline gap-x-6 gap-y-1 border-b border-hairline px-3 py-2 font-mono text-[12px] tabular-nums">
          <span>
            <span className="text-ink-3">{t('apiKeys.colRequests')} </span>
            <b className="text-ink">{(data?.totalRequests ?? 0).toLocaleString(localeTag())}</b>
          </span>
          <span>
            <span className="text-ink-3">{t('apiKeys.colCredits')} </span>
            <b className="text-brand">{(data?.totalCredits ?? 0).toFixed(2)} cr</b>
          </span>
          <span>
            <span className="text-ink-3">{t('common.colCost')} </span>
            <b className="text-warn">{formatCost(data?.totalCost ?? 0)}</b>
          </span>
          <span>
            <span className="text-ink-3">token </span>
            <b className="text-ink-2">
              {formatCompactToken((data?.totalInputTokens ?? 0) + (data?.totalOutputTokens ?? 0))}
            </b>
          </span>
          {data && (
            <span className="ml-auto text-[11px] text-ink-3">
              {data.fromDate} – {data.toDate}
            </span>
          )}
        </div>

        {/* 月度额度占用条（仅月度 Key） */}
        {monthlyQuota != null && percent != null && (
          <div className="border-b border-hairline px-3 py-2">
            <div className="flex items-baseline justify-between font-mono text-[11.5px] tabular-nums">
              <span className="text-ink-3">
                {t('apiKeys.quotaMonthLabel')} · {t('apiKeys.quotaResetsOnFirst')}
              </span>
              <span className="text-ink-2">
                {used.toFixed(2)} / {monthlyQuota.toFixed(2)} {limitUnit === 'credits' ? 'cr' : 'USD'} (
                {percent.toFixed(0)}%)
              </span>
            </div>
            <span className="mt-1 flex h-1 overflow-hidden rounded-[3px] bg-track">
              <span
                className="block h-full rounded-[3px] bg-brand"
                style={{ width: `${percent}%` }}
              />
            </span>
          </div>
        )}

        {/* 趋势图 + 逐日表 */}
        <div className="relative">
          {isLoading && (
            <div className="flex items-center justify-center gap-2 py-10 text-ink-3">
              <Loader2 className="size-4 animate-spin" />
            </div>
          )}
          {!isLoading && (isError || customInvalid || tooLong) && (
            <div className="flex flex-col items-center gap-1 py-10 text-ink-3">
              <SearchX className="size-4" />
              <span className="text-[12px]">
                {customInvalid ? t('apiKeys.usageRangeInvalid') : t('apiKeys.usageRangeEmpty')}
              </span>
            </div>
          )}
          {!isLoading && !isError && !customInvalid && points.length > 0 && (
            <div className="px-1 pt-2">
              <DailyCreditsTrendChart points={points} />
            </div>
          )}
          {!isLoading && !isError && !customInvalid && points.length === 0 && (
            <div className="flex flex-col items-center gap-1 py-10 text-ink-3">
              <SearchX className="size-4" />
              <span className="text-[12px]">{t('apiKeys.usageRangeEmpty')}</span>
            </div>
          )}
        </div>

        {(data?.byDay.length ?? 0) > 0 && (
          <div className="max-h-[32vh] overflow-y-auto border-t border-hairline">
            <table className="w-full border-separate border-spacing-0">
              <thead>
                <tr>
                  <th className={TH_BASE}>{t('apiKeys.colDate')}</th>
                  <th className={`${TH_BASE} text-right`}>{t('apiKeys.colRequests')}</th>
                  <th className={`${TH_BASE} text-right`}>{t('apiKeys.colCredits')}</th>
                  <th className={`${TH_BASE} text-right`}>{t('common.colCost')}</th>
                </tr>
              </thead>
              <tbody className="[&_tr:last-child>td]:border-b-0">
                {[...(data?.byDay ?? [])].reverse().map((d) => (
                  <tr key={d.date} className="transition-colors hover:bg-surface-2">
                    <td className={`${CELL} font-mono text-[12px] text-ink-2`}>{d.date}</td>
                    <td className={`${CELL} text-right font-mono text-[12px] tabular-nums text-ink-2`}>
                      {d.requests.toLocaleString(localeTag())}
                    </td>
                    <td className={`${CELL} text-right font-mono text-[12px] tabular-nums text-brand`}>
                      {d.credits.toFixed(2)}
                    </td>
                    <td className={`${CELL} text-right font-mono text-[12px] tabular-nums text-warn`}>
                      {formatCost(d.cost)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        <div className={PANEL_FOOT}>
          <span className="text-[11px] text-ink-3">
            {data ? `${data.byDay.length} ${t('apiKeys.colDate')}` : ''}
          </span>
          <div className="ml-auto flex items-center gap-2 text-[11px] text-ink-3">
            <span>{t('apiKeys.usageRangeHint')}</span>
            <FootSep />
          </div>
        </div>
      </section>
    </div>
  )
}