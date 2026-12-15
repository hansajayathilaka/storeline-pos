-- 0016_approval_binding: approvals are bound to the entity they were issued for,
-- and a manual last-cost change gets its own Owner-only permission.
--
-- F04-BR-003: a manual last-cost change needs Owner approval. The approval
-- action is `items.last_cost.approve`, held by the Owner role only (the Manager
-- holds items.edit_price but cannot approve a cost change, not even their own).
--
-- `bound_type` / `bound_id` name the entity the approval was issued for (for
-- example `item` + item id). A token bound to an entity is refused for any
-- other. Unbound tokens are for documents that do not exist yet when the
-- approval is given (a below-cost sale).

ALTER TABLE approvals ADD COLUMN bound_type TEXT;
ALTER TABLE approvals ADD COLUMN bound_id   INTEGER;

INSERT INTO role_permissions (role_id, permission)
SELECT id, 'items.last_cost.approve' FROM roles WHERE code = 'OWNER';
