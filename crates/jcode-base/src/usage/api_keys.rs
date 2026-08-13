//! API-key usage reporting for `/usage`.
//!
//! OAuth subscriptions expose rich usage endpoints, but plain API keys mostly
//! do not, so this module gathers the best available picture per key:
//!   - Key validity (cheap, free endpoint probes such as `GET /v1/models`).
//!   - Real balance / spend APIs where they exist (DeepSeek, Moonshot,
//!     Anthropic/OpenAI admin cost reports when an admin key is configured).
//!   - Locally tracked spend from [`crate::provider_activity`] (jcode prices
//!     every API-key call it makes, so this is a per-machine estimate).
//!   - Last-used recency from the activity ledger.

use super::*;
use crate::provider_activity;

const HTTP_TIMEOUT: Duration = Duration::from_secs(10);

fn configured_key(env_key: &str, env_file: &str) -> Option<String> {
    crate::provider_catalog::load_api_key_from_env_or_config(env_key, env_file)
}

/// Append locally tracked spend ("$ today / month / all-time") when present.
fn push_local_spend(extra_info: &mut Vec<(String, String)>, source_key: &str) {
    if let Some(spend) = provider_activity::spend_snapshot(source_key) {
        extra_info.push((
            "Local spend (this machine)".to_string(),
            format!(
                "${:.2} today · ${:.2} this month · ${:.2} all-time",
                spend.day_usd, spend.month_usd, spend.all_time_usd
            ),
        ));
    }
}

fn key_status_from_response(status: reqwest::StatusCode) -> String {
    if status.is_success() {
        "valid".to_string()
    } else if status.as_u16() == 401 || status.as_u16() == 403 {
        format!("invalid or unauthorized ({})", status.as_u16())
    } else if status.as_u16() == 429 {
        "rate limited (429)".to_string()
    } else {
        format!("check failed ({})", status.as_u16())
    }
}

/// Free `GET {base}/models` probe used for OpenAI-compatible profiles that do
/// not expose a balance API. Returns a human-readable key status.
async fn probe_openai_compatible_key(api_base: &str, api_key: &str) -> String {
    let base = api_base.trim_end_matches('/');
    if base.is_empty() {
        return "configured (no endpoint to probe)".to_string();
    }
    let client = crate::provider::shared_http_client();
    let response = client
        .get(format!("{}/models", base))
        .header("Authorization", format!("Bearer {}", api_key))
        .header("Accept", "application/json")
        .timeout(HTTP_TIMEOUT)
        .send()
        .await;
    match response {
        Ok(response) => key_status_from_response(response.status()),
        Err(e) => format!("check failed ({})", e),
    }
}

fn month_start_utc() -> chrono::DateTime<chrono::Utc> {
    use chrono::Datelike;
    let now = chrono::Utc::now();
    now.date_naive()
        .with_day(1)
        .and_then(|d: chrono::NaiveDate| d.and_hms_opt(0, 0, 0))
        .map(|naive: chrono::NaiveDateTime| naive.and_utc())
        .unwrap_or(now)
}

/// Enqueue one task per configured API key worth reporting on. Returns the
/// number of tasks spawned.
pub(super) fn enqueue_api_key_usage_tasks(
    tasks: &mut tokio::task::JoinSet<Option<ProviderUsage>>,
) -> usize {
    let mut total = 0usize;

    if configured_key("ANTHROPIC_API_KEY", "anthropic.env").is_some() {
        tasks.spawn(async { Some(fetch_anthropic_api_key_report().await) });
        total += 1;
    }

    if configured_key("OPENAI_API_KEY", "openai.env").is_some() {
        tasks.spawn(async { Some(fetch_openai_api_key_report().await) });
        total += 1;
    }

    for profile in crate::provider_catalog::openai_compatible_profiles() {
        if !profile.requires_api_key
            || configured_key(profile.api_key_env, profile.env_file).is_none()
        {
            continue;
        }

        let source_key = format!("openai-compatible:{}", profile.id);
        let has_balance_api = matches!(profile.id, "deepseek" | "moonshotai" | "synthetic");
        // Only surface profiles jcode has actually used (or that expose a real
        // balance API); listing every configured-but-idle key is noise.
        let used_before = provider_activity::last_used_unix_secs(&source_key).is_some()
            || provider_activity::spend_snapshot(&source_key).is_some();
        if !has_balance_api && !used_before {
            continue;
        }

        let profile = *profile;
        tasks.spawn(async move { Some(fetch_compatible_profile_report(profile).await) });
        total += 1;
    }

    total
}

async fn fetch_anthropic_api_key_report() -> ProviderUsage {
    let source_key = "claude:api-key";
    let display_name = "Anthropic API key".to_string();
    let mut extra_info = Vec::new();

    if let Some(api_key) = configured_key("ANTHROPIC_API_KEY", "anthropic.env") {
        let client = crate::provider::shared_http_client();
        let response = client
            .get("https://api.anthropic.com/v1/models?limit=1")
            .header("x-api-key", &api_key)
            .header("anthropic-version", "2023-06-01")
            .timeout(HTTP_TIMEOUT)
            .send()
            .await;
        let status = match response {
            Ok(response) => key_status_from_response(response.status()),
            Err(e) => format!("check failed ({})", e),
        };
        extra_info.push(("Key status".to_string(), status));

        if let Some(admin_key) = configured_key("ANTHROPIC_ADMIN_API_KEY", "anthropic.env")
            && let Some(cost) = fetch_anthropic_org_cost(&admin_key).await
        {
            extra_info.push((
                "Org cost this month (admin API)".to_string(),
                format!("${:.2}", cost),
            ));
        }
    }

    push_local_spend(&mut extra_info, source_key);

    let mut report = ProviderUsage {
        provider_name: display_name,
        extra_info,
        ..Default::default()
    };
    attach_activity(&mut report, source_key);
    report
}

async fn fetch_openai_api_key_report() -> ProviderUsage {
    let source_key = "openai:api-key";
    let display_name = "OpenAI API key".to_string();
    let mut extra_info = Vec::new();

    if let Some(api_key) = configured_key("OPENAI_API_KEY", "openai.env") {
        let client = crate::provider::shared_http_client();
        let response = client
            .get("https://api.openai.com/v1/models")
            .header("Authorization", format!("Bearer {}", api_key))
            .timeout(HTTP_TIMEOUT)
            .send()
            .await;
        let status = match response {
            Ok(response) => key_status_from_response(response.status()),
            Err(e) => format!("check failed ({})", e),
        };
        extra_info.push(("Key status".to_string(), status));

        if let Some(admin_key) = configured_key("OPENAI_ADMIN_API_KEY", "openai.env")
            && let Some(cost) = fetch_openai_org_cost(&admin_key).await
        {
            extra_info.push((
                "Org cost this month (admin API)".to_string(),
                format!("${:.2}", cost),
            ));
        }
    }

    push_local_spend(&mut extra_info, source_key);

    let mut report = ProviderUsage {
        provider_name: display_name,
        extra_info,
        ..Default::default()
    };
    attach_activity(&mut report, source_key);
    report
}

async fn fetch_compatible_profile_report(
    profile: crate::provider_catalog::OpenAiCompatibleProfile,
) -> ProviderUsage {
    let source_key = format!("openai-compatible:{}", profile.id);
    let mut extra_info = Vec::new();

    match profile.id {
        "deepseek" => {
            if let Some(api_key) = configured_key(profile.api_key_env, profile.env_file) {
                match fetch_deepseek_balance(&api_key).await {
                    Ok(lines) => extra_info.extend(lines),
                    Err(e) => {
                        extra_info.push(("Balance".to_string(), format!("unavailable ({})", e)))
                    }
                }
            }
        }
        "moonshotai" => {
            if let Some(api_key) = configured_key(profile.api_key_env, profile.env_file) {
                let resolved = crate::provider_catalog::resolve_openai_compatible_profile(profile);
                match fetch_moonshot_balance(&api_key, &resolved.api_base).await {
                    Ok(lines) => extra_info.extend(lines),
                    Err(e) => {
                        extra_info.push(("Balance".to_string(), format!("unavailable ({})", e)))
                    }
                }
            }
        }
        "synthetic" => {
            if let Some(api_key) = configured_key(profile.api_key_env, profile.env_file) {
                match fetch_synthetic_quota(&api_key).await {
                    Ok(limits) => {
                        extra_info.push(("Key status".to_string(), "valid".to_string()));
                        let mut report = ProviderUsage {
                            provider_name: format!("{} (API key)", profile.display_name),
                            limits,
                            extra_info,
                            ..Default::default()
                        };
                        push_local_spend(&mut report.extra_info, &source_key);
                        attach_activity(&mut report, &source_key);
                        return report;
                    }
                    Err(error) => {
                        extra_info.push(("Quota".to_string(), format!("unavailable ({})", error)))
                    }
                }
            }
        }
        _ => {
            // No provider-specific balance API: do a free `GET /models` probe
            // against the profile's own endpoint so the key status is real
            // rather than just "configured".
            if let Some(api_key) = configured_key(profile.api_key_env, profile.env_file) {
                let resolved = crate::provider_catalog::resolve_openai_compatible_profile(profile);
                let status = probe_openai_compatible_key(&resolved.api_base, &api_key).await;
                extra_info.push(("Key status".to_string(), status));
            }
        }
    }

    push_local_spend(&mut extra_info, &source_key);

    let mut report = ProviderUsage {
        provider_name: format!("{} (API key)", profile.display_name),
        extra_info,
        ..Default::default()
    };
    attach_activity(&mut report, &source_key);
    report
}

pub(super) async fn fetch_synthetic_api_key_report() -> Option<ProviderUsage> {
    let profile = crate::provider_catalog::openai_compatible_profile_by_id("synthetic")?;
    configured_key(profile.api_key_env, profile.env_file)?;

    Some(fetch_compatible_profile_report(profile).await)
}

async fn fetch_synthetic_quota(api_key: &str) -> Result<Vec<UsageLimit>> {
    let response = crate::provider::shared_http_client()
        .get("https://api.synthetic.new/v2/quotas")
        .header("Authorization", format!("Bearer {api_key}"))
        .header("Accept", "application/json")
        .timeout(HTTP_TIMEOUT)
        .send()
        .await
        .context("quota request failed")?;

    if !response.status().is_success() {
        anyhow::bail!("HTTP {}", response.status());
    }

    let body = response.text().await.context("invalid quota response")?;
    parse_synthetic_quota_response(&body)
}

fn parse_synthetic_quota_response(raw_body: &str) -> Result<Vec<UsageLimit>> {
    let body: serde_json::Value =
        serde_json::from_str(raw_body).context("invalid quota response")?;
    let mut limits = Vec::new();
    collect_synthetic_known_quota_limits(&body, &mut limits);
    collect_synthetic_quota_limits(&body, None, &mut limits);
    dedupe_synthetic_quota_limits(&mut limits);
    limits.sort_by_key(|limit| synthetic_quota_sort_key(&limit.name));

    if limits.is_empty() {
        anyhow::bail!("quota response has no positive usage limits");
    }

    Ok(limits)
}

fn collect_synthetic_known_quota_limits(value: &serde_json::Value, limits: &mut Vec<UsageLimit>) {
    let Some(object) = value.as_object() else {
        return;
    };

    if let Some(rolling) = object
        .get("rollingFiveHourLimit")
        .and_then(|value| value.as_object())
        && let (Some(remaining), Some(max)) = (
            synthetic_number_field(rolling, &["remaining"]),
            synthetic_number_field(rolling, &["max", "limit"]),
        )
        && max.is_finite()
        && max > 0.0
    {
        limits.push(UsageLimit {
            name: "Requests".to_string(),
            usage_percent: usage_percent_from_used_limit((max - remaining).max(0.0), max),
            resets_at: synthetic_string_field(
                rolling,
                &["nextTickAt", "resetsAt", "renewsAt", "resetAt"],
            ),
        });
    }

    if let Some(weekly) = object
        .get("weeklyTokenLimit")
        .and_then(|value| value.as_object())
        && let Some(percent_remaining) =
            synthetic_number_field(weekly, &["percentRemaining", "remainingPercent"])
    {
        limits.push(UsageLimit {
            name: "Weekly".to_string(),
            usage_percent: (100.0 - percent_remaining).clamp(0.0, 100.0) as f32,
            resets_at: synthetic_string_field(
                weekly,
                &["nextRegenAt", "renewsAt", "resetsAt", "resetAt"],
            ),
        });
    }
}

fn collect_synthetic_quota_limits(
    value: &serde_json::Value,
    key_hint: Option<&str>,
    limits: &mut Vec<UsageLimit>,
) {
    let Some(object) = value.as_object() else {
        return;
    };

    if let (Some(used), Some(limit)) = (
        synthetic_number_field(
            object,
            &[
                "requests",
                "used",
                "usage",
                "count",
                "requestCount",
                "usedRequests",
            ],
        ),
        synthetic_number_field(
            object,
            &[
                "limit",
                "max",
                "quota",
                "total",
                "requestLimit",
                "maxRequests",
            ],
        ),
    ) && limit.is_finite()
        && limit > 0.0
    {
        limits.push(UsageLimit {
            name: synthetic_quota_limit_name(key_hint, object),
            usage_percent: usage_percent_from_used_limit(used, limit),
            resets_at: synthetic_string_field(
                object,
                &[
                    "renewsAt",
                    "resetsAt",
                    "resetAt",
                    "reset_at",
                    "periodEnd",
                    "period_end",
                    "expiresAt",
                ],
            ),
        });
    }

    for (key, child) in object {
        collect_synthetic_quota_limits(child, Some(key), limits);
    }
}

fn synthetic_number_field(
    object: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
) -> Option<f64> {
    for key in keys {
        let Some(value) = object.get(*key) else {
            continue;
        };
        if let Some(number) = value.as_f64() {
            return Some(number);
        }
        if let Some(text) = value.as_str()
            && let Ok(number) = text.parse::<f64>()
        {
            return Some(number);
        }
    }
    None
}

fn synthetic_string_field(
    object: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
) -> Option<String> {
    keys.iter()
        .find_map(|key| object.get(*key).and_then(|value| value.as_str()))
        .map(ToString::to_string)
}

fn synthetic_quota_limit_name(
    key_hint: Option<&str>,
    object: &serde_json::Map<String, serde_json::Value>,
) -> String {
    if let Some(label) = synthetic_string_field(object, &["name", "label", "metric"]) {
        return synthetic_quota_display_name(&label);
    }
    synthetic_quota_display_name(key_hint.unwrap_or("requests"))
}

fn synthetic_quota_display_name(raw: &str) -> String {
    let normalized = raw.trim().replace(['_', '-'], " ").to_ascii_lowercase();
    if normalized.contains("week") {
        "Weekly".to_string()
    } else if normalized.contains("request") || normalized.contains("subscription") {
        "Requests".to_string()
    } else {
        title_case_words(&normalized)
    }
}

fn title_case_words(value: &str) -> String {
    let title = value
        .split_whitespace()
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    if title.is_empty() {
        "Requests".to_string()
    } else {
        title
    }
}

fn synthetic_quota_sort_key(name: &str) -> usize {
    match name {
        "Requests" => 0,
        "Weekly" => 1,
        _ => 2,
    }
}

fn dedupe_synthetic_quota_limits(limits: &mut Vec<UsageLimit>) {
    let mut seen = std::collections::BTreeSet::new();
    limits.retain(|limit| seen.insert(limit.name.clone()));
}

#[cfg(test)]
mod tests {
    use super::parse_synthetic_quota_response;

    #[test]
    fn synthetic_quota_maps_requests_to_subscription_usage() {
        let limits = parse_synthetic_quota_response(
            r#"{"subscription":{"limit":135,"requests":27,"renewsAt":"2026-09-21T14:36:14.288Z"}}"#,
        )
        .expect("quota response should parse");

        assert_eq!(limits.len(), 1);
        assert_eq!(limits[0].name, "Requests");
        assert!((limits[0].usage_percent - 20.0).abs() < f32::EPSILON);
        assert_eq!(
            limits[0].resets_at.as_deref(),
            Some("2026-09-21T14:36:14.288Z")
        );
    }

    #[test]
    fn synthetic_quota_maps_request_and_weekly_usage_metrics() {
        let limits = parse_synthetic_quota_response(
            r#"{
                "usage": {
                    "requests": {"limit": 100, "used": 25, "resetsAt": "2026-08-14T00:00:00Z"},
                    "weekly": {"limit": "1000", "requests": "400", "renewsAt": "2026-08-20T00:00:00Z"}
                }
            }"#,
        )
        .expect("quota response should parse");

        assert_eq!(limits.len(), 2);
        assert_eq!(limits[0].name, "Requests");
        assert!((limits[0].usage_percent - 25.0).abs() < f32::EPSILON);
        assert_eq!(limits[1].name, "Weekly");
        assert!((limits[1].usage_percent - 40.0).abs() < f32::EPSILON);
    }

    #[test]
    fn synthetic_quota_maps_rolling_requests_and_weekly_remaining_metrics() {
        let limits = parse_synthetic_quota_response(
            r#"{
                "subscription": {
                    "limit": 600,
                    "requests": 0,
                    "renewsAt": "2026-04-30T20:18:54.144Z"
                },
                "weeklyTokenLimit": {
                    "nextRegenAt": "2026-03-30T16:20:39.000Z",
                    "percentRemaining": 63
                },
                "rollingFiveHourLimit": {
                    "nextTickAt": "2026-03-30T15:30:29.000Z",
                    "remaining": 450,
                    "max": 600,
                    "limited": false
                }
            }"#,
        )
        .expect("quota response should parse");

        assert_eq!(limits.len(), 2);
        assert_eq!(limits[0].name, "Requests");
        assert!((limits[0].usage_percent - 25.0).abs() < f32::EPSILON);
        assert_eq!(
            limits[0].resets_at.as_deref(),
            Some("2026-03-30T15:30:29.000Z")
        );
        assert_eq!(limits[1].name, "Weekly");
        assert!((limits[1].usage_percent - 37.0).abs() < f32::EPSILON);
        assert_eq!(
            limits[1].resets_at.as_deref(),
            Some("2026-03-30T16:20:39.000Z")
        );
    }

    #[test]
    fn synthetic_quota_rejects_missing_positive_limit() {
        let error = parse_synthetic_quota_response(
            r#"{"subscription":{"limit":0,"requests":0,"renewsAt":null}}"#,
        )
        .expect_err("zero quota limits are not usable");

        assert!(error.to_string().contains("positive usage limits"));
    }
}

/// DeepSeek exposes a real balance endpoint for plain API keys.
async fn fetch_deepseek_balance(api_key: &str) -> Result<Vec<(String, String)>> {
    let client = crate::provider::shared_http_client();
    let response = client
        .get("https://api.deepseek.com/user/balance")
        .header("Authorization", format!("Bearer {}", api_key))
        .header("Accept", "application/json")
        .timeout(HTTP_TIMEOUT)
        .send()
        .await
        .context("balance request failed")?;
    if !response.status().is_success() {
        anyhow::bail!("HTTP {}", response.status());
    }
    let json: serde_json::Value = response.json().await.context("invalid balance response")?;

    let mut lines = Vec::new();
    if let Some(available) = json.get("is_available").and_then(|v| v.as_bool()) {
        lines.push((
            "Key status".to_string(),
            if available {
                "valid (balance available)".to_string()
            } else {
                "balance exhausted".to_string()
            },
        ));
    }
    if let Some(infos) = json.get("balance_infos").and_then(|v| v.as_array()) {
        for info in infos {
            let currency = info.get("currency").and_then(|v| v.as_str()).unwrap_or("?");
            let total = info
                .get("total_balance")
                .and_then(|v| v.as_str())
                .unwrap_or("?");
            let mut detail = format!("{} {}", total, currency);
            let topped_up = info.get("topped_up_balance").and_then(|v| v.as_str());
            let granted = info.get("granted_balance").and_then(|v| v.as_str());
            if let (Some(topped_up), Some(granted)) = (topped_up, granted) {
                detail.push_str(&format!(" ({} paid + {} granted)", topped_up, granted));
            }
            lines.push(("Balance".to_string(), detail));
        }
    }
    if lines.is_empty() {
        anyhow::bail!("no balance info in response");
    }
    Ok(lines)
}

/// Moonshot exposes `GET /v1/users/me/balance` for plain API keys.
async fn fetch_moonshot_balance(api_key: &str, api_base: &str) -> Result<Vec<(String, String)>> {
    let base = api_base.trim_end_matches('/');
    let currency = if base.contains("moonshot.cn") {
        "CNY"
    } else {
        "USD"
    };
    let client = crate::provider::shared_http_client();
    let response = client
        .get(format!("{}/users/me/balance", base))
        .header("Authorization", format!("Bearer {}", api_key))
        .header("Accept", "application/json")
        .timeout(HTTP_TIMEOUT)
        .send()
        .await
        .context("balance request failed")?;
    if !response.status().is_success() {
        anyhow::bail!("HTTP {}", response.status());
    }
    let json: serde_json::Value = response.json().await.context("invalid balance response")?;
    let data = json
        .get("data")
        .ok_or_else(|| anyhow::anyhow!("no balance data in response"))?;

    let mut lines = Vec::new();
    if let Some(available) = data.get("available_balance").and_then(|v| v.as_f64()) {
        lines.push((
            "Balance".to_string(),
            format!("{:.2} {} available", available, currency),
        ));
        lines.push((
            "Key status".to_string(),
            if available > 0.0 {
                "valid (balance available)".to_string()
            } else {
                "balance exhausted".to_string()
            },
        ));
    }
    if let (Some(cash), Some(voucher)) = (
        data.get("cash_balance").and_then(|v| v.as_f64()),
        data.get("voucher_balance").and_then(|v| v.as_f64()),
    ) {
        lines.push((
            "Balance breakdown".to_string(),
            format!("{:.2} cash + {:.2} voucher {}", cash, voucher, currency),
        ));
    }
    if lines.is_empty() {
        anyhow::bail!("no balance fields in response");
    }
    Ok(lines)
}

/// Anthropic org-wide cost for the current month. Requires an *admin* API key
/// (`sk-ant-admin...`); regular keys cannot read cost reports.
async fn fetch_anthropic_org_cost(admin_key: &str) -> Option<f64> {
    let starting_at = month_start_utc().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let client = crate::provider::shared_http_client();
    let response = client
        .get(format!(
            "https://api.anthropic.com/v1/organizations/cost_report?starting_at={}&limit=31",
            starting_at
        ))
        .header("x-api-key", admin_key)
        .header("anthropic-version", "2023-06-01")
        .timeout(HTTP_TIMEOUT)
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let json: serde_json::Value = response.json().await.ok()?;
    let mut total = 0.0_f64;
    let mut saw_any = false;
    for bucket in json.get("data")?.as_array()? {
        let Some(results) = bucket.get("results").and_then(|v| v.as_array()) else {
            continue;
        };
        for result in results {
            let amount = result.get("amount");
            let value = amount
                .and_then(|v| v.as_f64())
                .or_else(|| amount.and_then(|v| v.as_str()).and_then(|s| s.parse().ok()));
            if let Some(value) = value {
                total += value;
                saw_any = true;
            }
        }
    }
    saw_any.then_some(total)
}

/// OpenAI org-wide cost for the current month. Requires an admin API key.
async fn fetch_openai_org_cost(admin_key: &str) -> Option<f64> {
    let start_time = month_start_utc().timestamp();
    let client = crate::provider::shared_http_client();
    let response = client
        .get(format!(
            "https://api.openai.com/v1/organization/costs?start_time={}&limit=31",
            start_time
        ))
        .header("Authorization", format!("Bearer {}", admin_key))
        .timeout(HTTP_TIMEOUT)
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let json: serde_json::Value = response.json().await.ok()?;
    let mut total = 0.0_f64;
    let mut saw_any = false;
    for bucket in json.get("data")?.as_array()? {
        let Some(results) = bucket.get("results").and_then(|v| v.as_array()) else {
            continue;
        };
        for result in results {
            if let Some(value) = result
                .get("amount")
                .and_then(|amount| amount.get("value"))
                .and_then(|v| v.as_f64())
            {
                total += value;
                saw_any = true;
            }
        }
    }
    saw_any.then_some(total)
}
