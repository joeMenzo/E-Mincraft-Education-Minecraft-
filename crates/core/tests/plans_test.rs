use chrono::{Duration, TimeZone, Utc};
use emc_core::plans::{
    count_uploads_in_current_month, plan_catalog, resolve_entitlement,
    validate_pro_exception_request, GrantProExceptionRequest, PlanTier, ProCustomExceptionDto,
    FREE_MONTHLY_PDF_LIMIT, PLUS_MONTHLY_PDF_LIMIT, PLUS_MONTHLY_PRICE_USD, PRO_MONTHLY_PDF_LIMIT,
    PRO_MONTHLY_PRICE_USD, ULTRA_MONTHLY_PDF_LIMIT, ULTRA_MONTHLY_PRICE_USD,
};
use uuid::Uuid;

#[test]
fn catalog_matches_published_monthly_prices_and_limits() {
    let catalog = plan_catalog();
    assert_eq!(catalog.currency, "USD");
    assert_eq!(catalog.billing_interval, "month");
    assert_eq!(catalog.plans.len(), 4);

    let free = catalog
        .plans
        .iter()
        .find(|p| p.id == PlanTier::Free)
        .unwrap();
    assert_eq!(free.monthly_price_usd, 0);
    assert_eq!(free.monthly_pdf_limit, FREE_MONTHLY_PDF_LIMIT);
    assert!(!free.supports_custom_exceptions);

    let plus = catalog
        .plans
        .iter()
        .find(|p| p.id == PlanTier::Plus)
        .unwrap();
    assert_eq!(plus.monthly_price_usd, 3);
    assert_eq!(plus.monthly_price_usd, PLUS_MONTHLY_PRICE_USD);
    assert_eq!(plus.price_display, "$3/month");
    assert_eq!(plus.monthly_pdf_limit, 20);
    assert_eq!(plus.monthly_pdf_limit, PLUS_MONTHLY_PDF_LIMIT);
    assert!(!plus.supports_custom_exceptions);

    let pro = catalog
        .plans
        .iter()
        .find(|p| p.id == PlanTier::Pro)
        .unwrap();
    assert_eq!(pro.monthly_price_usd, 10);
    assert_eq!(pro.monthly_price_usd, PRO_MONTHLY_PRICE_USD);
    assert_eq!(pro.price_display, "$10/month");
    assert_eq!(pro.monthly_pdf_limit, 50);
    assert_eq!(pro.monthly_pdf_limit, PRO_MONTHLY_PDF_LIMIT);
    assert!(pro.supports_custom_exceptions);

    let ultra = catalog
        .plans
        .iter()
        .find(|p| p.id == PlanTier::Ultra)
        .unwrap();
    assert_eq!(ultra.monthly_price_usd, 20);
    assert_eq!(ultra.monthly_price_usd, ULTRA_MONTHLY_PRICE_USD);
    assert_eq!(ultra.price_display, "$20/month");
    assert_eq!(ultra.monthly_pdf_limit, 100);
    assert_eq!(ultra.monthly_pdf_limit, ULTRA_MONTHLY_PDF_LIMIT);
    assert!(!ultra.supports_custom_exceptions);
}

#[test]
fn pro_custom_exception_applies_only_to_selected_pro_customer_and_not_globally() {
    let now = Utc.with_ymd_and_hms(2026, 12, 5, 12, 0, 0).unwrap();
    let pro_customer = Uuid::new_v4();
    let other_pro_customer = Uuid::new_v4();

    let ex = ProCustomExceptionDto {
        user_id: pro_customer,
        custom_monthly_pdf_limit: 120,
        reason: "University pilot program override".to_string(),
        granted_by: "ops-admin".to_string(),
        granted_at: now - Duration::hours(1),
        expires_at: Some(now + Duration::days(30)),
    };

    // Selected Pro customer gets 120 while published Pro limit remains 50
    let selected = resolve_entitlement(pro_customer, PlanTier::Pro, 52, Some(&ex), now);
    assert_eq!(selected.published_monthly_pdf_limit, 50);
    assert_eq!(selected.effective_monthly_pdf_limit, 120);
    assert_eq!(selected.uploads_remaining, 68);
    assert!(selected.custom_exception.is_some());

    // Another Pro customer is completely unaffected
    let standard_pro = resolve_entitlement(other_pro_customer, PlanTier::Pro, 10, Some(&ex), now);
    assert_eq!(standard_pro.published_monthly_pdf_limit, 50);
    assert_eq!(standard_pro.effective_monthly_pdf_limit, 50);
    assert!(standard_pro.custom_exception.is_none());

    // If the user switches off Pro (e.g. to Plus), the exception no longer applies
    let downgraded = resolve_entitlement(pro_customer, PlanTier::Plus, 10, Some(&ex), now);
    assert_eq!(downgraded.published_monthly_pdf_limit, 20);
    assert_eq!(downgraded.effective_monthly_pdf_limit, 20);
    assert!(downgraded.custom_exception.is_none());

    // Once expired, reverts to published Pro 50-file limit
    let expired = resolve_entitlement(
        pro_customer,
        PlanTier::Pro,
        10,
        Some(&ex),
        now + Duration::days(31),
    );
    assert_eq!(expired.effective_monthly_pdf_limit, 50);
    assert!(expired.custom_exception.is_none());
}

#[test]
fn validate_pro_exception_rejects_non_pro_and_invalid_limits() {
    let now = Utc.with_ymd_and_hms(2026, 12, 5, 12, 0, 0).unwrap();
    let valid_req = GrantProExceptionRequest {
        custom_monthly_pdf_limit: 85,
        reason: "Enterprise classroom expansion".to_string(),
        granted_by: Some("admin".to_string()),
        expires_at: Some(now + Duration::days(60)),
    };
    assert!(validate_pro_exception_request(PlanTier::Pro, &valid_req, now).is_ok());
    assert!(validate_pro_exception_request(PlanTier::Plus, &valid_req, now).is_err());
    assert!(validate_pro_exception_request(PlanTier::Ultra, &valid_req, now).is_err());
    assert!(validate_pro_exception_request(PlanTier::Free, &valid_req, now).is_err());

    let too_low = GrantProExceptionRequest {
        custom_monthly_pdf_limit: 50,
        ..valid_req.clone()
    };
    assert!(validate_pro_exception_request(PlanTier::Pro, &too_low, now).is_err());

    let blank_reason = GrantProExceptionRequest {
        reason: "   ".to_string(),
        ..valid_req
    };
    assert!(validate_pro_exception_request(PlanTier::Pro, &blank_reason, now).is_err());
}

#[test]
fn current_month_upload_counter_ignores_previous_month() {
    let now = Utc.with_ymd_and_hms(2026, 12, 5, 18, 0, 0).unwrap();
    let stamps = vec![
        Utc.with_ymd_and_hms(2026, 11, 30, 23, 59, 59).unwrap(),
        Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap(),
        Utc.with_ymd_and_hms(2026, 12, 5, 10, 0, 0).unwrap(),
    ];
    assert_eq!(count_uploads_in_current_month(&stamps, now), 2);
}
