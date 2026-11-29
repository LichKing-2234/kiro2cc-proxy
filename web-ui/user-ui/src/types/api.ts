// Copyright (c) 2026 Harllan He. Licensed under MIT.
export interface LoginRequest {
  apiKey: string
}

export interface LoginResponse {
  id: number
  name: string
  spendingLimit: number | null
  limitUnit: 'usd' | 'credits'
  /** 额度周期：lifetime（累计）| monthly（CST 自然月） */
  quotaWindow: 'lifetime' | 'monthly'
  totalCost: number
  totalCredits: number
  expiresAt: string | null
  durationDays: number | null
  activatedAt: string | null
}

export interface ModelUsage {
  model: string
  requests: number
  inputTokens: number
  outputTokens: number
  cost: number
}

export interface UsageResponse {
  id: number
  name: string
  spendingLimit: number | null
  limitUnit: 'usd' | 'credits'
  quotaWindow: 'lifetime' | 'monthly'
  expiresAt: string | null
  durationDays: number | null
  activatedAt: string | null
  totalRequests: number
  totalInputTokens: number
  totalOutputTokens: number
  totalCost: number
  totalCredits: number
  byModel: ModelUsage[]
  /** 当月（CST）`YYYY-MM` 及当月用量；月度额度 Key 的额度判断以此为准 */
  month: string
  monthRequests: number
  monthCost: number
  monthCredits: number
  monthCreditsSaved: number
}

/** 单个 Key 按 CST 日期的用量（`GET /api/user/usage/daily`） */
export interface KeyDailyUsage {
  date: string
  requests: number
  inputTokens: number
  outputTokens: number
  cacheReadTokens: number
  cost: number
  credits: number
  creditsSaved: number
}

export interface UsageRecordItem {
  model: string
  inputTokens: number
  outputTokens: number
  estimatedCost: number
  creditsUsed?: number
  creditsSaved?: number
  cacheReadInputTokens?: number
  cacheCreationInputTokens?: number
  createdAt: string
  clientIp?: string
  credentialLabel?: string
  thinkingTokenCount?: number
  isStream?: boolean
  userAgent?: string
  /** 请求结果；缺省表示正常完成（含旧数据） */
  outcome?: 'failed' | 'client_aborted'
}

export interface UsageRecordsPage {
  records: UsageRecordItem[]
  total: number
  page: number
  pageSize: number
  totalPages: number
}
