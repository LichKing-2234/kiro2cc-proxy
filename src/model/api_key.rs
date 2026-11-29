// Copyright (c) 2026 Harllan He. Licensed under MIT.

//! API Key 数据模型：子密钥结构、额度限制（次数/Token）与持久化读写。
use crate::common::fs::atomic_write;
use chrono::{DateTime, Utc};
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// 单个 API Key
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiKey {
    pub id: u32,
    pub key: String,
    pub name: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<DateTime<Utc>>,
    /// 额度限制数值，None 表示不限额（按日期模式）
    /// 单位由 `limit_unit` 决定：`"usd"`（默认，estimated_cost 累加）或 `"credits"`（真实 credits 累加）
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spending_limit: Option<f64>,
    /// 额度计量单位（"usd" | "credits"），默认 "usd" 保持向后兼容
    #[serde(default = "default_limit_unit")]
    pub limit_unit: String,
    /// 额度周期（"lifetime" | "monthly"），默认 "lifetime" 保持向后兼容
    ///
    /// - `lifetime`：`spending_limit` 对比该 Key 的全部历史累计（旧行为）
    /// - `monthly`：只对比 CST（UTC+8）当前自然月的累计，跨月自动从零开始
    ///
    /// 月度额度依赖日汇总（`api_key_daily_usage.json`），不依赖会被裁剪的明细。
    #[serde(default = "default_quota_window")]
    pub quota_window: String,
    /// 有效期天数（懒激活模式），首次使用后才开始计时
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_days: Option<f64>,
    /// 首次使用激活时间
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activated_at: Option<DateTime<Utc>>,
    /// 绑定的账号 ID 列表，None 或空列表表示不限制（使用全局策略）
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bound_credential_ids: Option<Vec<u64>>,
}

fn default_enabled() -> bool {
    true
}

fn default_limit_unit() -> String {
    "usd".to_string()
}

fn default_quota_window() -> String {
    QUOTA_WINDOW_LIFETIME.to_string()
}

/// 额度周期：累计（旧行为）
pub const QUOTA_WINDOW_LIFETIME: &str = "lifetime";
/// 额度周期：自然月（CST）
pub const QUOTA_WINDOW_MONTHLY: &str = "monthly";

/// 归一化额度周期：仅 `monthly` 生效，其他值（含空串/大小写变体）一律回退累计
pub fn normalize_quota_window(raw: &str) -> &'static str {
    if raw.eq_ignore_ascii_case(QUOTA_WINDOW_MONTHLY) {
        QUOTA_WINDOW_MONTHLY
    } else {
        QUOTA_WINDOW_LIFETIME
    }
}

impl ApiKey {
    /// 生成新的 API Key
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: u32,
        name: String,
        expires_at: Option<DateTime<Utc>>,
        spending_limit: Option<f64>,
        limit_unit: String,
        quota_window: String,
        duration_days: Option<f64>,
        bound_credential_ids: Option<Vec<u64>>,
    ) -> Self {
        Self {
            id,
            key: generate_api_key(),
            name,
            enabled: true,
            created_at: Utc::now(),
            expires_at,
            spending_limit,
            limit_unit,
            quota_window: normalize_quota_window(&quota_window).to_string(),
            duration_days,
            activated_at: None,
            bound_credential_ids,
        }
    }

    /// 检查是否已过期
    /// 待激活状态（duration_days 有值但 activated_at 为 None）返回 false
    pub fn is_expired(&self) -> bool {
        if self.duration_days.is_some() && self.activated_at.is_none() {
            return false;
        }
        self.expires_at
            .map(|exp| Utc::now() >= exp)
            .unwrap_or(false)
    }

    /// 检查是否为活跃状态（已激活且未过期）
    pub fn is_active(&self) -> bool {
        self.activated_at.is_some() && !self.is_expired()
    }

    /// 激活 key：设置 activated_at 并计算 expires_at
    /// 幂等操作，已激活的 key 直接跳过
    pub fn activate(&mut self) -> bool {
        if self.activated_at.is_some() || self.duration_days.is_none() {
            return false;
        }
        let now = Utc::now();
        let days = self.duration_days.unwrap();
        let duration = chrono::Duration::milliseconds((days * 86_400_000.0) as i64);
        self.activated_at = Some(now);
        self.expires_at = Some(now + duration);
        true
    }
}
/// 生成 sk- 前缀的随机 API Key
fn generate_api_key() -> String {
    let id = uuid::Uuid::new_v4();
    format!("sk-{}", id.simple())
}

/// API Key 认证结果
pub enum ApiKeyAuthResult {
    /// 认证通过，携带 key ID 和名称
    Valid {
        id: u32,
        name: String,
        spending_limit: Option<f64>,
        limit_unit: String,
        quota_window: String,
        bound_credential_ids: Option<Vec<u64>>,
    },
    /// Key 已被禁用
    Disabled,
    /// Key 已过期
    Expired,
    /// Key 不存在
    NotFound,
}

/// API Key 管理器（线程安全）
pub struct ApiKeyManager {
    keys: RwLock<Vec<ApiKey>>,
    file_path: PathBuf,
    /// 历史最大 API Key ID（单调递增，跨删除/重启持久化）
    ///
    /// key 删除后其 id 会从 `api_keys.json` 中消失，但 `api_key_usage.json` 中按
    /// `api_key_id` 存储的用量记录并不清理。若新 key 仍按"当前列表最大值 + 1"分配，
    /// 会复用已删除 key 的 id，从而继承其历史用量与累计消费额——后者是消费上限的
    /// 判定依据，新 key 可能一次请求都没发就被判超额。
    next_id_counter: AtomicU32,
    /// 计数器落盘串行锁：串行化"重读磁盘 → 取 max → 写盘"
    counter_lock: Mutex<()>,
    /// 新建 Key 的默认月度额度（credits）与生效前缀，见 `Config::monthly_quota_credits`
    ///
    /// 仅对名称以 `prefix` 开头且调用方未显式指定 `spending_limit` 的 Key 生效，
    /// 管理员手工建的白名单 Key 不会被动加额度。
    create_quota_default: RwLock<Option<(f64, String)>>,
}

impl ApiKeyManager {
    /// 从文件加载，文件不存在则创建空列表
    pub fn load<P: AsRef<Path>>(path: P) -> anyhow::Result<Self> {
        let path = path.as_ref().to_path_buf();
        let keys: Vec<ApiKey> = if path.exists() {
            let content = fs::read_to_string(&path)?;
            if content.trim().is_empty() {
                Vec::new()
            } else {
                serde_json::from_str(&content)?
            }
        } else {
            Vec::new()
        };

        // ID 计数器种子 = 当前列表最大 id 与 持久化计数器 的较大值。
        // 二者缺一不可：列表为空时靠计数器兜底；列表非空但 id 均小于计数器时
        // （如重启后只剩 #1，而计数器已因此前存在过 #5 记为 5），仍需取计数器，
        // 否则会丢失磁盘上的历史高位 ID，导致新 key 复用已删除 key 的 id。
        let max_existing = keys.iter().map(|k| k.id).max().unwrap_or(0);
        let persisted = Self::load_id_counter_from_path(&path);
        let seed = max_existing.max(persisted);

        let manager = Self {
            keys: RwLock::new(keys),
            file_path: path,
            next_id_counter: AtomicU32::new(seed),
            counter_lock: Mutex::new(()),
            create_quota_default: RwLock::new(None),
        };

        // 无条件落盘，自愈缺失/损坏的计数器文件（存量部署首次运行即走此路径）
        manager.save_id_counter_at_least(seed);

        Ok(manager)
    }

    /// ID 计数器文件路径（与 `api_keys.json` 同目录）
    ///
    /// 独立于 key 列表本身持久化，确保 key 被删除后该文件仍保留曾分配过的最大 id。
    fn id_counter_path_for(api_keys_path: &Path) -> Option<PathBuf> {
        api_keys_path
            .parent()
            .map(|d| d.join("api_key_id_counter.json"))
    }

    /// 读取历史最大 ID 计数器（静态版本，供 `load()` 在实例构造前调用）；
    /// 文件缺失或解析失败均返回 0
    fn load_id_counter_from_path(api_keys_path: &Path) -> u32 {
        let Some(path) = Self::id_counter_path_for(api_keys_path) else {
            return 0;
        };
        let Ok(content) = fs::read_to_string(&path) else {
            return 0;
        };
        #[derive(Deserialize)]
        struct IdCounterFile {
            #[serde(rename = "maxId")]
            max_id: u32,
        }
        serde_json::from_str::<IdCounterFile>(&content)
            .map(|c| c.max_id)
            .unwrap_or(0)
    }

    /// 将 ID 计数器持久化到磁盘（写入不小于 `min_value` 的值）
    ///
    /// 锁内重新读取磁盘现有值，与 `min_value`、内存计数器三者取最大值再写入：否则
    /// 并发调用时可能较大值先落盘、较小值后落盘将其覆盖，进程若在该窗口崩溃重启，
    /// 会从磁盘读到被覆盖的较小值，削弱单调性保证（进而复用已分配过的 id）。
    ///
    /// 写失败仅告警不阻断——内存计数器仍然单调，本进程内不会分配出重复 id。
    fn save_id_counter_at_least(&self, min_value: u32) {
        let Some(path) = Self::id_counter_path_for(&self.file_path) else {
            return;
        };
        let _guard = self.counter_lock.lock();
        let in_memory = self.next_id_counter.load(Ordering::Relaxed);
        let on_disk = Self::load_id_counter_from_path(&self.file_path);
        let target = on_disk.max(min_value).max(in_memory);
        let json = serde_json::json!({ "maxId": target }).to_string();

        // 相对路径且无目录部分时 parent() 返回空路径，create_dir_all("") 会报错
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
        if let Some(parent) = parent
            && let Err(e) = fs::create_dir_all(parent)
        {
            tracing::warn!("创建 API Key ID 计数器目录失败: {}", e);
            return;
        }
        if let Err(e) = atomic_write(&path, json.as_bytes()) {
            tracing::warn!("保存 API Key ID 计数器失败: {}", e);
        }
    }

    /// 分配一个从未被使用过的 API Key ID（线程安全，单调递增，持久化）
    ///
    /// 计数器从 0 起，首次 `fetch_add` 返回 0、分配出 1 —— id 0 是保留给主密钥的
    /// （见 `UsageRecord::api_key_id` 注释），分配路径不能吐出 0。
    fn allocate_new_id(&self) -> u32 {
        let new_id = self.next_id_counter.fetch_add(1, Ordering::SeqCst) + 1;
        self.save_id_counter_at_least(new_id);
        new_id
    }

    /// 用外部已知的历史最大 id 补齐计数器种子（只增不减）
    ///
    /// 计数器文件首次不存在时（所有存量部署），`load()` 只能按当前 key 列表推算，
    /// 会漏掉已删除 key 曾用过的高位 id。启动时由 `main` 传入 `api_key_usage.json`
    /// 中出现过的最大 `api_key_id` 兜住这个窗口。
    pub fn seed_id_counter_at_least(&self, min_id: u32) {
        self.next_id_counter.fetch_max(min_id, Ordering::SeqCst);
        self.save_id_counter_at_least(min_id);
    }

    /// 持久化到文件
    fn save(&self) -> anyhow::Result<()> {
        let keys = self.keys.read();
        let content = serde_json::to_string_pretty(&*keys)?;
        if let Some(parent) = self.file_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&self.file_path, content)?;
        Ok(())
    }

    /// 验证请求中的 key
    pub fn authenticate(&self, key: &str) -> ApiKeyAuthResult {
        let keys = self.keys.read();
        match keys.iter().find(|k| k.key == key) {
            Some(api_key) => {
                if !api_key.enabled {
                    ApiKeyAuthResult::Disabled
                } else if api_key.is_expired() {
                    ApiKeyAuthResult::Expired
                } else {
                    ApiKeyAuthResult::Valid {
                        id: api_key.id,
                        name: api_key.name.clone(),
                        spending_limit: api_key.spending_limit,
                        limit_unit: api_key.limit_unit.clone(),
                        quota_window: normalize_quota_window(&api_key.quota_window).to_string(),
                        bound_credential_ids: api_key.bound_credential_ids.clone(),
                    }
                }
            }
            None => ApiKeyAuthResult::NotFound,
        }
    }

    /// 只读认证：只要 key 存在就放行（不检查过期/禁用/额度）
    /// 用于用户查询用量等只读场景
    pub fn authenticate_readonly(&self, key: &str) -> ApiKeyAuthResult {
        let keys = self.keys.read();
        match keys.iter().find(|k| k.key == key) {
            Some(api_key) => ApiKeyAuthResult::Valid {
                id: api_key.id,
                name: api_key.name.clone(),
                spending_limit: api_key.spending_limit,
                limit_unit: api_key.limit_unit.clone(),
                quota_window: normalize_quota_window(&api_key.quota_window).to_string(),
                bound_credential_ids: api_key.bound_credential_ids.clone(),
            },
            None => ApiKeyAuthResult::NotFound,
        }
    }
    /// 获取所有 key（克隆）
    pub fn list(&self) -> Vec<ApiKey> {
        self.keys.read().clone()
    }

    /// 创建新 key
    #[allow(clippy::too_many_arguments)]
    pub fn create(
        &self,
        name: String,
        expires_at: Option<DateTime<Utc>>,
        spending_limit: Option<f64>,
        limit_unit: Option<String>,
        quota_window: Option<String>,
        duration_days: Option<f64>,
        bound_credential_ids: Option<Vec<u64>>,
        allow_default_quota: bool,
    ) -> anyhow::Result<ApiKey> {
        // 未显式给额度、且名称命中默认策略前缀时，套用「每月 N credits」
        // （kiro-native-gateway 自动建的 sub2api-* Key 走这条路径）。
        // `allow_default_quota=false` 用于管理员显式选择「不限额度」的场景。
        let default_quota = self
            .create_quota_default
            .read()
            .clone()
            .filter(|(_, prefix)| name.starts_with(prefix))
            .filter(|_| spending_limit.is_none())
            .filter(|_| allow_default_quota);
        let (spending_limit, limit_unit, quota_window) = match default_quota {
            Some((limit, _)) => (
                Some(limit),
                Some("credits".to_string()),
                Some(QUOTA_WINDOW_MONTHLY.to_string()),
            ),
            None => (spending_limit, limit_unit, quota_window),
        };

        // 先分配 id 再取写锁：allocate_new_id 内含 fsync 磁盘写，不应持写锁跨越
        let next_id = self.allocate_new_id();
        let api_key = ApiKey::new(
            next_id,
            name,
            expires_at,
            spending_limit,
            limit_unit.unwrap_or_else(default_limit_unit),
            quota_window.unwrap_or_else(default_quota_window),
            duration_days,
            bound_credential_ids,
        );
        self.keys.write().push(api_key.clone());
        self.save()?;
        Ok(api_key)
    }

    /// 更新 key（name, enabled, expires_at, spending_limit, limit_unit, duration_days）
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &self,
        id: u32,
        name: Option<String>,
        enabled: Option<bool>,
        expires_at: Option<Option<DateTime<Utc>>>,
        spending_limit: Option<Option<f64>>,
        limit_unit: Option<String>,
        quota_window: Option<String>,
        duration_days: Option<Option<f64>>,
        bound_credential_ids: Option<Option<Vec<u64>>>,
    ) -> anyhow::Result<Option<ApiKey>> {
        let mut keys = self.keys.write();
        let Some(api_key) = keys.iter_mut().find(|k| k.id == id) else {
            return Ok(None);
        };
        if let Some(name) = name {
            api_key.name = name;
        }
        if let Some(enabled) = enabled {
            api_key.enabled = enabled;
        }
        if let Some(expires_at) = expires_at {
            api_key.expires_at = expires_at;
        }
        if let Some(spending_limit) = spending_limit {
            api_key.spending_limit = spending_limit;
        }
        if let Some(limit_unit) = limit_unit {
            api_key.limit_unit = limit_unit;
        }
        if let Some(quota_window) = quota_window {
            api_key.quota_window = normalize_quota_window(&quota_window).to_string();
        }
        if let Some(duration_days) = duration_days {
            match duration_days {
                Some(new_days) => {
                    // 待激活 = duration_days 有值但从未激活；永不过期 key 从未走 activate()，
                    // activated_at 为 None 但一直在正常使用，不能误判为待激活
                    let currently_pending =
                        api_key.duration_days.is_some() && api_key.activated_at.is_none();
                    if !currently_pending && api_key.is_active() && api_key.expires_at.is_some() {
                        // 活跃 Key（有到期时间）：在当前到期时间上增量续期
                        let extension =
                            chrono::Duration::milliseconds((new_days * 86_400_000.0) as i64);
                        let new_expires = api_key.expires_at.unwrap() + extension;
                        api_key.expires_at = Some(new_expires);
                        // 重算 duration_days 为从激活到新到期的总天数
                        let total_ms =
                            (new_expires - api_key.activated_at.unwrap()).num_milliseconds();
                        api_key.duration_days = Some(total_ms as f64 / 86_400_000.0);
                    } else if !currently_pending && api_key.enabled && !api_key.is_expired() {
                        // 生效中的永不过期 key（activated_at 为 None 但在使用）：立即激活。
                        // disabled 的 key 不激活，保持待激活，重新启用后首次使用再计时
                        let now = Utc::now();
                        api_key.duration_days = Some(new_days);
                        api_key.activated_at = Some(now);
                        api_key.expires_at = Some(
                            now + chrono::Duration::milliseconds((new_days * 86_400_000.0) as i64),
                        );
                    } else {
                        // 已过期或待激活：重置为待激活状态
                        api_key.duration_days = Some(new_days);
                        api_key.activated_at = None;
                        api_key.expires_at = None;
                    }
                }
                None => {
                    // 切换为"永不过期"模式
                    api_key.duration_days = None;
                    api_key.activated_at = None;
                }
            }
        }
        if let Some(ids) = bound_credential_ids {
            api_key.bound_credential_ids = ids;
        }
        let updated = api_key.clone();
        drop(keys);
        self.save()?;
        Ok(Some(updated))
    }

    /// 删除 key
    pub fn delete(&self, id: u32) -> anyhow::Result<bool> {
        let mut keys = self.keys.write();
        let len_before = keys.len();
        keys.retain(|k| k.id != id);
        let deleted = keys.len() < len_before;
        drop(keys);
        if deleted {
            self.save()?;
        }
        Ok(deleted)
    }

    /// 激活指定 key（幂等操作）
    /// 已激活或非懒激活模式的 key 直接跳过
    pub fn activate_key(&self, id: u32) -> anyhow::Result<()> {
        let mut keys = self.keys.write();
        let Some(api_key) = keys.iter_mut().find(|k| k.id == id) else {
            return Ok(());
        };
        if api_key.activate() {
            drop(keys);
            self.save()?;
        }
        Ok(())
    }
    /// 设置新建 Key 的默认月度额度（`limit` credits/月，仅作用于名称以 `prefix` 开头的 Key）
    pub fn set_create_quota_default(&self, limit: Option<f64>, prefix: &str) {
        let value = limit
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| (v, prefix.to_string()));
        *self.create_quota_default.write() = value;
    }

    /// 批量套用月度额度策略：把匹配 `matches` 的 Key 设成
    /// `spending_limit=limit` / `limit_unit=credits` / `quota_window=monthly`，
    /// 已符合策略的 Key 不写盘。
    ///
    /// 用于存量 Key 的「一键改月度额度」：`config.monthlyQuotaCredits` 启动时自动套用
    /// 一次（见 `main`），Admin 面板的批量操作也走同一路径，口径只有一处。
    /// 返回实际被改写的 Key 数量。
    pub fn apply_monthly_quota(
        &self,
        limit: f64,
        matches: impl Fn(&ApiKey) -> bool,
    ) -> anyhow::Result<usize> {
        if !limit.is_finite() || limit <= 0.0 {
            anyhow::bail!("monthly quota limit must be a positive finite number");
        }
        let mut changed = 0usize;
        {
            let mut keys = self.keys.write();
            for key in keys.iter_mut() {
                if !matches(key) {
                    continue;
                }
                let same_limit = key
                    .spending_limit
                    .map(|v| (v - limit).abs() < f64::EPSILON)
                    .unwrap_or(false);
                let same_unit = key.limit_unit.eq_ignore_ascii_case("credits");
                let same_window = normalize_quota_window(&key.quota_window) == QUOTA_WINDOW_MONTHLY;
                if same_limit && same_unit && same_window {
                    continue;
                }
                key.spending_limit = Some(limit);
                key.limit_unit = "credits".to_string();
                key.quota_window = QUOTA_WINDOW_MONTHLY.to_string();
                changed += 1;
            }
        }
        if changed > 0 {
            self.save()?;
        }
        Ok(changed)
    }

    // APPEND_MARKER2
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 测试专用临时目录：Drop 时清理，即使中途 assert! panic 也不残留
    /// （标准库 unwind 会执行 Drop），避免 CI 机器上堆积垂悬目录。
    struct TempDirGuard(PathBuf);

    impl TempDirGuard {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("k2cc_apikey_{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn keys_path(&self) -> PathBuf {
            self.0.join("api_keys.json")
        }

        fn counter_path(&self) -> PathBuf {
            self.0.join("api_key_id_counter.json")
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn create_key(mgr: &ApiKeyManager, name: &str) -> ApiKey {
        mgr.create(name.to_string(), None, None, None, None, None, None, true)
            .unwrap()
    }

    /// 回归测试：同进程内删除 key 后，新建的 key 不得复用被删除的 id。
    /// 复用会让新 key 继承 api_key_usage.json 中该 id 的用量与累计消费额，
    /// 后者是消费上限的判定依据。
    #[test]
    fn test_create_never_reuses_deleted_id_within_same_process() {
        let dir = TempDirGuard::new();
        let mgr = ApiKeyManager::load(dir.keys_path()).unwrap();

        assert_eq!(create_key(&mgr, "k1").id, 1);
        assert_eq!(create_key(&mgr, "k2").id, 2);
        assert!(mgr.delete(2).unwrap());

        // 旧逻辑 max(id) + 1 会在此再次分配出 2
        assert_eq!(create_key(&mgr, "k3").id, 3);
    }

    /// 回归测试：进程重启（从磁盘重新 load）后，新建的 key 仍不得复用已删除的 id
    #[test]
    fn test_create_never_reuses_deleted_id_after_restart() {
        let dir = TempDirGuard::new();
        {
            let mgr = ApiKeyManager::load(dir.keys_path()).unwrap();
            create_key(&mgr, "k1");
            create_key(&mgr, "k2");
            assert!(mgr.delete(2).unwrap());
        }

        // 模拟重启：api_keys.json 中只剩 #1，高位 id 只存在于计数器文件里
        let mgr = ApiKeyManager::load(dir.keys_path()).unwrap();
        assert_eq!(mgr.list().len(), 1);
        assert_eq!(create_key(&mgr, "k3").id, 3);
    }

    /// 回归测试：计数器文件尚不存在的存量部署，靠 usage 历史补种子避免首次复用。
    /// 这是仅凭 api_keys.json 无法覆盖的窗口——已删除 key 的高位 id 只在
    /// api_key_usage.json 中留有痕迹。
    #[test]
    fn test_seed_from_usage_history_prevents_first_run_reuse() {
        let dir = TempDirGuard::new();

        // 构造存量现场：api_keys.json 中只有 #1，且没有计数器文件
        let mgr = ApiKeyManager::load(dir.keys_path()).unwrap();
        create_key(&mgr, "k1");
        drop(mgr);
        std::fs::remove_file(dir.counter_path()).unwrap();

        let mgr = ApiKeyManager::load(dir.keys_path()).unwrap();
        // usage 历史中出现过 #5（其用量记录仍留在 api_key_usage.json 中）
        mgr.seed_id_counter_at_least(5);

        assert_eq!(create_key(&mgr, "k2").id, 6);
    }

    /// 回归测试：并发分配的 id 必须两两不同，且不得吐出保留给主密钥的 0
    #[test]
    fn test_allocate_new_id_concurrent_calls_never_collide() {
        let dir = TempDirGuard::new();
        let mgr = std::sync::Arc::new(ApiKeyManager::load(dir.keys_path()).unwrap());

        let handles: Vec<_> = (0..20)
            .map(|_| {
                let m = mgr.clone();
                std::thread::spawn(move || m.allocate_new_id())
            })
            .collect();

        let mut ids: Vec<u32> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        let total = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), total, "并发分配出现重复 id");
        assert!(ids.iter().all(|&id| id > 0), "id 0 保留给主密钥");
    }

    /// 回归测试：从未设置过期限的启用中 key（永不过期，activated_at 为 None），
    /// 编辑续期为 N 天后应立即激活（expires_at = now + N），而不是误判为待激活被清空
    #[test]
    fn test_update_duration_on_never_expiring_key_activates_immediately() {
        let dir = TempDirGuard::new();
        let mgr = ApiKeyManager::load(dir.keys_path()).unwrap();
        // create(name, expires_at, spending_limit, limit_unit, duration_days, bound) 全 None = 永不过期
        let key = create_key(&mgr, "k1");
        assert!(key.activated_at.is_none());
        assert!(key.duration_days.is_none());

        let before = Utc::now();
        let updated = mgr
            .update(
                key.id,
                None,
                None,
                None,
                None,
                None,
                None,
                Some(Some(7.0)),
                None,
            )
            .unwrap()
            .unwrap();
        let after = Utc::now();

        assert!(updated.activated_at.is_some(), "应立即激活而非回到待激活");
        assert!(updated.is_active(), "应为活跃状态");
        let expires = updated.expires_at.unwrap();
        let expected_lo = before + chrono::Duration::milliseconds((7.0 * 86_400_000.0) as i64);
        let expected_hi = after + chrono::Duration::milliseconds((7.0 * 86_400_000.0) as i64);
        assert!(expires >= expected_lo && expires <= expected_hi);
    }

    /// disabled 的永不过期 key 续期不应立即激活，避免禁用期间计时白跑
    #[test]
    fn test_update_duration_on_disabled_never_expiring_key_stays_pending() {
        let dir = TempDirGuard::new();
        let mgr = ApiKeyManager::load(dir.keys_path()).unwrap();
        let key = create_key(&mgr, "k1");
        // 先禁用
        let disabled = mgr
            .update(
                key.id,
                None,
                Some(false),
                None,
                None,
                None,
                None,
                None,
                None,
            )
            .unwrap()
            .unwrap();
        assert!(disabled.activated_at.is_none());

        let updated = mgr
            .update(
                key.id,
                None,
                None,
                None,
                None,
                None,
                None,
                Some(Some(7.0)),
                None,
            )
            .unwrap()
            .unwrap();

        assert_eq!(updated.duration_days, Some(7.0));
        assert!(
            updated.activated_at.is_none(),
            "disabled 的 key 不应被立即激活"
        );
        assert!(updated.expires_at.is_none());
        // 重新启用后仍是待激活态，首次使用时才计时
        assert!(!updated.is_active());
    }

    /// 待激活 key（duration_days 有值但未激活）续期仍应保持待激活语义
    #[test]
    fn test_update_duration_on_pending_key_stays_pending() {
        let dir = TempDirGuard::new();
        let mgr = ApiKeyManager::load(dir.keys_path()).unwrap();
        let key = mgr
            .create(
                "k1".to_string(),
                None,
                None,
                None,
                None,
                Some(3.0),
                None,
                true,
            )
            .unwrap();
        assert!(key.activated_at.is_none());

        let updated = mgr
            .update(
                key.id,
                None,
                None,
                None,
                None,
                None,
                None,
                Some(Some(7.0)),
                None,
            )
            .unwrap()
            .unwrap();
        assert!(
            updated.activated_at.is_none(),
            "待激活 key 续期后应保持待激活"
        );
        assert!(updated.expires_at.is_none());
        assert_eq!(updated.duration_days, Some(7.0));
    }
}

#[cfg(test)]
mod quota_window_tests {
    use super::*;

    fn temp_manager(name: &str) -> (ApiKeyManager, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("k2cc_quota_{}_{}", name, uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        (ApiKeyManager::load(dir.join("api_keys.json")).unwrap(), dir)
    }

    fn cleanup(dir: &Path) {
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 旧数据无 quotaWindow 字段时必须解析为 lifetime，不能因缺字段拒绝启动
    #[test]
    fn missing_quota_window_defaults_to_lifetime() {
        let json = serde_json::json!({
            "id": 3,
            "key": "sk-legacy",
            "name": "legacy",
            "createdAt": "2026-01-01T00:00:00Z",
            "limitUnit": "credits",
            "spendingLimit": 100.0
        });
        let key: ApiKey = serde_json::from_value(json).unwrap();
        assert_eq!(key.quota_window, QUOTA_WINDOW_LIFETIME);
        assert_eq!(key.spending_limit, Some(100.0));
    }

    /// 未知/大小写变体一律回退 lifetime，monthly 大小写不敏感
    #[test]
    fn quota_window_normalization() {
        assert_eq!(normalize_quota_window("monthly"), QUOTA_WINDOW_MONTHLY);
        assert_eq!(normalize_quota_window("MONTHLY"), QUOTA_WINDOW_MONTHLY);
        assert_eq!(normalize_quota_window("lifetime"), QUOTA_WINDOW_LIFETIME);
        assert_eq!(normalize_quota_window(""), QUOTA_WINDOW_LIFETIME);
        assert_eq!(normalize_quota_window("weekly"), QUOTA_WINDOW_LIFETIME);
    }

    /// 存量 Key 批量套用月度额度：幂等、只改命中前缀的 Key
    #[test]
    fn apply_monthly_quota_only_touches_matching_keys_and_is_idempotent() {
        let (mgr, dir) = temp_manager("apply");
        let auto = mgr
            .create(
                "sub2api-16-alice@agora.io".to_string(),
                None,
                None,
                None,
                None,
                None,
                None,
                true,
            )
            .unwrap();
        let manual = mgr
            .create(
                "claude".to_string(),
                None,
                None,
                None,
                None,
                None,
                None,
                true,
            )
            .unwrap();

        let changed = mgr
            .apply_monthly_quota(2000.0, |k| k.name.starts_with("sub2api-"))
            .unwrap();
        assert_eq!(changed, 1);

        let keys = mgr.list();
        let auto_now = keys.iter().find(|k| k.id == auto.id).unwrap();
        assert_eq!(auto_now.spending_limit, Some(2000.0));
        assert_eq!(auto_now.limit_unit, "credits");
        assert_eq!(auto_now.quota_window, QUOTA_WINDOW_MONTHLY);

        let manual_now = keys.iter().find(|k| k.id == manual.id).unwrap();
        assert_eq!(manual_now.spending_limit, None);
        assert_eq!(manual_now.quota_window, QUOTA_WINDOW_LIFETIME);

        // 第二次套用不产生变更（不重复写盘）
        assert_eq!(
            mgr.apply_monthly_quota(2000.0, |k| k.name.starts_with("sub2api-"))
                .unwrap(),
            0
        );
        cleanup(&dir);
    }

    /// 默认创建额度只作用于命中前缀且调用方未显式给额度的 Key
    #[test]
    fn create_applies_default_monthly_quota_by_prefix() {
        let (mgr, dir) = temp_manager("create_default");
        mgr.set_create_quota_default(Some(2000.0), "sub2api-");

        let auto = mgr
            .create(
                "sub2api-183-lupan@agora.io".to_string(),
                None,
                None,
                None,
                None,
                None,
                None,
                true,
            )
            .unwrap();
        assert_eq!(auto.spending_limit, Some(2000.0));
        assert_eq!(auto.limit_unit, "credits");
        assert_eq!(auto.quota_window, QUOTA_WINDOW_MONTHLY);

        let manual = mgr
            .create(
                "agent".to_string(),
                None,
                None,
                None,
                None,
                None,
                None,
                true,
            )
            .unwrap();
        assert_eq!(manual.spending_limit, None);
        assert_eq!(manual.quota_window, QUOTA_WINDOW_LIFETIME);

        // 显式额度优先于默认策略
        let explicit = mgr
            .create(
                "sub2api-9-explicit@agora.io".to_string(),
                None,
                Some(50.0),
                Some("credits".to_string()),
                None,
                None,
                None,
                true,
            )
            .unwrap();
        assert_eq!(explicit.spending_limit, Some(50.0));
        cleanup(&dir);
    }

    /// 管理员显式「不限额度」（allow_default_quota=false）时不得被默认策略改写
    #[test]
    fn explicit_unlimited_wins_over_default_quota() {
        let (mgr, dir) = temp_manager("explicit_unlimited");
        mgr.set_create_quota_default(Some(2000.0), "sub2api-");

        let key = mgr
            .create(
                "sub2api-16-bob@agora.io".to_string(),
                None,
                None,
                None,
                None,
                None,
                None,
                false,
            )
            .unwrap();
        assert_eq!(key.spending_limit, None);
        assert_eq!(key.quota_window, QUOTA_WINDOW_LIFETIME);
        cleanup(&dir);
    }

    /// 非正数额度拒绝写入，避免把额度错误地设成 0（等于立即封禁）
    #[test]
    fn apply_monthly_quota_rejects_non_positive_limit() {
        let (mgr, dir) = temp_manager("apply_invalid");
        assert!(mgr.apply_monthly_quota(0.0, |_| true).is_err());
        assert!(mgr.apply_monthly_quota(f64::NAN, |_| true).is_err());
        cleanup(&dir);
    }
}
