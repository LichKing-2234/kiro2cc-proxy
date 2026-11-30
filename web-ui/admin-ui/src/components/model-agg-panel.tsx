// Copyright (c) 2026 Harllan He. Licensed under MIT.
// 区间用量分组面板：按「模型」或「API Key」聚合，可折叠，账号详情页 / API Key
// 详情页 / 使用日志页共用。
//
// 数据源是 `GET /api/admin/usage/groups?from&to`（日汇总聚合），**不是**当前页的
// 请求明细。旧实现在明细上做分组有两个硬伤：明细按 Key 截断到 10 万条、区间明细
// 查询还会截断到最新 1 万条，导致分组数字随时间倒退；而且只覆盖当前页，翻页后
// 数字全变。日汇总按 (key, CST 日期, 账号, 模型) 聚合且不裁剪，分组是区间全集。
import { useId, useMemo, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { ChevronDown, KeyRound, Loader2 } from 'lucide-react'
import { CELL, PANEL, ROW_HOVER, TH_BASE, TableScroll } from '@/components/table-kit'
import { formatCost, getModelColor } from '@/components/usage-log-table'
import { Segmented, type SegmentedOption } from '@/components/toolbar'
import { useUsageGroups } from '@/hooks/use-credentials'
import { formatTokenCount, localeTag } from '@/lib/locale'
import type { GroupUsage } from '@/types/api'

/** 分组维度 */
type GroupDim = 'model' | 'key'

/** 表头：分组名 + 5 个右对齐数值列（与请求日志同口径） */
const GROUP_COLS: { labelKey: string; num?: boolean }[] = [
  { labelKey: 'dailyStats.groupColName' },
  { labelKey: 'apiKeys.colRequests', num: true },
  { labelKey: 'apiKeys.colInputTokens', num: true },
  { labelKey: 'apiKeys.colOutputTokens', num: true },
  { labelKey: 'common.colCost', num: true },
  { labelKey: 'apiKeys.colCredits', num: true },
  { labelKey: 'dailyStats.groupColShare', num: true },
]

/** 折叠偏好：模块级可变引用，跨实例/跨重挂共享（仅 UI 偏好，非业务数据） */
const groupOpenRef = { current: true }
/** 维度偏好同样跨重挂保留：用户在「按 Key」看完再切页不应跳回「按模型」 */
const groupDimRef: { current: GroupDim } = { current: 'model' }

export function UsageGroupPanel({ from, to }: { from: string; to: string }) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(groupOpenRef.current)
  const [dim, setDim] = useState<GroupDim>(groupDimRef.current)
  const bodyId = useId()

  const { data, isLoading, isError } = useUsageGroups(from, to, open)

  const toggle = () => {
    groupOpenRef.current = !open
    setOpen(groupOpenRef.current)
  }

  const rows: GroupUsage[] = useMemo(
    () => (dim === 'model' ? (data?.byModel ?? []) : (data?.byKey ?? [])),
    [data, dim],
  )

  // 占比以区间总 credits 为分母：模型维度合计与 Key 维度合计相等（同一份日汇总），
  // 所以无论切到哪一维，百分比都能加起来 100%
  const total = data?.totalCredits ?? 0

  const dimOptions: SegmentedOption<GroupDim>[] = [
    { key: 'model', label: t('dailyStats.groupByModel'), count: data?.byModel.length },
    { key: 'key', label: t('dailyStats.groupByKey'), count: data?.byKey.length },
  ]

  return (
    <div className="mt-[15px]">
      <div className="mb-[7px] flex flex-wrap items-center gap-3">
        <button
          type="button"
          onClick={toggle}
          aria-expanded={open}
          aria-controls={bodyId}
          className="flex items-center gap-[5px] text-left text-[10.5px] font-semibold uppercase tracking-[.07em] text-ink-3 transition-colors hover:text-ink focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand"
        >
          <ChevronDown
            className={`size-[13px] flex-none transition-transform ${open ? '' : '-rotate-90'}`}
            strokeWidth={1.8}
            aria-hidden="true"
          />
          {t('dailyStats.groupTitle')}
        </button>
        {open && (
          <>
            <Segmented
              groupLabel={t('dailyStats.groupTitle')}
              options={dimOptions}
              value={dim}
              onChange={(v) => {
                groupDimRef.current = v
                setDim(v)
              }}
            />
            <span className="text-[11px] text-ink-3">
              {t('dailyStats.groupRangeHint', { from, to })}
            </span>
            {data && (
              <span className="ml-auto font-mono text-[11px] tabular-nums text-ink-3">
                {t('dailyStats.groupTotal', {
                  credits: data.totalCredits.toFixed(2),
                  requests: data.totalRequests.toLocaleString(localeTag()),
                })}
              </span>
            )}
          </>
        )}
      </div>

      {open && (
        <section id={bodyId} aria-label={t('dailyStats.groupTitle')} className={PANEL}>
          {isLoading && (
            <div className="flex items-center justify-center gap-2 py-8 text-ink-3">
              <Loader2 className="size-4 animate-spin" />
            </div>
          )}
          {!isLoading && isError && (
            <div className="px-4 py-8 text-center text-[12.5px] text-ink-3">
              {t('common.loadFailed')}
            </div>
          )}
          {!isLoading && !isError && rows.length === 0 && (
            <div className="px-4 py-8 text-center text-[12.5px] text-ink-3">
              {t('dailyStats.groupEmpty')}
            </div>
          )}
          {!isLoading && !isError && rows.length > 0 && (
            <TableScroll className="max-h-[42vh] overflow-y-auto">
              <table className="w-full border-separate border-spacing-0">
                <thead>
                  <tr>
                    {GROUP_COLS.map((col) => (
                      <th key={col.labelKey} className={`${TH_BASE} ${col.num ? 'text-right' : ''}`}>
                        {t(col.labelKey)}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody className="[&_tr:last-child>td]:border-b-0">
                  {rows.map((row) => {
                    const share = total > 0 ? (row.credits / total) * 100 : 0
                    return (
                      <tr key={row.key} className={ROW_HOVER}>
                        <td className={CELL}>
                          <span className="inline-flex min-w-0 items-center gap-1.5">
                            {dim === 'key' && (
                              <KeyRound
                                className="size-[12px] flex-none text-ink-3"
                                strokeWidth={1.8}
                                aria-hidden="true"
                              />
                            )}
                            <span
                              className={`truncate text-[12px] ${
                                dim === 'model' ? `font-mono ${getModelColor(row.label)}` : 'text-ink'
                              }`}
                              title={row.label}
                            >
                              {row.label}
                            </span>
                          </span>
                        </td>
                        <td className={`${CELL} text-right font-mono text-[12px] tabular-nums text-ink-2`}>
                          {row.requests.toLocaleString(localeTag())}
                        </td>
                        <td className={`${CELL} text-right font-mono text-[12px] tabular-nums text-ink-2`}>
                          {formatTokenCount(row.inputTokens)}
                        </td>
                        <td className={`${CELL} text-right font-mono text-[12px] tabular-nums text-ink-2`}>
                          {formatTokenCount(row.outputTokens)}
                        </td>
                        <td className={`${CELL} text-right font-mono text-[12px] font-medium tabular-nums text-warn`}>
                          {formatCost(row.cost)}
                        </td>
                        <td className={`${CELL} text-right font-mono text-[12px] font-medium tabular-nums text-brand`}>
                          {row.credits.toFixed(2)}
                        </td>
                        <td className={`${CELL} text-right font-mono text-[12px] tabular-nums text-ink-3`}>
                          {share.toFixed(1)}%
                        </td>
                      </tr>
                    )
                  })}
                </tbody>
              </table>
            </TableScroll>
          )}
        </section>
      )}
    </div>
  )
}
