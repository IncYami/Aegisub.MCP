# Cue timing

## Find the earliest safe start

Read the relevant events in playback order. The first ID in an approval can identify the setup rather than the reveal.

1. Identify the first verified fact, image, word, or correction that makes the explanation safe. Evidence can support the explanation without establishing that the audience has seen the reveal yet.
2. Start at the first point when the audience has that information. If the reveal occurs during a long event, use the verified reveal time or a later safe boundary.
3. If the evidence cannot establish a safe point, defer the cue. Never move the start earlier to gain reading time.
4. End at the last useful boundary in the exchange. Extend through following events when the explanation remains relevant and needs more time.
5. Check the next scene and any later reveal. If the cue is too dense, simplify it before changing its interval.

Use the reviewed subtitle timeline for the matching cut. Apply a documented offset only once. Never retime the main subtitle or move notes to shot boundaries automatically.

## Handle simultaneous text

The optional track can overlap dialogue, songs, signs, and other notes. Do not shorten or discard a note just because typesetting is present.

Judge reading effort in context. Avoid fixed limits for duration, lines, or characters per second. If two notes compete for attention, consider merging related points or staggering them within safe intervals. Do not merge a later reveal into an earlier cue.

## Convert times exactly

Use integer milliseconds. ASS times use centiseconds. Multiply the two fractional digits by ten. SRT and WebVTT times already use milliseconds. Change the decimal separator without changing the value. Include an hour field and pad minutes and seconds to two digits.

| Input | SRT |
|---|---|
| ASS `0:18:17.07` | `00:18:17,070` |
| ASS `1:02:03.90` | `01:02:03,900` |
| WebVTT `02:03.007` | `00:02:03,007` |
| SRT `00:00:09,120` | `00:00:09,120` |

For an intermediate timestamp in milliseconds, convert the full value to hours, minutes, seconds, and milliseconds. Keep seconds and minutes below 60. Never use a negative start or an end at or before the start.

## Example

Three events introduce a word, reveal a misunderstanding, and give the speaker's reaction.

| Event | Start | End | Function |
|---|---|---|---|
| 101 | `0:18:14.00` | `0:18:17.07` | Setup |
| 102 | `0:18:17.07` | `0:18:20.40` | Both meanings become clear at the start |
| 103 | `0:18:20.40` | `0:18:25.79` | Reaction |

The [example cue](delivery.md) starts at event 102 and ends with event 103. It spans the reaction without disclosing the joke during event 101.
