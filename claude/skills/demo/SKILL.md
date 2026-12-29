---
name: demo
title: Record a demo
description: Record a polished demo video of a website or web app on a phone with MWAT, with captions, zooms and visible touches, ready to publish. Use it when the user asks for a demo, a product video, a clip or GIF for a README, release notes, a pull request or social media, or a recording that shows how a bug happens.
---
Record this on a phone with the MWAT tools: $ARGUMENTS

If no address was given, find it: look in the project for the dev server and its port, and start it if it isn't running. Ask only if you can't tell what to show.

## 1. Decide the story
One idea per video, 15 to 40 seconds: where it starts, two to five steps, and the result that makes it worth watching. Choose the format by where it will be seen: `tall` for phones and social media, `wide` for a presentation, a web page or a README. Write the captions in the language of its audience.

## 2. Prepare and rehearse
- `navigate` and go through the whole flow once without recording. You learn what each step does, and find out now if something is broken. If it is, tell the user instead of filming around it.
- Use believable data: real-looking names and prices, no "test test" or "asdf". Never real passwords, keys or other people's data: a published video can't be taken back.
- Leave out what distracts: cookie banners, test elements, half-finished sections. Debug bars and developer overlays go in `hide` of `record_start` (`.phpdebugbar`, `.sf-toolbar`, `nextjs-portal`…). Set theme and device with `configure`.
- If it has more than four or five steps, or more than one place or person, plan it in chapters.
- Go back to the exact start: same page, scrolled to the top, form empty.

## 3. Record
1. `record_start`, with `chapter` if there will be several.
2. A first `caption` that says what this is. Then, before each step that needs it, a caption with what the person gains: "Pay with one tap", not "Tap the Pay button". Most demos need three to six.
3. Act with `tap`, `type`, `scroll`. The pace, the finger, the zooms and cutting the pauses are taken care of: don't add waits, and don't use `evaluate` to skip steps, because it shows.
4. The video moves closer by itself to messages and errors that appear, and holds them until they can be read. Use `camera` only to point at something else: a total, a log. Call it without arguments to go back.
5. Start each part with `chapter` and its name. If the next one needs preparation (another page, another account), `chapter` with `pause: true`, prepare it, and then `chapter` with its name.
6. End on the result, with a closing `caption`.
7. `record_stop`, with `save` if it belongs in the project. Add `gif: true` for a README, an issue or a pull request, and `quality: small` to send it by chat or email.

For something between two people, such as a chat or an order and its admin, `clone_phone` first and start with both in `phones`. With three, each is small: `camera` with only `phone` shows one large and dims the rest.

If a step goes wrong, `chapter` with `discard: true`, put the page back where that chapter began, and `chapter` with its name again. The rest is kept.

## 4. Watch it
Look at the images that `record_stop` returns, one by one: does each caption match what is on screen, is something cut off, does an error or private data show, does it end where it should? `video_frame` shows any second at full size. For another format, background, quality or no zooms, call `record_stop` again: there is no need to record twice. If the content of a chapter is wrong, film only that one: `chapter` with its name, act, `record_stop`.

## 5. Deliver
Give the path of the file, how long it is and one sentence on what it shows. If you noticed something broken on the way, say so.

Then put the phone back as it was, and delete the clones you made.
