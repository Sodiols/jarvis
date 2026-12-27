# Which AI, and what it would cost

Prices are Google's own from <https://aistudio.google.com/docs/pricing>, read on 2026-12-27, in US dollars per million tokens. Nothing here is switched on: JARVIS uses only the free allowance, and there is no setting to pay. **One exception:** if billing is switched on for your key at Google, Google charges for these same requests, and JARVIS can't tell. A key without billing can't cost anything.

## What he uses now

| For | Model | Free |
|---|---|---|
| Typed requests and long jobs | `gemini-helium`, then `gemini-3.8-flash`, then `gemini-3.6-flash` when one is used up | Yes |
| Talking | `gemini-4-live` | Yes |
| Reading aloud | `gemini-3.8-flash-lite-tts`, then `gemini-3.8-flash-tts` | Yes |
| Without Google | Gemma on this PC, 3 GB | Yes |

## Does the model limit how clever he is?

Partly, and three limits are different things:

1. **On this PC: yes, clearly.** Gemma decides one action at a time and can't plan. See the exam in [TEST_RESULTS.md](TEST_RESULTS.md).
2. **The free allowance: probably.** Google doesn't publish how many free requests a day `gemini-helium` gets; only your own page at <https://aistudio.google.com/rate-limit> shows it. A long job of 40 steps is 40 requests. When it runs out, the older models take over, and the job goes on with a weaker one.
3. **The model itself: not known.** Google recommends `gemini-helium` for using a computer, and `gemini-4-neon` or `gemini-4-carbon` for hard planning. How much better they are at your tasks can only be measured with a key, which was never used here.

What held him back more were faults on our side, now fixed: steps in the wrong window, dialogs taken for missing buttons, no word about what appeared instead, and no way to change a running job.

## What paying would cost

The size of a request was measured: rules and 45 actions are about 4,600 tokens each time. Assumed: 3 rounds for a request, 40 for a long job, 30 requests a day, one long job a week. Thinking harder writes more and can double it; Google's cache for repeated text can halve it.

| Model | In / out per million | One request | One 40-step job | A month |
|---|---|---|---|---|
| `gemini-helium`, paid | 1.50 / 7.50 | $0.04 | $1.10 | about $37 |
| `gemini-4-neon` | 3.00 / 15.00 | $0.07 | $2.30 | about $75 |
| `gemini-4-carbon` | 4.00 / 20.00 | $0.10 | $3.00 | about $100 |

Talking, paid: $0.005 a minute for listening, $0.018 a minute for his voice, $0.002 a minute for pictures. One hour a day, of which he speaks a third, is **at least $20 a month**. It can be more, because a long conversation is sent along again and again.

## Recommendation

1. **Stay on the free allowance for now.** Do the [checklist](OWNER_CHECKLIST.md) first. It shows whether the allowance or the cleverness is what is missing.
2. **If the allowance runs out often:** pay for the same `gemini-helium`. The second reason to do so is privacy: on the free allowance Google may use what you send to improve its products, on the paid one it doesn't.
3. **If plans of long jobs are bad:** use `gemini-4-neon` only for the plan and after two failures in a row, and `gemini-helium` for the rest. That adds roughly 12 cents to a job instead of doubling everything. It is a small change in `google.rs` and `job.rs`, not built, because it needs your yes to paying and a spending limit that works.
4. **Not recommended:** `gemini-4-carbon` for everything. It costs almost three times as much and is made for hours of work without anybody waiting.
