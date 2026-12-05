// Stateless Vercel Serverless Function for verifying Stripe Webhooks (HMAC-SHA256).
// Verifies `Stripe-Signature` using STRIPE_WEBHOOK_SECRET and optionally forwards verified
// events to an attached `EMC_BACKEND_URL` (`emc-server`) if configured.

const crypto = require('crypto');

const TOLERANCE_SECS = 300;

function readRawBody(req) {
  return new Promise((resolve, reject) => {
    if (Buffer.isBuffer(req.body)) return resolve(req.body);
    if (typeof req.body === 'string') return resolve(Buffer.from(req.body, 'utf8'));
    const chunks = [];
    req.on('data', (chunk) => chunks.push(Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk)));
    req.on('end', () => resolve(Buffer.concat(chunks)));
    req.on('error', reject);
  });
}

function verifyStripeSignature(rawBuf, sigHeader, secret) {
  const parts = String(sigHeader || '').split(',');
  let timestamp = null;
  const v1Sigs = [];
  for (const part of parts) {
    const [k, v] = part.trim().split('=');
    if (k === 't') timestamp = Number(v);
    if (k === 'v1' && v) v1Sigs.push(v.trim().toLowerCase());
  }
  if (!Number.isFinite(timestamp) || v1Sigs.length === 0) {
    return { ok: false, reason: 'Missing Stripe-Signature timestamp or v1 signature' };
  }
  const nowSec = Math.floor(Date.now() / 1000);
  if (Math.abs(nowSec - timestamp) > TOLERANCE_SECS) {
    return { ok: false, reason: 'Stripe webhook timestamp outside 5-minute replay window' };
  }
  const signedPayload = Buffer.concat([Buffer.from(`${timestamp}.`, 'utf8'), rawBuf]);
  const expected = crypto.createHmac('sha256', secret).update(signedPayload).digest('hex');
  const expectedBuf = Buffer.from(expected, 'utf8');
  const matched = v1Sigs.some((cand) => {
    const candBuf = Buffer.from(cand, 'utf8');
    return candBuf.length === expectedBuf.length && crypto.timingSafeEqual(candBuf, expectedBuf);
  });
  return matched ? { ok: true } : { ok: false, reason: 'Invalid Stripe webhook signature' };
}

module.exports = async function handler(req, res) {
  res.setHeader('Cache-Control', 'no-store');
  if (req.method !== 'POST') {
    return res.status(405).json({ ok: false, error: 'Method not allowed' });
  }

  const webhookSecret = (process.env.STRIPE_WEBHOOK_SECRET || '').trim();
  if (!webhookSecret) {
    return res.status(403).json({
      ok: false,
      error: 'STRIPE_WEBHOOK_SECRET is not configured.',
    });
  }

  try {
    const rawBuf = await readRawBody(req);
    const sigHeader = req.headers['stripe-signature'];
    const check = verifyStripeSignature(rawBuf, sigHeader, webhookSecret);
    if (!check.ok) {
      return res.status(403).json({ ok: false, error: check.reason });
    }

    const event = JSON.parse(rawBuf.toString('utf8'));
    const backendUrl = (process.env.EMC_BACKEND_URL || '').trim().replace(/\/+$/, '');
    if (backendUrl) {
      const fwd = await fetch(`${backendUrl}/api/billing/webhooks/stripe`, {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
          'Stripe-Signature': String(sigHeader || ''),
        },
        body: rawBuf,
      });
      const fwdJson = await fwd.json().catch(() => ({ received: fwd.ok }));
      return res.status(fwd.status).json(fwdJson);
    }

    return res.status(200).json({
      received: true,
      event_id: String(event?.id || ''),
      event_type: String(event?.type || ''),
      applied: false,
      note: 'Signature verified. Point Stripe webhooks directly to your emc-server /api/billing/webhooks/stripe or set EMC_BACKEND_URL to persist subscription state.',
    });
  } catch (err) {
    return res.status(400).json({
      ok: false,
      error: err instanceof Error ? err.message : 'Invalid webhook payload',
    });
  }
};

module.exports.config = {
  api: {
    bodyParser: false,
  },
};
