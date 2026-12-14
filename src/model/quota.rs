// Copyright (c) 2026 Harllan He. Licensed under MIT.

//! API Key 额度判定：按 `limit_unit`（credits / usd）与 `quota_window`（lifetime / monthly）取已用量。
//!
//! 该模块是「额度已用多少」的唯一口径：Anthropic 入站中间件、native 入站、用户端用量接口
//! 都调用这里，避免三处各写一套 `used` 计算而在月度模式上出现口径差。
//!
//! 月度模式只统计 CST（UTC+8）当前自然月，跨月第一天的用量自动从零开始；累计模式
//! （旧行为）统计日汇总上线以来的全部历史。两者都读日汇总，不受明细裁剪影响。

use crate::model::api_key::{QUOTA_WINDOW_MONTHLY, normalize_quota_window};
use crate::model::usage::{UsageTracker, cst_current_month};

/// 一次额度判定的结果（`limit` 已按 `spending_limit` 给出）
#[derive(Debug, Clone)]
pub struct QuotaSnapshot {
    /// 已用量（credits 或 USD，取决于 `is_credits`）
    pub used: f64,
    /// 额度上限
    pub limit: f64,
    /// 是否按真实 credits 计量
    pub is_credits: bool,
    /// 是否月度周期
    pub is_monthly: bool,
    /// 月度周期时的 CST 月份 `YYYY-MM`；累计周期为空串
    pub month: String,
}

impl QuotaSnapshot {
    /// 是否已超额（达到即拒绝，与改造前 `used >= limit` 一致）
    pub fn exceeded(&self) -> bool {
        self.used >= self.limit
    }

    /// 面向客户端的错误文案（含周期，便于用户判断何时恢复）
    pub fn message(&self) -> String {
        if self.is_credits {
            format!(
                "API key spending limit exceeded. Used: {:.2} credits, Limit: {:.2} credits{}",
                self.used,
                self.limit,
                self.window_suffix()
            )
        } else {
            format!(
                "API key spending limit exceeded. Used: ${:.2}, Limit: ${:.2}{}",
                self.used,
                self.limit,
                self.window_suffix()
            )
        }
    }

    fn window_suffix(&self) -> String {
        if self.is_monthly {
            format!(" (monthly quota for {} CST, resets on the 1st)", self.month)
        } else {
            String::new()
        }
    }
}

/// 计算指定 Key 的已用量；`tracker` 为 None（用量追踪未启用）时返回 None
pub fn quota_usage(
    tracker: Option<&UsageTracker>,
    api_key_id: u32,
    limit: f64,
    limit_unit: &str,
    quota_window: &str,
) -> Option<QuotaSnapshot> {
    let tracker = tracker?;
    let is_credits = limit_unit.eq_ignore_ascii_case("credits");
    let is_monthly = normalize_quota_window(quota_window) == QUOTA_WINDOW_MONTHLY;
    let month = if is_monthly {
        cst_current_month()
    } else {
        String::new()
    };
    let used = if is_monthly {
        tracker.get_month_usage(api_key_id, &month, limit_unit)
    } else if is_credits {
        tracker.get_total_credits(api_key_id)
    } else {
        tracker.get_total_cost(api_key_id)
    };
    Some(QuotaSnapshot {
        used,
        limit,
        is_credits,
        is_monthly,
        month,
    })
}
