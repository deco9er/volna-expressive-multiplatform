# Volna Expressive V12 — mandatory login source-only QA result

## Scope and evidence

Independent native Linux software-rendered full Slint application UI, using the exact V12 source-only patch over V11. Android preview was the actual full Android Slint App rendered headlessly on Linux, not a physical phone; desktop was the actual full AppWindow. No real service request, OAuth code, account, credential, media playback, operating-system clipboard, browser, installation, or APK build was performed in this QA. Login transitions used a synthetic current-grant/Ready UID predicate and simulated callbacks; session retention was a synthetic boolean, not a real saved account. Actual source-only host typechecks/security tests are separate.

The executor disconnected and its scratch volume was reset **after both native runs completed** and after the screenshots were saved, but while writing the final desktop machine-readable report. The temporary native logs and fixture checkout were lost. This document records the concrete already-observed results, not recreated raw logs or a claimed rerun. No reinstall/rebuild was performed after the reset.

## Exact tested UI revision

| Source relative path | SHA-256 |
|---|---|
| Android `android/ui/app.slint` | `08734c1d30ef18063b94962c82fed2808d310d82beb382b033dd882f4e7f92da` |
| Desktop `ui/app.slint` | `65ae0d3eb21bc2d10a5ad702617486e8e936eacfdabe918d80c0bb9f66d12b8f` |
| Desktop `ui/account.slint` | `431072ad3fd3617700b844ab8c418c48bf5b2616040a6cf6866002538f978179` |
| Desktop `ui/state.slint` | `1e5fe76f66fbb9236d0171178b96025708a06478497f13b93fa3fa31b2e18bdd` |

- Android full native QA compile passed in 41.90 s.
- Desktop first full compile identified a real Slint syntax issue: contiguous subtraction in five expressions parsed as a hyphenated property name. The exact corrected source above recompiled successfully in 2 min 10 s.
- The small host-only media/tray mandatory-auth gate and public configuration changes were introduced separately by the implementation agent. No Slint code changed after the above tested revision. Native OS media/tray action behavior was not part of this fixture.

## Android — 25/25 machine assertions passed before reset

- Actual default root locked, integration unavailable, loading/verifying false, code empty. No guest, player, device link or retry exposed in the unconfigured screen.
- Actual maintenance buttons for official OAuth documentation, support, update toggle/manual check and release page are clickable without unlocking; callbacks are synthetic only.
- 390×844 unconfigured full native screenshot and 844×390 landscape preview; real scrolling reached the bottom release-maintenance action.
- Configured requesting and account-verifying screens hid browser/copy/retry controls while loading. Synthetic expired/invalid code hid browser/copy and showed explicit retry.
- Synthetic live code `TEST-00`: real pointer, held Space with three repeats, and accessibility default each emitted one browser callback; six private in-memory fixture clipboard writes for three browser + three copy actions, no actual OS clipboard write. Retry pointer, held key and accessibility each emitted one action.
- Simulated transient HTTP 503 kept the synthetic stored-session flag true and left login locked; definitive HTTP 401 cleared the synthetic flag. Actual Ready predicate rejected an empty UID and stale grant, accepted a current synthetic nonempty UID even with blank display name.
- After accepted Ready, the actual home player button emitted one mock play action; a real mini-player tap opened the synthetic expanded player. Relocking immediately hid the player and transport. Adversarial stale profile/pages/logout/menu state while locked produced a pixel-identical login image, and maintenance remained reachable.
- Actual Android Back callback while locked emitted background action only, never guest or player navigation (two observed locked Back calls).

## Desktop — full native behavioral run completed, manual observations verified

Final report parser was interrupted by the executor reset, so **no numerical desktop machine assertion count is claimed**. The complete native run output was inspected before the reset:

- Actual default 1440×900 and 1024×768 login screens showed required connection with no code/device/guest/player controls; maintenance actions and update preference toggles worked through actual pointer callbacks.
- Configured loading and verifying hid browser/copy/retry actions; expired and invalid codes hid browser/copy and allowed retry.
- Synthetic browser and copy actions: pointer, held Space with three repeated presses, and accessibility default emitted exactly three callbacks per action type. Retry from expired code emitted exactly three; transient verification retry emitted one. No real browser/clipboard operation.
- Transient verification retained synthetic stored flag; empty UID and stale grant were rejected; Ready+current grant+nonempty synthetic UID unlocked even while display name remained empty.
- Actual home play button emitted exactly one synthetic callback, actual Search and Home navigation worked, and clicking native mini-cover opened full player (fullscreen=true observed). Relock with stale fullscreen, mini, classic-mini and account/appearance/about overlay flags presented only the mandatory login and maintenance actions.
- Native PNG SHA-256 equality confirmed relock fullscreen and stale mini screenshots were identical (`9653fb0ac10eeb1f0f984731d023625e6a9c09c3092cbedb4f53a4894e9de29e`); relock classic-mini and stale overlays screenshots also identical (`8f593994b09f82cec17c13c9395a4bcdf465e05d116b07b6727f2896ab9c6cd0`). Actual help button remained clickable in the locked state. No player action after relock.

## Durable screenshots and delivery

Both unconfigured screenshots were successfully saved before executor reset: actual Android 390×844 and desktop 1440×900. The coordinator has their persistent file references for delivery. They intentionally show the existing V11 version base marked QA source preview, not a newly built V12 binary. No simulated-device-code screenshot should be represented as a real authorization code. This work verifies the UI gating behavior and synthetic pure logic, not the availability of actual authorized service credentials or real login success.
