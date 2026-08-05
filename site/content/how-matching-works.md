# How matching works

Matching ties each bank deposit back to the sales, fees, refunds, payouts or invoices that
explain it. The app's own code does this with fixed rules. A language model is not involved.

## When a match confirms itself

Only when the amounts agree exactly and nothing else fits under the same rule.

| Rule | What has to be true |
|---|---|
| Transfer between your accounts | The same amount left one account and arrived in another, the bank text says it is a transfer, and neither line fits anything else. |
| Payout reference | The bank line quotes the payout's own id and the amount is equal. |
| Payout on its date | Equal amount, the bank names the processor, it arrived on the processor's date, and there is one such deposit and one such payout. |
| Payout near its date | As above, but up to one business day early or five late. |
| Payouts on the same day | One deposit equals one combination of payouts all due that day. |
| One day's batch | For processors that send no payout file: a deposit equals the net of one day's activity. |
| Invoice or bill number | The bank text quotes the numbers and the amount is exactly what is left on them. |
| Customer or vendor name | The text names the company in full, or by an alias you approved, and only one invoice or combination fits. |

## Everything else waits for you

Other candidates are ranked, with the reasons for each, and stay proposals. You can approve,
reject, correct or split a match. A rejected proposal is not made again, and each decision can
be undone.

The ranking is an aid to reading the list. It is not a probability that the match is right.

## Learned rules

Rules are learned only from matches you approve. They teach the app who a bank text refers to,
which processor it means, or how to rank a near miss. A learned rule never confirms anything
that is not exact and unique. You can edit or switch off each one.

## The arithmetic

For every match the lines add up to the bank amount. If something is left over, it is shown as
its own unexplained line instead of being hidden.
