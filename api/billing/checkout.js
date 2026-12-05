// Stateless Vercel Serverless Function for Stripe Hosted Checkout (Test & Live mode).
// Uses STRIPE_SECRET_KEY (and optional STRIPE_PRICE_PLUS / STRIPE_PRICE_PRO / STRIPE_PRICE_ULTRA)
// from Vercel Environment Variables. Zero npm dependencies (Node 20+ fetch).
// Never stores card details and never activates paid plans on client clicks alone.

const PLAN_SPECS = {
  plus: {
    name: 'E-Minecraft Plus Plan',
    description: 'Up to 20 PDF uploads per month',
    unitAmount: 300,
    priceEnv: 'STRIPE_PRICE_PLUS',
  },
  pro: {
    name: 'E-Minecraft Pro Plan',
    description: 'Up to 50 PDF files per month',
    unitAmount: 1000,
    priceEnv: 'STRIPE_PRICE_PRO',
  },
  ultra: {
    name: 'E-Minecraft Ultra Plan',
    description: 'Up to 100 PDF files per month',
    unitAmount: 2000,
    priceEnv: 'STRIPE_PRICE_ULTRA',
  },
};

module.exports = async function handler(req, res) {
  res.setHeader('Cache-Control', 'no-store');

  const secretKey = (process.env.STRIPE_SECRET_KEY || '').trim();
  const configured = Boolean(secretKey);

  if (req.method === 'GET') {
    return res.status(200).json({
      ok: true,
      provider: 'stripe',
      checkout_configured: configured,
      test_mode: secretKey.startsWith('sk_test_') || secretKey.startsWith('rk_test_'),
    });
  }

  if (req.method !== 'POST') {
    return res.status(405).json({ ok: false, error: 'Method not allowed' });
  }

  if (!configured) {
    return res.status(503).json({
      error: {
        code: 'PAYMENT_REQUIRED',
        http_status: 503,
        sign_title: 'Stripe Checkout Not Configured Yet',
        sign_body:
          'Paid plans require Stripe Hosted Checkout. Configure STRIPE_SECRET_KEY (test mode: sk_test_...) and STRIPE_WEBHOOK_SECRET in your deployment environment variables to enable payments.',
        retryable: false,
        suggested_action: 'complete_checkout',
        trace_id: 'vercel-billing-unconfigured',
      },
    });
  }

  try {
    const body = typeof req.body === 'string' ? JSON.parse(req.body) : req.body || {};
    const plan = String(body.plan || '').trim().toLowerCase();
    const spec = PLAN_SPECS[plan];
    if (!spec) {
      return res.status(400).json({
        error: {
          code: 'VALIDATION_FAILED',
          http_status: 400,
          sign_title: 'Invalid Plan Selection',
          sign_body: 'Choose a valid paid monthly plan: plus ($3/mo), pro ($10/mo), or ultra ($20/mo).',
          retryable: false,
          suggested_action: null,
          trace_id: 'vercel-billing-invalid-plan',
        },
      });
    }

    const email = String(body.email || '').trim().toLowerCase();
    const userId = String(body.user_id || '').trim();
    if (!email || !email.includes('@') || !userId) {
      return res.status(403).json({
        error: {
          code: 'FORBIDDEN',
          http_status: 403,
          sign_title: 'Account Required',
          sign_body: 'Please sign in or create an account before starting Stripe Checkout.',
          retryable: false,
          suggested_action: 'sign_in',
          trace_id: 'vercel-billing-account-required',
        },
      });
    }

    const origin =
      (req.headers && (req.headers.origin || (req.headers.host ? `https://${req.headers.host}` : ''))) ||
      (process.env.EMC_PUBLIC_APP_URL || 'https://e-minecraft.vercel.app').replace(/\/+$/, '');
    const safeUrl = (u, fallback) =>
      typeof u === 'string' && (u.startsWith('https://') || u.startsWith('http://')) ? u : fallback;

    const successUrl = safeUrl(
      body.success_url,
      `${origin}/pricing?checkout=success&session_id={CHECKOUT_SESSION_ID}`
    );
    const cancelUrl = safeUrl(body.cancel_url, `${origin}/pricing?checkout=canceled`);

    const params = new URLSearchParams();
    params.set('mode', 'subscription');
    params.set('success_url', successUrl);
    params.set('cancel_url', cancelUrl);
    params.set('client_reference_id', userId);
    params.set('customer_email', email);
    params.set('metadata[user_id]', userId);
    params.set('metadata[plan]', plan);
    params.set('subscription_data[metadata][user_id]', userId);
    params.set('subscription_data[metadata][plan]', plan);
    params.set('line_items[0][quantity]', '1');

    const priceId = (process.env[spec.priceEnv] || '').trim();
    if (priceId) {
      params.set('line_items[0][price]', priceId);
    } else {
      params.set('line_items[0][price_data][currency]', 'usd');
      params.set('line_items[0][price_data][unit_amount]', String(spec.unitAmount));
      params.set('line_items[0][price_data][recurring][interval]', 'month');
      params.set('line_items[0][price_data][product_data][name]', spec.name);
      params.set('line_items[0][price_data][product_data][description]', spec.description);
    }

    const stripeResp = await fetch('https://api.stripe.com/v1/checkout/sessions', {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${secretKey}`,
        'Content-Type': 'application/x-www-form-urlencoded',
      },
      body: params.toString(),
    });
    const data = await stripeResp.json();
    if (!stripeResp.ok || !data?.url || !data?.id) {
      return res.status(402).json({
        error: {
          code: 'PAYMENT_REQUIRED',
          http_status: 402,
          sign_title: 'Stripe Checkout Error',
          sign_body: data?.error?.message || 'Could not initialize Stripe Checkout session.',
          retryable: true,
          suggested_action: 'complete_checkout',
          trace_id: 'vercel-stripe-error',
        },
      });
    }

    return res.status(200).json({
      provider: 'stripe',
      checkout_url: data.url,
      session_id: data.id,
      plan,
      test_mode: secretKey.startsWith('sk_test_') || secretKey.startsWith('rk_test_'),
    });
  } catch (err) {
    return res.status(502).json({
      error: {
        code: 'INTERNAL',
        http_status: 502,
        sign_title: 'Billing Service Error',
        sign_body: err instanceof Error ? err.message : 'Unexpected billing error',
        retryable: true,
        suggested_action: 'retry',
        trace_id: 'vercel-billing-exception',
      },
    });
  }
};
