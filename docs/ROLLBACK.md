# E-Minecraft Rollback Plan & Runbook (Step 12)

Keep this runbook updated after every production release with the **last-known-good (LKG)** deployment URLs, Git commit SHAs, and backend container image tags.

---

## Last-Known-Good (LKG) Registry

| Component | LKG Identifier | Recorded At (UTC) | Verified By |
|---|---|---|---|
| **Git Commit (`main`)** | *Not yet deployed to production* | — | — |
| **Vercel Production URL** | *Not yet provisioned* | — | — |
| **Backend Container Image** | *Not yet provisioned* | — | — |
| **DB Schema Migration** | `0001_initial` (in-memory dev fallback; Postgres pending provisioning) | — | — |

---

## 1. Frontend Rollback (Vercel Static WASM)

### Fast Rollback (<30 seconds — Zero Rebuild)
Promote the previous verified Vercel deployment immediately:
```bash
# List recent production deployments
vercel ls --prod

# Instantly rollback to the previous production deployment
vercel rollback <previous-deployment-url> --yes
```
Or in the Vercel Dashboard: **Deployments → select LKG deployment → Promote to Production**.

### Verify Frontend Rollback
```bash
curl -fsS -o /dev/null -w "%{http_code}\n" https://<prod-domain>/
curl -fsS https://<prod-domain>/config.json
```
Confirm zero console errors and that `/config.json` points at the healthy backend URL.

---

## 2. Backend Rollback (Container Host — Fly.io / Docker)

### Image-Tag Rollback (Fly.io)
```bash
# Inspect release history and image digests
fly releases --app emc-api

# Roll back immediately to the LKG image tag / digest
fly deploy --app emc-api --image registry.fly.io/emc-api:<LKG-IMAGE-TAG>
```

### Verify Backend Rollback
```bash
curl -fsS https://<backend-domain>/healthz
curl -fsS https://<backend-domain>/readyz
```
Confirm `/healthz` returns `200 OK`, SSE `/api/documents/{id}/events` streams cleanly, and error rate drops below 1%.

---

## 3. Git Source Rollback (`main` Protection Safe — Never Force-Push)

Never `git push --force` to `main`. Always revert cleanly via PR:
```bash
git checkout main && git pull
git checkout -b revert/release-<date>
git revert --no-edit <bad-commit-sha>
git push -u origin revert/release-<date>
gh pr create --title "revert: roll back release <date>" --body "Restores LKG state per docs/ROLLBACK.md."
```
Once CI is green and the revert PR is merged, GitHub Actions automatically rebuilds and redeploys LKG.

---

## 4. Database Migration Rollback / Forward-Fix Policy

- **Prefer expand-and-contract migrations:** Never drop or rename live columns in the same release that removes code referencing them.
- **Down-path (additive migration only):** If a new migration only added tables/columns/indexes, the previous backend image continues running cleanly without rolling back the DB schema.
- **Forward-fix (destructive or data-transforming migration):** Take a managed Postgres snapshot (Neon branch / Supabase PITR) *before* running migrations. If corruption occurs, restore the pre-migration PITR branch and apply a forward-fix migration rather than running ad-hoc `DROP` commands on production data.

---

## 5. Post-Incident Checklist
1. Confirm `/healthz`, `/readyz`, `/config.json`, `.wasm` MIME (`application/wasm`), and a synthetic PDF upload → world spawn → quiz attempt succeed.
2. Update the LKG table above.
3. Open a follow-up bug issue in GitHub referencing the reverted SHA and root cause before re-shipping.
