-- One definition of what state a deposit is in, used by every screen and op.
--
-- A deposit is money in on a checking, savings or cash account that is not a move between the
-- business's own accounts. Its state is exactly one of:
--   confirmed    a confirmed match accounts for it, or its own kind does (a cash deposit at a
--                branch, interest, a loan advance);
--   suggested    at least one proposed match is waiting for the owner;
--   unexplained  nothing was found.
CREATE VIEW v_deposit_status AS
WITH d AS (
    SELECT t.id, t.business_id, t.account_id, t.posted_on, t.amount_minor, t.currency,
           t.description_raw, t.source_row_id,
           ' ' || upper(replace(replace(replace(replace(replace(t.description_raw,
               '-', ' '), '.', ' '), '*', ' '), '/', ' '), '#', ' ')) || ' ' AS words,
           EXISTS (SELECT 1 FROM match_members m JOIN match_groups g ON g.id = m.match_group_id
                    WHERE m.record_kind = 'bank_transaction' AND m.record_id = t.id
                      AND g.status IN ('auto_confirmed','approved')) AS is_confirmed,
           EXISTS (SELECT 1 FROM match_members m JOIN match_groups g ON g.id = m.match_group_id
                    WHERE m.record_kind = 'bank_transaction' AND m.record_id = t.id
                      AND g.status = 'proposed') AS is_suggested
      FROM bank_transactions t
      JOIN accounts a ON a.id = t.account_id
     WHERE t.amount_minor > 0 AND a.is_active = 1 AND a.kind IN ('checking','savings','cash')
       AND NOT EXISTS (SELECT 1 FROM categories c
                        WHERE c.id = t.category_id AND c.business_id = t.business_id
                          AND c.kind = 'transfer')
       AND NOT EXISTS (SELECT 1 FROM match_members m JOIN match_groups g ON g.id = m.match_group_id
                        WHERE m.record_kind = 'bank_transaction' AND m.record_id = t.id
                          AND g.kind = 'transfer' AND g.status IN ('auto_confirmed','approved'))
), k AS (
    SELECT d.*,
           CASE
             WHEN words LIKE '% CASH DEPOSIT %' OR words LIKE '% CASH DEP %' THEN 'cash_deposit'
             WHEN words LIKE '% INTEREST PAID %' OR words LIKE '% INTEREST PAYMENT %'
               OR words LIKE '% INTEREST EARNED %' OR words LIKE '% INTEREST CREDIT %'
               THEN 'interest'
             WHEN words LIKE '% LOAN ADVANCE %' OR words LIKE '% LOAN PROCEEDS %'
               OR words LIKE '% LOAN DISBURSEMENT %' THEN 'loan_advance'
           END AS kind_of_money
      FROM d
)
SELECT id, business_id, account_id, posted_on, amount_minor, currency, description_raw,
       source_row_id,
       CASE WHEN is_confirmed THEN 'confirmed'
            WHEN is_suggested THEN 'suggested'
            WHEN kind_of_money IS NOT NULL THEN 'confirmed'
            ELSE 'unexplained' END AS state,
       CASE WHEN is_confirmed THEN 'match'
            WHEN is_suggested THEN NULL
            ELSE kind_of_money END AS explained_by,
       -- A match over several deposits counts its difference once, on the first of them.
       (SELECT COALESCE(SUM(abs(g.difference_minor)), 0)
          FROM match_members m JOIN match_groups g ON g.id = m.match_group_id
         WHERE m.record_kind = 'bank_transaction' AND m.record_id = k.id
           AND g.status IN ('auto_confirmed','approved') AND g.difference_minor <> 0
           AND k.id = (SELECT MIN(o.record_id) FROM match_members o
                        WHERE o.match_group_id = g.id
                          AND o.record_kind = 'bank_transaction')) AS difference_minor
  FROM k;
