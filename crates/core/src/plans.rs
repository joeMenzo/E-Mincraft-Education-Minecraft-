//! Monthly subscription plans, PDF upload limits, and admin-managed Pro custom exceptions.
//!
//! This module is the single source of truth shared by:
//! - Backend upload enforcement (`emc-server`)
//! - In-browser standalone WASM enforcement (`emc-client` `local_backend`)
//! - Public pricing catalog & interactive plan selector UI (`/pricing`, `/api/plans`)

use chrono::{DateTime, Datelike, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const FREE_MONTHLY_PDF_LIMIT: u32 = 5;
pub const PLUS_MONTHLY_PRICE_USD: u32 = 3;
pub const PLUS_MONTHLY_PDF_LIMIT: u32 = 20;
pub const PRO_MONTHLY_PRICE_USD: u32 = 10;
pub const PRO_MONTHLY_PDF_LIMIT: u32 = 50;
pub const ULTRA_MONTHLY_PRICE_USD: u32 = 20;
pub const ULTRA_MONTHLY_PDF_LIMIT: u32 = 100;
pub const MAX_PRO_CUSTOM_EXCEPTION_LIMIT: u32 = 10_000;

/// Subscription plan tier (`free`, `plus`, `pro`, `ultra`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanTier {
    #[default]
    Free,
    Plus,
    Pro,
    Ultra,
}

impl PlanTier {
    pub const ALL: [PlanTier; 4] = [Self::Free, Self::Plus, Self::Pro, Self::Ultra];

    pub const PAID: [PlanTier; 3] = [Self::Plus, Self::Pro, Self::Ultra];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::Plus => "plus",
            Self::Pro => "pro",
            Self::Ultra => "ultra",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Free => "Free",
            Self::Plus => "Plus",
            Self::Pro => "Pro",
            Self::Ultra => "Ultra",
        }
    }

    pub const fn monthly_price_usd(self) -> u32 {
        match self {
            Self::Free => 0,
            Self::Plus => PLUS_MONTHLY_PRICE_USD,
            Self::Pro => PRO_MONTHLY_PRICE_USD,
            Self::Ultra => ULTRA_MONTHLY_PRICE_USD,
        }
    }

    pub const fn monthly_price_cents(self) -> u32 {
        self.monthly_price_usd() * 100
    }

    /// Published monthly PDF upload limit for this plan tier.
    pub const fn monthly_pdf_limit(self) -> u32 {
        match self {
            Self::Free => FREE_MONTHLY_PDF_LIMIT,
            Self::Plus => PLUS_MONTHLY_PDF_LIMIT,
            Self::Pro => PRO_MONTHLY_PDF_LIMIT,
            Self::Ultra => ULTRA_MONTHLY_PDF_LIMIT,
        }
    }

    /// Only selected Pro customers may be granted an explicit admin-managed custom exception.
    pub const fn supports_custom_exceptions(self) -> bool {
        matches!(self, Self::Pro)
    }

    /// Parses canonical tier ids (`free`, `plus`, `pro`, `ultra`) and maps legacy names safely.
    pub fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "free" => Some(Self::Free),
            "plus" | "scholar" => Some(Self::Plus),
            "pro" | "teacher" => Some(Self::Pro),
            "ultra" => Some(Self::Ultra),
            _ => None,
        }
    }

    pub fn spec(self) -> PlanSpec {
        let (tagline, features) = match self {
            Self::Free => (
                "Start exploring PDFs as playable voxel study worlds.",
                vec![
                    "Up to 5 PDF uploads per month".to_string(),
                    "Full 3D voxel world + 2D Expedition Map".to_string(),
                    "AI summaries, quizzes & Codex (English & Arabic)".to_string(),
                ],
            ),
            Self::Plus => (
                "Ideal for students turning weekly lectures and readings into worlds.",
                vec![
                    "Up to 20 PDF uploads per month".to_string(),
                    "100% full-document coverage & grounded quizzes".to_string(),
                    "Interactive Flash Cards, Explain Simpler & Librarian Q&A".to_string(),
                ],
            ),
            Self::Pro => (
                "Built for heavy exam prep, researchers, and educators.",
                vec![
                    "Up to 50 PDF files per month".to_string(),
                    "All Plus features + priority world forging".to_string(),
                    "Eligible for admin-managed custom upload exceptions".to_string(),
                ],
            ),
            Self::Ultra => (
                "Maximum monthly capacity for power learners and course libraries.",
                vec![
                    "Up to 100 PDF files per month".to_string(),
                    "All Pro features at highest published monthly quota".to_string(),
                    "Full Markdown/JSON exports & 30-day world recovery".to_string(),
                ],
            ),
        };

        PlanSpec {
            id: self,
            name: self.display_name().to_string(),
            monthly_price_usd: self.monthly_price_usd(),
            monthly_price_cents: self.monthly_price_cents(),
            billing_interval: "month".to_string(),
            price_display: format!("${}/month", self.monthly_price_usd()),
            monthly_pdf_limit: self.monthly_pdf_limit(),
            supports_custom_exceptions: self.supports_custom_exceptions(),
            tagline: tagline.to_string(),
            features,
        }
    }
}

/// Public specification of a monthly subscription plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanSpec {
    pub id: PlanTier,
    pub name: String,
    pub monthly_price_usd: u32,
    pub monthly_price_cents: u32,
    pub billing_interval: String,
    pub price_display: String,
    pub monthly_pdf_limit: u32,
    pub supports_custom_exceptions: bool,
    pub tagline: String,
    pub features: Vec<String>,
}

/// Public pricing catalog returned by `GET /api/plans`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlansCatalogResponse {
    pub currency: String,
    pub billing_interval: String,
    pub plans: Vec<PlanSpec>,
}

/// Explicit admin-managed custom PDF upload override for a selected Pro customer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProCustomExceptionDto {
    pub user_id: Uuid,
    pub custom_monthly_pdf_limit: u32,
    pub reason: String,
    pub granted_by: String,
    pub granted_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<DateTime<Utc>>,
}

impl ProCustomExceptionDto {
    /// Returns `true` when this exception is currently active at `now`.
    pub fn is_active_at(&self, now: DateTime<Utc>) -> bool {
        match self.expires_at {
            Some(exp) => exp > now,
            None => true,
        }
    }
}

/// Subscription lifecycle status verified from payment provider events.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubscriptionStatus {
    #[default]
    Free,
    PendingCheckout,
    Active,
    PastDue,
    Canceling,
    Canceled,
    Incomplete,
}

impl SubscriptionStatus {
    pub const fn display_label(self) -> &'static str {
        match self {
            Self::Free => "Free",
            Self::PendingCheckout => "Checkout Pending",
            Self::Active => "Active",
            Self::PastDue => "Payment Past Due",
            Self::Canceling => "Canceling at Period End",
            Self::Canceled => "Canceled",
            Self::Incomplete => "Incomplete",
        }
    }
}

/// Effective billing & monthly PDF upload entitlement for the authenticated user.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanEntitlementDto {
    pub user_id: Uuid,
    pub plan: PlanTier,
    pub plan_name: String,
    pub monthly_price_usd: u32,
    pub billing_interval: String,
    pub price_display: String,
    /// Published limit for the user's tier (never mutated by per-customer exceptions).
    pub published_monthly_pdf_limit: u32,
    /// Actual enforced limit for this user (reflects active Pro custom exception if granted).
    pub effective_monthly_pdf_limit: u32,
    pub uploads_used_this_month: u32,
    pub uploads_remaining: u32,
    pub period_start: DateTime<Utc>,
    pub period_resets_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_exception: Option<ProCustomExceptionDto>,
    #[serde(default)]
    pub subscription_status: SubscriptionStatus,
    #[serde(default)]
    pub cancel_at_period_end: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_period_end: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_checkout_plan: Option<PlanTier>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_payment_error: Option<String>,
    #[serde(default = "default_billing_provider")]
    pub billing_provider: String,
    #[serde(default)]
    pub checkout_configured: bool,
}

fn default_billing_provider() -> String {
    "stripe".to_string()
}

/// Request payload for `POST /api/billing/checkout-session`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateCheckoutSessionRequest {
    pub plan: PlanTier,
    #[serde(default)]
    pub success_url: Option<String>,
    #[serde(default)]
    pub cancel_url: Option<String>,
}

/// Response payload for `POST /api/billing/checkout-session`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckoutSessionResponse {
    pub provider: String,
    pub checkout_url: String,
    pub session_id: String,
    pub plan: PlanTier,
    pub test_mode: bool,
}

/// Request payload for `POST /api/billing/portal-session`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateBillingPortalRequest {
    #[serde(default)]
    pub return_url: Option<String>,
}

/// Response payload for `POST /api/billing/portal-session`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BillingPortalResponse {
    pub provider: String,
    pub portal_url: String,
}

/// Response payload for `POST /api/billing/webhooks/stripe`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StripeWebhookAck {
    pub received: bool,
    pub event_id: String,
    pub event_type: String,
    pub applied: bool,
}

/// Request payload for `PUT /api/billing/plan`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdatePlanRequest {
    pub plan: PlanTier,
}

/// Admin request payload for `PUT /api/admin/users/:user_id/pro-exception`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantProExceptionRequest {
    pub custom_monthly_pdf_limit: u32,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub granted_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<DateTime<Utc>>,
}

/// Admin response listing all explicit Pro custom exceptions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProExceptionListResponse {
    pub exceptions: Vec<ProCustomExceptionDto>,
}

/// Returns the canonical monthly plan catalog shared by API and UI.
pub fn plan_catalog() -> PlansCatalogResponse {
    PlansCatalogResponse {
        currency: "USD".to_string(),
        billing_interval: "month".to_string(),
        plans: PlanTier::ALL.into_iter().map(PlanTier::spec).collect(),
    }
}

/// Returns `[period_start, period_resets_at)` for the UTC calendar month containing `now`.
pub fn current_month_window(now: DateTime<Utc>) -> (DateTime<Utc>, DateTime<Utc>) {
    let start = Utc
        .with_ymd_and_hms(now.year(), now.month(), 1, 0, 0, 0)
        .single()
        .unwrap_or(now);
    let (next_year, next_month) = if now.month() == 12 {
        (now.year() + 1, 1)
    } else {
        (now.year(), now.month() + 1)
    };
    let end = Utc
        .with_ymd_and_hms(next_year, next_month, 1, 0, 0, 0)
        .single()
        .unwrap_or(now);
    (start, end)
}

/// Counts upload timestamps falling within the current UTC calendar month `[start, end)`.
pub fn count_uploads_in_current_month(timestamps: &[DateTime<Utc>], now: DateTime<Utc>) -> u32 {
    let (start, end) = current_month_window(now);
    timestamps
        .iter()
        .filter(|ts| **ts >= start && **ts < end)
        .count() as u32
}

/// Resolves a user's effective monthly PDF entitlement from their plan tier, current-month usage,
/// and any explicit admin-managed Pro custom exception.
///
/// Guarantees:
/// - Published plan limits never change for everyone.
/// - Custom exceptions ONLY take effect when `plan == PlanTier::Pro` and the exception is active.
pub fn resolve_entitlement(
    user_id: Uuid,
    plan: PlanTier,
    uploads_used_this_month: u32,
    exception: Option<&ProCustomExceptionDto>,
    now: DateTime<Utc>,
) -> PlanEntitlementDto {
    let (period_start, period_resets_at) = current_month_window(now);
    let published = plan.monthly_pdf_limit();

    let active_exception = if plan.supports_custom_exceptions() {
        exception
            .filter(|ex| {
                ex.user_id == user_id
                    && ex.custom_monthly_pdf_limit > published
                    && ex.is_active_at(now)
            })
            .cloned()
    } else {
        None
    };

    let effective = active_exception
        .as_ref()
        .map(|ex| ex.custom_monthly_pdf_limit)
        .unwrap_or(published);

    PlanEntitlementDto {
        user_id,
        plan,
        plan_name: plan.display_name().to_string(),
        monthly_price_usd: plan.monthly_price_usd(),
        billing_interval: "month".to_string(),
        price_display: format!("${}/month", plan.monthly_price_usd()),
        published_monthly_pdf_limit: published,
        effective_monthly_pdf_limit: effective,
        uploads_used_this_month,
        uploads_remaining: effective.saturating_sub(uploads_used_this_month),
        period_start,
        period_resets_at,
        custom_exception: active_exception,
        subscription_status: if plan == PlanTier::Free {
            SubscriptionStatus::Free
        } else {
            SubscriptionStatus::Active
        },
        cancel_at_period_end: false,
        current_period_end: None,
        pending_checkout_plan: None,
        last_payment_error: None,
        billing_provider: "stripe".to_string(),
        checkout_configured: false,
    }
}

/// Validates an admin request to grant a custom Pro PDF upload exception.
pub fn validate_pro_exception_request(
    target_plan: PlanTier,
    req: &GrantProExceptionRequest,
    now: DateTime<Utc>,
) -> Result<(), String> {
    if !target_plan.supports_custom_exceptions() {
        return Err(format!(
            "Custom upload exceptions are only available for Pro customers (current plan: {}).",
            target_plan.display_name()
        ));
    }
    let published = PlanTier::Pro.monthly_pdf_limit();
    if req.custom_monthly_pdf_limit <= published {
        return Err(format!(
            "Custom Pro monthly PDF limit must be greater than the published Pro limit ({published})."
        ));
    }
    if req.custom_monthly_pdf_limit > MAX_PRO_CUSTOM_EXCEPTION_LIMIT {
        return Err(format!(
            "Custom Pro monthly PDF limit cannot exceed {MAX_PRO_CUSTOM_EXCEPTION_LIMIT}."
        ));
    }
    if req.reason.trim().len() < 4 {
        return Err("An explicit audit reason (at least 4 characters) is required.".to_string());
    }
    if let Some(exp) = req.expires_at {
        if exp <= now {
            return Err("Exception expiration timestamp must be in the future.".to_string());
        }
    }
    Ok(())
}
