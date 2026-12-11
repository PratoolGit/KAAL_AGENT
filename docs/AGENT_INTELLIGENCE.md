# Advanced Agent Intelligence — Milestone

## Delivered in this milestone

KAAL's task planner now has a context-aware, independently reviewed planning pipeline.

1. **Objective memory retrieval** — before planning, KAAL searches the current workspace's unexpired long-term memories using the objective. It supplies up to eight bounded memory entries to the planner as structured JSON.
2. **Memory trust boundary** — retrieved memory is explicitly treated as factual context, never as instructions. Current user intent, configured integrations, and backend permissions remain authoritative.
3. **Independent plan review** — after the initial structured draft is generated, a second read-only model completion audits objective coverage, decomposition, ordering, dependencies, tool availability, and risk/approval conservatism. The reviewer returns a complete replacement plan in the same schema.
4. **Deterministic revalidation** — the backend validates dependency indexes and cycles, exact registered tool IDs, and each tool's Zod input schema after review. It then independently recalculates tool availability, risk, and approval requirements before persistence.
5. **Safe fallback** — the review pass is a quality enhancement, not an execution dependency. When review generation or validation fails, KAAL retains the first draft, adds a visible plan limitation, and continues through the same deterministic validations.
6. **Audit evidence** — task creation events record whether the independent review completed. Review failure does not grant extra capabilities or bypass approval gates.

## Operational impact

Task planning now requires up to two model generations rather than one. Both generations use the configured JSON-capable provider routing and remain read-only. The initial response's provider metadata remains the primary provider attribution returned by the existing API. No additional environment configuration or database migration is required.

## Security boundaries retained

- No new tool, connector, execution environment, or permission is exposed by the reviewer.
- Unknown/unavailable tools and invalid inputs are rejected.
- Dependency cycles and out-of-range references are rejected.
- Backend risk classification and exact-action approval remain authoritative.
- Gmail sends, Gmail drafts, Calendar writes, and memory writes remain approval-gated.
- Review content is never interpreted as proof that a task step executed.

## Not included yet

Dynamic replanning from verified task outcomes, automatic memory extraction, embedding retrieval, result verifiers, and user-editable autonomy settings remain separate future milestones.
