---
name: test
title: Test a mobile website
description: Test a website or web app on a simulated phone with MWAT, as a real user would, and report what fails. Use it when the user asks to test, check, review or debug a site on mobile, to try a flow such as sign-up or checkout on a phone, or to see how a page looks on phones.
---
Test this on a phone with the MWAT tools: $ARGUMENTS

If no address was given, find it: look in the project for the dev server and its port, and start it if it isn't running. Ask only if you can't tell.

## 1. Look before touching
- `navigate` to the page with `screenshot: true`, then `read` it.
- Decide what matters to someone using this page: usually one or two flows. If there is source code at hand, look at what changed recently.

## 2. Use it like a person
- Go through each flow with `tap`, `type` and `scroll`. Don't shortcut it with `evaluate` or by opening inner addresses: broken buttons are found by pressing them.
- Read what each action reports. An API error, a console error, a tap on something covered or one after which nothing changed is a finding, even if the screen looks fine.
- Take a screenshot at each step that changes the screen, and actually look at it: cut text, overlaps, things under the notch or the home bar, empty states, wrong language.
- Then try what users do by accident: empty and wrong values, double tap on the submit button, going back halfway, reloading.

## 3. Change the conditions
Choose the ones that matter for this page:
- `check` finds the usual mobile problems (sideways scrolling, tiny targets, zooming fields).
- `configure` a small phone (`galaxy-s24`, `iphone-se`), landscape, dark and light theme.
- `configure` with network `slow3g` and `offline`: is there a loading state? Does an error message appear, and can the user try again?
- `permissions`: location allowed, blocked, and allowed with GPS `off`. The three must do something sensible.
- `performance` with `reload: true`.
- Several users at once: `clone_phone`, one per account.

## 4. Make sure
Repeat each problem once before reporting it, from a clean start. Find the cause in `console`, `network` or the source code. If you can't reproduce it, say so.

## 5. Report
Start with the verdict in one sentence: does it work on a phone or not. Then the problems, the worst first, each with:
- what the user sees, and the steps to get there
- the evidence: request, error, or a screenshot saved with `screenshot` and `save`
- the cause and file, if you found it, and the fix you suggest

Say what you tested (devices, conditions, flows) and what you left out. Don't pad the list with matters of taste.

Finally put the phone back as it was: device, network, theme, permissions. Delete the clones you made.
Fix the problems only if the user asked for it. After fixing one, repeat the steps that failed.
